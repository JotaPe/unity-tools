use flate2::{Compression, write::GzEncoder};
use std::{
    collections::BTreeSet,
    io::Write,
    sync::atomic::{AtomicBool, Ordering},
};
use unity_package_explorer::package::{Package, safe_path};

fn fixture(entries: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
    let file = tempfile::NamedTempFile::new().unwrap();
    let gzip = GzEncoder::new(file.reopen().unwrap(), Compression::fast());
    let mut archive = tar::Builder::new(gzip);
    for (name, bytes) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        archive.append_data(&mut header, name, *bytes).unwrap();
    }
    archive.into_inner().unwrap().finish().unwrap();
    file
}

fn sample() -> tempfile::NamedTempFile {
    fixture(&[
        ("file/asset", b"hello from the package"),
        ("folder/asset.meta", b"folder metadata"),
        ("file/asset.meta", b"file metadata"),
        ("folder/pathname", b"Assets/Example"),
        ("empty/pathname", b"Assets/Example/Empty"),
        (
            "file/pathname",
            "Assets/Example/Ol\u{e1}.cs\r\nignored second line".as_bytes(),
        ),
    ])
}

#[test]
fn indexes_ten_thousand_files_with_cached_folder_totals() {
    let names: Vec<_> = (0..10_001)
        .map(|i| {
            (
                format!("{i}/pathname"),
                format!("Assets/Group{}/Item{i}.txt", i % 10),
                format!("{i}/asset"),
            )
        })
        .collect();
    let entries: Vec<_> = names
        .iter()
        .flat_map(|(name, path, data)| {
            [
                (name.as_str(), path.as_bytes()),
                (data.as_str(), b"x".as_slice()),
            ]
        })
        .collect();
    let input = fixture(&entries);
    let package = Package::open(input.path(), &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(package.file_count, 10_001);
    assert_eq!(package.folder_counts["Assets"], 10_001);
    assert_eq!(package.folder_counts["Assets/Group0"], 1_001);
}

#[test]
fn indexes_reordered_entries_and_reads_the_original_bytes() {
    let input = sample();
    let package = Package::open(input.path(), &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(package.assets.len(), 3);
    assert!(package.folders.contains(&"Assets".to_owned()));
    let asset = package
        .assets
        .iter()
        .find(|asset| asset.name() == "Ol\u{e1}.cs")
        .unwrap();
    assert_eq!(
        package.read(asset.meta.unwrap(), 1024).unwrap(),
        b"file metadata"
    );
    assert_eq!(
        package.read(asset.data.unwrap(), 1024).unwrap(),
        b"hello from the package"
    );
    assert!(package.read(asset.data.unwrap(), 2).is_err());
    assert!(asset.preview.is_none());
}

#[test]
fn exports_selected_folders_and_preserves_metadata_without_overwriting() {
    let input = sample();
    let package = Package::open(input.path(), &AtomicBool::new(false), |_| {}).unwrap();
    let selected = package.selection(&BTreeSet::from(["Assets/Example".to_owned()]));
    let output = tempfile::tempdir().unwrap();
    let report = package
        .extract(
            &selected,
            output.path(),
            true,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert_eq!(report.files, 3);
    assert!(report.errors.is_empty());
    assert!(output.path().join("Assets/Example/Empty").is_dir());
    assert_eq!(
        std::fs::read(output.path().join("Assets/Example/Ol\u{e1}.cs")).unwrap(),
        b"hello from the package"
    );
    assert_eq!(
        std::fs::read(output.path().join("Assets/Example.meta")).unwrap(),
        b"folder metadata"
    );
    let report = package
        .extract(
            &selected,
            output.path(),
            true,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert_eq!(report.files, 0);
    assert_eq!(report.skipped.len(), 3);
}

#[test]
fn can_export_without_metadata() {
    let input = sample();
    let package = Package::open(input.path(), &AtomicBool::new(false), |_| {}).unwrap();
    let output = tempfile::tempdir().unwrap();
    let report = package
        .extract(&[2], output.path(), false, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(report.files, 1);
    assert!(
        !output
            .path()
            .join("Assets/Example/Ol\u{e1}.cs.meta")
            .exists()
    );
}

#[test]
fn roundtrip_pack_and_flatten() {
    use unity_package_explorer::package::*;
    let source = tempfile::tempdir().unwrap();
    let assets = source.path().join("Assets");
    std::fs::create_dir(&assets).unwrap();
    std::fs::write(assets.join("One.txt"), b"one").unwrap();
    std::fs::write(
        assets.join("One.txt.meta"),
        b"guid: 00112233445566778899aabbccddeeff\n",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    let archive = out.path().join("sample.unitypackage");
    assert_eq!(
        pack_folder_to_unitypackage(&assets, &archive, true, false)
            .unwrap()
            .files,
        1
    );
    let cancel = AtomicBool::new(false);
    let p = Package::open(&archive, &cancel, |_| {}).unwrap();
    let opts = ExtractOptions {
        layout: FolderLayout::Flatten,
        conflict: ConflictPolicy::RenameWithSuffix,
        smart_folder: false,
        ..Default::default()
    };
    for _ in 0..2 {
        assert!(
            p.extract_with_options(&[0], out.path(), &opts, &cancel, |_| {})
                .unwrap()
                .errors
                .is_empty()
        );
    }
    assert!(out.path().join("One (1).txt.meta").is_file());
}

/// Source tree used by the packing progress and cancellation tests.
fn pack_source() -> tempfile::TempDir {
    let source = tempfile::tempdir().unwrap();
    let assets = source.path().join("Assets");
    let nested = assets.join("Nested");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(assets.join("One.txt"), vec![b'a'; 4096]).unwrap();
    std::fs::write(
        assets.join("One.txt.meta"),
        b"guid: 00112233445566778899aabbccddeeff\n",
    )
    .unwrap();
    std::fs::write(nested.join("Two.txt"), vec![b'b'; 8192]).unwrap();
    std::fs::write(nested.join("Three.txt"), vec![b'c'; 2048]).unwrap();
    source
}

fn leftover_temp_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) != Some("unitypackage"))
        .collect()
}

#[test]
fn packing_reports_progress_for_both_stages() {
    use unity_package_explorer::package::*;
    let source = pack_source();
    let assets = source.path().join("Assets");
    let out = tempfile::tempdir().unwrap();
    let archive = out.path().join("progress.unitypackage");
    let mut events: Vec<PackProgress> = Vec::new();
    let summary = pack_folder_with_progress(
        &assets,
        &archive,
        true,
        true,
        &AtomicBool::new(false),
        |p| events.push(p.clone()),
    )
    .unwrap();

    assert!(!summary.canceled);
    assert_eq!(summary.files, 3);
    assert_eq!(summary.folders, 1);
    assert_eq!(summary.bytes, 4096 + 8192 + 2048);
    assert_eq!(summary.output, archive.canonicalize().unwrap());
    assert!(archive.is_file());

    assert_eq!(events.first().unwrap().stage, PackStage::Scanning);
    assert!(events.iter().any(|e| e.stage == PackStage::Packing));
    let last = events.last().unwrap();
    assert_eq!(last.stage, PackStage::Packing);
    assert_eq!(last.files_total, summary.files);
    assert_eq!(last.files_done, last.files_total);
    assert_eq!(last.bytes_total, summary.bytes);
    assert_eq!(last.bytes_done, last.bytes_total);
    assert!(events.iter().any(|e| e.current_path.starts_with("Assets/")));
}

#[test]
fn packing_canceled_before_it_starts_writes_nothing() {
    use unity_package_explorer::package::*;
    let source = pack_source();
    let out = tempfile::tempdir().unwrap();
    let archive = out.path().join("canceled.unitypackage");
    let summary = pack_folder_with_progress(
        &source.path().join("Assets"),
        &archive,
        true,
        true,
        &AtomicBool::new(true),
        |_| {},
    )
    .unwrap();

    assert!(summary.canceled);
    assert!(!archive.exists());
    assert!(leftover_temp_files(out.path()).is_empty());
}

#[test]
fn packing_canceled_midway_keeps_an_existing_output_untouched() {
    use unity_package_explorer::package::*;
    let (source, _big) = big_pack_source();
    let out = tempfile::tempdir().unwrap();
    let archive = out.path().join("existing.unitypackage");
    std::fs::write(&archive, b"previous package").unwrap();

    let cancel = AtomicBool::new(false);
    let mut canceled_inside_a_copy = false;
    let summary = pack_folder_with_progress(
        &source.path().join("Assets"),
        &archive,
        true,
        true,
        &cancel,
        |p| {
            if p.stage == PackStage::Packing && p.bytes_done > 0 {
                canceled_inside_a_copy = true;
                cancel.store(true, Ordering::Relaxed);
            }
        },
    )
    .unwrap();

    assert!(canceled_inside_a_copy);
    assert!(summary.canceled);
    assert_eq!(std::fs::read(&archive).unwrap(), b"previous package");
    assert_eq!(
        leftover_temp_files(out.path()),
        Vec::<std::path::PathBuf>::new()
    );
}

/// Source tree with one file large enough to need several reads during the copy.
fn big_pack_source() -> (tempfile::TempDir, std::path::PathBuf) {
    let source = tempfile::tempdir().unwrap();
    let assets = source.path().join("Assets");
    std::fs::create_dir_all(&assets).unwrap();
    let big = assets.join("Big.bin");
    std::fs::write(&big, vec![b'z'; 4 * 1024 * 1024]).unwrap();
    (source, big)
}

#[test]
fn a_file_truncated_while_packing_fails_and_writes_no_output() {
    use unity_package_explorer::package::*;
    let (source, big) = big_pack_source();
    let out = tempfile::tempdir().unwrap();
    let archive = out.path().join("truncated.unitypackage");

    let mut truncated = false;
    let error = pack_folder_with_progress(
        &source.path().join("Assets"),
        &archive,
        true,
        true,
        &AtomicBool::new(false),
        |p| {
            if p.stage == PackStage::Packing && p.bytes_done > 0 && !truncated {
                truncated = true;
                std::fs::write(&big, b"short").unwrap();
            }
        },
    )
    .unwrap_err();

    assert!(truncated);
    let message = format!("{error:#}");
    assert!(
        message.contains("Big.bin"),
        "unexpected error message: {message}"
    );
    assert!(!archive.exists());
    assert_eq!(
        leftover_temp_files(out.path()),
        Vec::<std::path::PathBuf>::new()
    );
}
#[test]
fn preferences_save_and_reload() {
    use unity_package_explorer::preferences::*;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("prefs.json");
    let mut prefs = AppPreferences::load_from(&path).unwrap();
    prefs.general.theme = ThemeMode::AppUiDark;
    prefs.save_to(&path).unwrap();
    assert_eq!(
        AppPreferences::load_from(&path).unwrap().general.theme,
        ThemeMode::AppUiDark
    );
}
#[test]
fn rejects_paths_that_can_escape_or_alias_the_destination() {
    for path in [
        "",
        "../escape",
        "/absolute",
        "C:/absolute",
        "\\\\server\\share",
        "Assets/../escape",
        "Assets/file:stream",
        "Assets/NUL.txt",
        "Assets/COM1",
        "Assets/a.",
        "Assets/a ",
        "Assets//file",
    ] {
        assert!(safe_path(path).is_err(), "accepted {path:?}");
    }
    assert_eq!(
        safe_path("Assets\\Models\\test.fbx").unwrap(),
        "Assets/Models/test.fbx"
    );
    let input = fixture(&[("bad/pathname", b"../../escape"), ("bad/asset", b"payload")]);
    assert!(Package::open(input.path(), &AtomicBool::new(false), |_| {}).is_err());
}

#[test]
fn rejects_duplicate_paths_and_damaged_archives() {
    let duplicate = fixture(&[
        ("a/pathname", b"Assets/Test"),
        ("b/pathname", b"Assets/test"),
    ]);
    assert!(Package::open(duplicate.path(), &AtomicBool::new(false), |_| {}).is_err());
    let mut damaged = tempfile::NamedTempFile::new().unwrap();
    damaged.write_all(b"this is not gzip").unwrap();
    assert!(Package::open(damaged.path(), &AtomicBool::new(false), |_| {}).is_err());
    let input = sample();
    let length = input.as_file().metadata().unwrap().len();
    input.as_file().set_len(length - 7).unwrap();
    assert!(Package::open(input.path(), &AtomicBool::new(false), |_| {}).is_err());
}

#[test]
fn cancellation_stops_loading_and_reports_partial_extraction() {
    let input = sample();
    assert!(Package::open(input.path(), &AtomicBool::new(true), |_| {}).is_err());
    let package = Package::open(input.path(), &AtomicBool::new(false), |_| {}).unwrap();
    let output = tempfile::tempdir().unwrap();
    let cancel = AtomicBool::new(false);
    let report = package
        .extract(&[0, 1, 2], output.path(), true, &cancel, |_| {
            cancel.store(true, Ordering::Relaxed)
        })
        .unwrap();
    assert!(report.canceled);
    assert!(report.files < 3);
}

#[cfg(windows)]
#[test]
fn extraction_does_not_follow_a_destination_junction() {
    let input = sample();
    let package = Package::open(input.path(), &AtomicBool::new(false), |_| {}).unwrap();
    let output = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let status = std::process::Command::new("cmd.exe")
        .args(["/D", "/C", "mklink", "/J"])
        .arg(output.path().join("Assets"))
        .arg(outside.path())
        .output()
        .unwrap();
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    let report = package
        .extract(
            &[0, 1, 2],
            output.path(),
            true,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert_eq!(report.files, 0);
    assert!(!report.errors.is_empty());
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn previews_text_instead_of_a_thumbnail_and_uses_thumbnail_for_binary_files() {
    use std::io::Cursor;
    use unity_package_explorer::preview;
    let mut png = Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2, 2, image::Rgba([20, 80, 200, 128]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let input = fixture(&[
        ("a/pathname", b"Assets/Material.mat"),
        ("a/asset", b"%YAML 1.1\nMaterial: {}"),
        ("a/preview.png", png.get_ref()),
        ("b/pathname", b"Assets/Model.fbx"),
        ("b/asset", b"binary\0data"),
        ("b/preview.png", png.get_ref()),
    ]);
    let cancel = AtomicBool::new(false);
    let package = Package::open(input.path(), &cancel, |_| {}).unwrap();
    let material = preview::load(&package, &package.assets[0], &cancel).unwrap();
    assert!(material.text.as_ref().unwrap().contains("Material"));
    assert!(material.image.is_none());
    let model = preview::load(&package, &package.assets[1], &cancel).unwrap();
    assert!(model.text.is_none());
    assert_eq!(model.image.unwrap().size, [2, 2]);
}

#[test]
fn limits_text_previews_and_cancels_before_reading() {
    use unity_package_explorer::preview;
    let bytes = vec![b'a'; preview::TEXT_LIMIT as usize + 1];
    let input = fixture(&[("a/pathname", b"Assets/Large.txt"), ("a/asset", &bytes)]);
    let cancel = AtomicBool::new(false);
    let package = Package::open(input.path(), &cancel, |_| {}).unwrap();
    let result = preview::load(&package, &package.assets[0], &cancel).unwrap();
    assert!(result.text.is_none());
    assert!(result.notes.iter().any(|note| note.contains("2 MiB")));
    assert!(preview::load(&package, &package.assets[0], &AtomicBool::new(true)).is_err());
}

#[test]
fn bounds_shader_and_metadata_editor_text_at_utf8_boundary() {
    let data = "€".repeat(20_000);
    let input = fixture(&[
        ("a/pathname", b"Assets/Test.shader"),
        ("a/asset", data.as_bytes()),
        ("a/asset.meta", data.as_bytes()),
    ]);
    let cancel = AtomicBool::new(false);
    let package = Package::open(input.path(), &cancel, |_| {}).unwrap();
    let preview =
        unity_package_explorer::preview::load(&package, &package.assets[0], &cancel).unwrap();
    for text in [preview.text.unwrap(), preview.metadata.unwrap()] {
        assert!(text.len() < 33_000);
        assert!(text.ends_with("[preview truncated]"));
    }
}

#[test]
fn rejects_duplicate_members_and_archive_links() {
    let duplicate = fixture(&[
        ("a/pathname", b"Assets/Test"),
        ("a/pathname", b"Assets/Test"),
    ]);
    assert!(Package::open(duplicate.path(), &AtomicBool::new(false), |_| {}).is_err());
    let file = tempfile::NamedTempFile::new().unwrap();
    let gzip = GzEncoder::new(file.reopen().unwrap(), Compression::fast());
    let mut archive = tar::Builder::new(gzip);
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Symlink);
    header.set_size(0);
    header.set_mode(0o777);
    archive
        .append_link(&mut header, "a/asset", "../../outside")
        .unwrap();
    archive.into_inner().unwrap().finish().unwrap();
    assert!(Package::open(file.path(), &AtomicBool::new(false), |_| {}).is_err());
}

#[test]
fn partial_extraction_recurses_and_excludes_siblings_and_prefix_matches() {
    let input = fixture(&[
        ("a/pathname", b"Assets/Art/Deep/One.txt"),
        ("a/asset", b"one"),
        ("a/asset.meta", b"one meta"),
        ("b/pathname", b"Assets/Art/Deep/More/Two.txt"),
        ("b/asset", b"two"),
        ("c/pathname", b"Assets/Art/Other.txt"),
        ("c/asset", b"other"),
        ("d/pathname", b"Assets/Artwork/Outside.txt"),
        ("d/asset", b"outside"),
        ("e/pathname", b"Assets/Scripts/Only.cs"),
        ("e/asset", b"script"),
        ("f/pathname", b"Assets/Empty"),
    ]);
    let package = Package::open(input.path(), &AtomicBool::new(false), |_| {}).unwrap();
    // Art is implicit in the archive. Selecting it must still recurse.
    let paths = BTreeSet::from([
        "Assets/Art".into(),
        "Assets/Art/Deep/One.txt".into(),
        "Assets/Scripts/Only.cs".into(),
        "Assets/Empty".into(),
    ]);
    let selection = package.selection(&paths);
    assert_eq!(
        selection.len(),
        5,
        "Nested selections must not duplicate assets"
    );
    let destination = tempfile::tempdir().unwrap();
    let report = package
        .extract(
            &selection,
            destination.path(),
            true,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert!(report.errors.is_empty());
    assert_eq!(report.files, 5);
    for path in [
        "Assets/Art/Deep/One.txt",
        "Assets/Art/Deep/One.txt.meta",
        "Assets/Art/Deep/More/Two.txt",
        "Assets/Art/Other.txt",
        "Assets/Scripts/Only.cs",
    ] {
        assert!(destination.path().join(path).is_file(), "Missing {path}");
    }
    assert!(destination.path().join("Assets/Empty").is_dir());
    assert!(!destination.path().join("Assets/Artwork").exists());
    let file_only = package.selection(&BTreeSet::from(["Assets/Art/Deep/One.txt".into()]));
    assert_eq!(file_only.len(), 1);
    let single = tempfile::tempdir().unwrap();
    let report = package
        .extract(
            &file_only,
            single.path(),
            false,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
    assert_eq!(report.files, 1);
    assert_eq!(
        std::fs::read(single.path().join("Assets/Art/Deep/One.txt")).unwrap(),
        b"one"
    );
    assert!(!single.path().join("Assets/Art/Deep/One.txt.meta").exists());
    assert!(!single.path().join("Assets/Art/Deep/More").exists());
    assert!(!single.path().join("Assets/Art/Other.txt").exists());
}

#[test]
fn smart_folder_extracts_into_named_folder_without_double_nesting() {
    use unity_package_explorer::package::*;
    let source = tempfile::tempdir().unwrap();
    let assets = source.path().join("Assets");
    std::fs::create_dir(&assets).unwrap();
    std::fs::write(assets.join("One.txt"), b"one").unwrap();
    std::fs::write(
        assets.join("One.txt.meta"),
        b"guid: 00112233445566778899aabbccddeeff\n",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    let archive = out.path().join("DoopToolkit-2.4.0.unitypackage");
    pack_folder_to_unitypackage(&assets, &archive, true, false).unwrap();
    let cancel = AtomicBool::new(false);
    let p = Package::open(&archive, &cancel, |_| {}).unwrap();
    let ids: Vec<usize> = (0..p.assets.len()).collect();
    let opts = ExtractOptions::default();
    assert!(opts.smart_folder);
    let dest = out.path().join("dest");
    std::fs::create_dir(&dest).unwrap();
    p.extract_with_options(&ids, &dest, &opts, &cancel, |_| {})
        .unwrap();
    assert!(dest.join("DoopToolkit-2.4.0/Assets/One.txt").is_file());
    assert!(!dest.join("Assets").exists());
    // Destination already named after the package: no double nesting.
    let named = out.path().join("DoopToolkit-2.4.0");
    std::fs::create_dir(&named).unwrap();
    p.extract_with_options(&ids, &named, &opts, &cancel, |_| {})
        .unwrap();
    assert!(named.join("Assets/One.txt").is_file());
    assert!(!named.join("DoopToolkit-2.4.0").exists());
    // Disabled: extracts directly.
    let plain = out.path().join("plain");
    std::fs::create_dir(&plain).unwrap();
    let off = ExtractOptions {
        smart_folder: false,
        ..Default::default()
    };
    p.extract_with_options(&ids, &plain, &off, &cancel, |_| {})
        .unwrap();
    assert!(plain.join("Assets/One.txt").is_file());
}

#[test]
fn extract_here_uses_package_parent_with_smart_folder() {
    use unity_package_explorer::package::*;
    let source = tempfile::tempdir().unwrap();
    let assets = source.path().join("Assets");
    std::fs::create_dir(&assets).unwrap();
    std::fs::write(assets.join("One.txt"), b"one").unwrap();
    std::fs::write(
        assets.join("One.txt.meta"),
        b"guid: 00112233445566778899aabbccddeeff\n",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    let archive = out.path().join("Here-1.0.unitypackage");
    pack_folder_to_unitypackage(&assets, &archive, true, false).unwrap();
    let dest = extract_here_destination(&archive).unwrap();
    assert_eq!(dest, out.path());
    assert!(extract_here_destination(std::path::Path::new("x.unitypackage")).is_none());
    let cancel = AtomicBool::new(false);
    let p = Package::open(&archive, &cancel, |_| {}).unwrap();
    let ids: Vec<usize> = (0..p.assets.len()).collect();
    p.extract_with_options(&ids, &dest, &ExtractOptions::default(), &cancel, |_| {})
        .unwrap();
    assert!(out.path().join("Here-1.0/Assets/One.txt").is_file());
}
