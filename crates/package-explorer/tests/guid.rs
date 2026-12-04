use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use unity_package_explorer::{
    guid::{
        GuidPlan, GuidScope, RegenerateOptions, default_output_path, plan_regeneration,
        regenerate_package, rewrite_guid_references,
    },
    package::{Asset, Package, pack_folder_to_unitypackage},
};

const PREFAB: &str = "11111111111111111111111111111111";
const MAT: &str = "22222222222222222222222222222222";
const TEX: &str = "33333333333333333333333333333333";
const OTHER: &str = "44444444444444444444444444444444";
const SUB: &str = "55555555555555555555555555555555";
const INSIDE: &str = "66666666666666666666666666666666";

fn write(path: PathBuf, contents: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

/// Builds a project folder with a prefab, material, texture, text file and a sub-folder.
///
/// Returns the packed `.unitypackage` path.
fn fixture(dir: &Path) -> PathBuf {
    let root = dir.join("project");
    write(
        root.join("Prefab.prefab"),
        format!(
            "%YAML 1.1\nGameObject:\n  m_Mat: {{fileID: 2100000, guid: {MAT}, type: 2}}\n  m_Tex: {{fileID: 2800000, guid: {TEX}, type: 3}}\n"
        )
        .as_bytes(),
    );
    write(
        root.join("Prefab.prefab.meta"),
        format!("fileFormatVersion: 2\nguid: {PREFAB}\nPrefabImporter:\n  externalObjects: {{}}\n")
            .as_bytes(),
    );
    write(
        root.join("Mat.mat"),
        format!("Material:\n  m_Texture: {{fileID: 2800000, guid: {TEX}, type: 3}}\n").as_bytes(),
    );
    write(
        root.join("Mat.mat.meta"),
        format!("fileFormatVersion: 2\nguid: {MAT}\n").as_bytes(),
    );
    write(
        root.join("Tex.png"),
        &[0x89, b'P', b'N', b'G', 0, 1, 2, 255],
    );
    write(
        root.join("Tex.png.meta"),
        format!("fileFormatVersion: 2\nguid: {TEX}\n").as_bytes(),
    );
    write(
        root.join("Other.txt"),
        format!("see guid: {MAT}\nbinary-ish: {TEX}\n").as_bytes(),
    );
    write(
        root.join("Other.txt.meta"),
        format!("fileFormatVersion: 2\nguid: {OTHER}\n").as_bytes(),
    );
    write(
        root.join("Sub.meta"),
        format!("fileFormatVersion: 2\nguid: {SUB}\nfolderAsset: yes\n").as_bytes(),
    );
    write(
        root.join("Sub/Inside.txt"),
        format!("guid: {PREFAB}\n").as_bytes(),
    );
    write(
        root.join("Sub/Inside.txt.meta"),
        format!("fileFormatVersion: 2\nguid: {INSIDE}\n").as_bytes(),
    );

    let package = dir.join("source.unitypackage");
    pack_folder_to_unitypackage(&root, &package, true, false).unwrap();
    package
}

fn open(path: &Path) -> Package {
    Package::open(path, &AtomicBool::new(false), |_| {}).unwrap()
}

fn find<'a>(package: &'a Package, path: &str) -> &'a Asset {
    package
        .assets
        .iter()
        .find(|asset| asset.path == path)
        .unwrap_or_else(|| panic!("missing asset {path}"))
}

fn bytes(package: &Package, asset: &Asset) -> Vec<u8> {
    let blob = asset.data.expect("file asset");
    package.read(blob, u64::MAX).unwrap()
}

fn meta_text(package: &Package, asset: &Asset) -> String {
    let blob = asset.meta.expect("meta blob");
    String::from_utf8(package.read(blob, u64::MAX).unwrap()).unwrap()
}

fn text(package: &Package, asset: &Asset) -> String {
    String::from_utf8(bytes(package, asset)).unwrap()
}

fn selection(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|path| (*path).to_owned()).collect()
}

fn options(output: PathBuf, scope: GuidScope) -> RegenerateOptions {
    RegenerateOptions {
        scope,
        rewrite_refs: true,
        sync_folder_metas: false,
        output,
    }
}

fn is_new_guid(guid: &str, old: &[&str]) -> bool {
    guid.len() == 32
        && guid
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && !old.contains(&guid)
}

#[test]
fn selected_scope_remaps_only_selected_and_rewrites_internal_refs() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let package = open(&source);

    let plan = plan_regeneration(
        &package,
        &selection(&["Assets/Prefab.prefab", "Assets/Mat.mat"]),
        GuidScope::Selected,
        true,
        false,
    )
    .unwrap();

    assert_eq!(plan.total_files, 5);
    assert_eq!(plan.remapped_count, 2);
    assert_eq!(
        plan.refs_updated, 3,
        "Prefab -> Mat, Other.txt -> Mat, Inside.txt -> Prefab"
    );
    assert!(plan.mapping.contains_key(PREFAB));
    assert!(plan.mapping.contains_key(MAT));
    assert!(!plan.mapping.contains_key(TEX));
    assert!(!plan.mapping.contains_key(OTHER));
    let new_prefab = plan.mapping[PREFAB].clone();
    let new_mat = plan.mapping[MAT].clone();
    assert!(is_new_guid(
        &new_prefab,
        &[PREFAB, MAT, TEX, OTHER, SUB, INSIDE]
    ));
    assert!(is_new_guid(
        &new_mat,
        &[PREFAB, MAT, TEX, OTHER, SUB, INSIDE]
    ));
    assert_ne!(new_prefab, new_mat);

    let paths: Vec<&str> = plan.entries.iter().map(|row| row.path.as_str()).collect();
    assert_eq!(paths, ["Assets/Mat.mat", "Assets/Prefab.prefab"]);
    let mat_row = &plan.entries[0];
    assert_eq!(mat_row.ref_count, 2);
    assert!(!mat_row.will_rewrite, "Mat only references the texture");
    let prefab_row = &plan.entries[1];
    assert_eq!(prefab_row.ref_count, 1, "Inside.txt references the prefab");
    assert!(prefab_row.will_rewrite);

    let output = dir.path().join("out/selected.unitypackage");
    let cancel = AtomicBool::new(false);
    let report = regenerate_package(
        &package,
        &plan,
        &options(output.clone(), GuidScope::Selected),
        &cancel,
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(report.output, output);
    assert_eq!(report.regenerated, 2);
    assert_eq!(report.refs_updated, 3);
    assert_eq!(report.total_files, 5);

    let out = open(&output);
    let prefab = find(&out, "Assets/Prefab.prefab");
    assert_eq!(prefab.guid, new_prefab);
    let prefab_text = text(&out, prefab);
    assert!(prefab_text.contains(&format!("guid: {new_mat}")));
    assert!(
        prefab_text.contains(&format!("guid: {TEX}")),
        "texture is untouched"
    );
    assert!(!prefab_text.contains(&format!("guid: {MAT}")));
    assert!(meta_text(&out, prefab).contains(&format!("guid: {new_prefab}\n")));

    let mat = find(&out, "Assets/Mat.mat");
    assert_eq!(mat.guid, new_mat);
    assert!(meta_text(&out, mat).contains(&format!("guid: {new_mat}\n")));

    let tex = find(&out, "Assets/Tex.png");
    assert_eq!(tex.guid, TEX);
    assert_eq!(bytes(&out, tex), [0x89, b'P', b'N', b'G', 0, 1, 2, 255]);

    let other = find(&out, "Assets/Other.txt");
    assert_eq!(other.guid, OTHER);
    let other_text = text(&out, other);
    assert_eq!(
        other_text,
        format!("see guid: {new_mat}\nbinary-ish: {TEX}\n")
    );

    let inside = find(&out, "Assets/Sub/Inside.txt");
    assert_eq!(inside.guid, INSIDE);
    assert_eq!(text(&out, inside), format!("guid: {new_prefab}\n"));
    let folder = find(&out, "Assets/Sub");
    assert_eq!(folder.guid, SUB);

    // The source archive is never modified.
    let source_guids: Vec<String> = package.assets.iter().map(|a| a.guid.clone()).collect();
    let reopened = open(&source);
    let reopened_guids: Vec<String> = reopened.assets.iter().map(|a| a.guid.clone()).collect();
    assert_eq!(source_guids, reopened_guids);
    assert!(source_guids.contains(&PREFAB.to_owned()));
}

#[test]
fn all_scope_remaps_all_guids_and_preserves_source_archive() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let before = fs::read(&source).unwrap();
    let package = open(&source);

    let plan: GuidPlan =
        plan_regeneration(&package, &BTreeSet::new(), GuidScope::All, true, false).unwrap();
    let old = [PREFAB, MAT, TEX, OTHER, SUB, INSIDE];
    assert_eq!(plan.total_files, 5);
    assert_eq!(
        plan.remapped_count, 5,
        "folder GUIDs are kept without sync_folder_metas"
    );
    assert!(!plan.mapping.contains_key(SUB));
    for guid in [PREFAB, MAT, TEX, OTHER, INSIDE] {
        assert!(
            is_new_guid(&plan.mapping[guid], &old),
            "{guid} must get a fresh GUID"
        );
    }
    let new_values: std::collections::HashSet<&String> = plan.mapping.values().collect();
    assert_eq!(new_values.len(), plan.mapping.len(), "new GUIDs are unique");

    let output = dir.path().join("all.unitypackage");
    let report = regenerate_package(
        &package,
        &plan,
        &options(output.clone(), GuidScope::All),
        &AtomicBool::new(false),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(report.regenerated, 5);
    assert_eq!(report.total_files, 5);
    assert_eq!(report.refs_updated, 5);

    let out = open(&output);
    for (old_guid, asset_path) in [
        (PREFAB, "Assets/Prefab.prefab"),
        (MAT, "Assets/Mat.mat"),
        (TEX, "Assets/Tex.png"),
        (OTHER, "Assets/Other.txt"),
        (INSIDE, "Assets/Sub/Inside.txt"),
    ] {
        let asset = find(&out, asset_path);
        let new = &plan.mapping[old_guid];
        assert_eq!(&asset.guid, new, "{asset_path}");
        assert!(
            meta_text(&out, asset).contains(&format!("guid: {new}\n")),
            "{asset_path} meta"
        );
    }
    assert_eq!(find(&out, "Assets/Sub").guid, SUB);

    let prefab = text(&out, find(&out, "Assets/Prefab.prefab"));
    assert!(prefab.contains(&format!("guid: {}", plan.mapping[MAT])));
    assert!(prefab.contains(&format!("guid: {}", plan.mapping[TEX])));
    let other = text(&out, find(&out, "Assets/Other.txt"));
    assert!(other.contains(&plan.mapping[MAT]));
    assert!(other.contains(TEX));
    let inside = text(&out, find(&out, "Assets/Sub/Inside.txt"));
    assert_eq!(inside, format!("guid: {}\n", plan.mapping[PREFAB]));

    assert_eq!(
        fs::read(&source).unwrap(),
        before,
        "source bytes are unchanged"
    );
}

#[test]
fn cancel_removes_partial_output_file() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let package = open(&source);
    let plan = plan_regeneration(&package, &BTreeSet::new(), GuidScope::All, true, true).unwrap();

    let out_dir = dir.path().join("cancel-out");
    fs::create_dir_all(&out_dir).unwrap();
    let output = out_dir.join("partial.unitypackage");
    let cancel = AtomicBool::new(false);
    let result = regenerate_package(
        &package,
        &plan,
        &options(output.clone(), GuidScope::All),
        &cancel,
        |done, _, _| {
            if done >= 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );

    let error = result.expect_err("cancelled regeneration must fail");
    assert!(
        error.to_string().contains("canceled"),
        "unexpected error: {error}"
    );
    assert!(!output.exists(), "no output file is created on cancel");
    let leftovers: Vec<_> = fs::read_dir(&out_dir).unwrap().collect();
    assert!(
        leftovers.is_empty(),
        "temporary files are removed: {leftovers:?}"
    );
    assert!(source.exists(), "source package is untouched");
}

#[test]
fn rejects_overwriting_source_package() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path());
    let before = fs::read(&source).unwrap();
    let package = open(&source);
    let plan = plan_regeneration(&package, &BTreeSet::new(), GuidScope::All, true, false).unwrap();

    let direct = regenerate_package(
        &package,
        &plan,
        &options(source.clone(), GuidScope::All),
        &AtomicBool::new(false),
        |_, _, _| {},
    );
    let error = direct.expect_err("overwriting the source must fail");
    assert_eq!(
        error.to_string(),
        "Output path must be different from the source package"
    );

    let indirect = dir.path().join(".").join(source.file_name().unwrap());
    let result = regenerate_package(
        &package,
        &plan,
        &options(indirect, GuidScope::All),
        &AtomicBool::new(false),
        |_, _, _| {},
    );
    assert!(
        result.is_err(),
        "a non-normalized path to the source must fail too"
    );
    assert_eq!(fs::read(&source).unwrap(), before);
}

#[test]
fn rewrite_guid_references_matches_only_whole_guids_in_mapping() {
    let mapping: HashMap<String, String> = HashMap::from([(
        MAT.to_owned(),
        "abcdefabcdefabcdefabcdefabcdefab".to_owned(),
    )]);
    let upper = MAT.to_ascii_uppercase();
    let text = format!(
        "a: {{guid:{MAT}}}\nb: guid:\t{MAT}\nc: guid:   {upper}\nd: guid: {MAT}0\ne: guid: {TEX}\nf: m_guid: {MAT}\n"
    );
    let (rewritten, count) = rewrite_guid_references(&text, &mapping);
    assert_eq!(count, 3);
    let new = &mapping[MAT];
    assert_eq!(
        rewritten,
        format!(
            "a: {{guid:{new}}}\nb: guid:\t{new}\nc: guid:   {new}\nd: guid: {MAT}0\ne: guid: {TEX}\nf: m_guid: {MAT}\n"
        )
    );
}

#[test]
fn default_output_path_appends_newguids_suffix() {
    let path = default_output_path(Path::new("/packages/DoopToolkit-2.4.0.unitypackage"));
    assert_eq!(
        path,
        PathBuf::from("/packages/DoopToolkit-2.4.0-newguids.unitypackage")
    );
}
