//! GUID regeneration for `.unitypackage` files.
//!
//! The engine plans a mapping from existing GUIDs to fresh ones, then writes a new package that
//! carries the mapping. The source archive is never modified: output always goes to a temporary
//! file next to the destination, which is renamed into place only after the archive is complete.

use crate::package::{Asset, Blob, Package, cancelled};
use anyhow::{Context, Result, ensure};
use flate2::{Compression, write::GzEncoder};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    io::Write,
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

/// Largest text asset or metadata file that is loaded for reference scanning and rewriting.
const TEXT_LIMIT: u64 = 16 * 1024 * 1024;
const GUID_KEY: &str = "guid:";
const GUID_LEN: usize = 32;
const TEXT_EXTENSIONS: &[&str] = &[
    "prefab",
    "mat",
    "unity",
    "asset",
    "controller",
    "anim",
    "overridecontroller",
    "playable",
    "mask",
    "mixer",
    "lighting",
    "rendertexture",
    "terrainlayer",
    "physicmaterial",
    "physicsmaterial2d",
    "guiskin",
    "fontsettings",
    "flare",
    "cubemap",
    "scenetemplate",
    "signal",
    "preset",
    "spriteatlas",
    "asmdef",
    "asmref",
    "shadergraph",
    "shadersubgraph",
    "vfx",
    "meta",
    "json",
    "txt",
    "yaml",
    "yml",
    "uxml",
    "uss",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GuidScope {
    /// Remap only the selected paths and their descendants.
    #[default]
    Selected,
    /// Remap every asset in the package.
    All,
}

#[derive(Clone, Debug)]
pub struct RegenerateOptions {
    pub scope: GuidScope,
    pub rewrite_refs: bool,
    pub sync_folder_metas: bool,
    pub output: PathBuf,
}

#[derive(Clone, Debug)]
pub struct GuidPreviewRow {
    pub path: String,
    pub old_guid: String,
    pub new_guid: String,
    /// References in other assets that point at `old_guid`.
    pub ref_count: usize,
    /// Whether this asset's own content references a remapped GUID.
    pub will_rewrite: bool,
}

#[derive(Clone, Debug, Default)]
pub struct GuidPlan {
    pub entries: Vec<GuidPreviewRow>,
    pub total_files: usize,
    pub remapped_count: usize,
    pub refs_updated: usize,
    /// Lowercase old GUID to new lowercase GUID.
    pub mapping: HashMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct RegenerateReport {
    pub output: PathBuf,
    pub regenerated: usize,
    pub refs_updated: usize,
    pub total_files: usize,
}

/// Returns `<parent>/<stem>-newguids.unitypackage` for `source`.
pub fn default_output_path(source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("package");
    source.with_file_name(format!("{stem}-newguids.unitypackage"))
}

/// Plans fresh GUIDs for the assets selected by `scope` without writing anything.
pub fn plan_regeneration(
    package: &Package,
    selected_paths: &BTreeSet<String>,
    scope: GuidScope,
    rewrite_refs: bool,
    sync_folder_metas: bool,
) -> Result<GuidPlan> {
    let total_files = package.assets.iter().filter(|a| !a.is_folder()).count();
    let keep = |asset: &Asset| sync_folder_metas || !asset.is_folder();
    let targets: Vec<usize> = match scope {
        GuidScope::All => (0..package.assets.len())
            .filter(|&index| keep(&package.assets[index]))
            .collect(),
        GuidScope::Selected => package
            .selection(selected_paths)
            .into_iter()
            .filter(|&index| keep(&package.assets[index]))
            .collect(),
    };

    let mut used: HashSet<String> = package
        .assets
        .iter()
        .map(|asset| asset.guid.to_ascii_lowercase())
        .collect();
    let mut mapping = HashMap::new();
    for &index in &targets {
        let old = package.assets[index].guid.to_ascii_lowercase();
        mapping.entry(old).or_insert_with(|| fresh_guid(&mut used));
    }

    let mut ref_counts: HashMap<String, usize> = HashMap::new();
    let mut rewriting = HashSet::new();
    let mut refs_updated = 0usize;
    if rewrite_refs && !mapping.is_empty() {
        for (index, asset) in package.assets.iter().enumerate() {
            let own = asset.guid.to_ascii_lowercase();
            let mut hits: Vec<&str> = Vec::new();
            if let Some(blob) = asset.data
                && is_text_asset(asset)
            {
                let bytes = read_text_blob(package, blob, &asset.path)?;
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    hits.extend(mapped_keys(text, &mapping, None));
                }
            }
            if let Some(blob) = asset.meta {
                let bytes = read_text_blob(package, blob, &asset.path)?;
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    let header = header_guid_range(text);
                    hits.extend(mapped_keys(text, &mapping, header.as_ref()));
                }
            }
            if hits.is_empty() {
                continue;
            }
            refs_updated += hits.len();
            rewriting.insert(index);
            for key in hits {
                if key != own {
                    *ref_counts.entry(key.to_owned()).or_default() += 1;
                }
            }
        }
    }

    let mut entries: Vec<GuidPreviewRow> = targets
        .iter()
        .map(|&index| {
            let asset = &package.assets[index];
            let old = asset.guid.to_ascii_lowercase();
            GuidPreviewRow {
                path: asset.path.clone(),
                old_guid: asset.guid.clone(),
                new_guid: mapping[&old].clone(),
                ref_count: ref_counts.get(&old).copied().unwrap_or(0),
                will_rewrite: rewriting.contains(&index),
            }
        })
        .collect();
    entries.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(GuidPlan {
        entries,
        total_files,
        remapped_count: mapping.len(),
        refs_updated,
        mapping,
    })
}

/// Writes a regenerated copy of `package` to `options.output`.
///
/// The output is built in a temporary file beside the destination and renamed on success. Any
/// error or cancellation drops the temporary file. `progress` receives `(done, total, path)`
/// after each asset is written.
pub fn regenerate_package(
    package: &Package,
    plan: &GuidPlan,
    options: &RegenerateOptions,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, usize, &str),
) -> Result<RegenerateReport> {
    let requested = std::path::absolute(&options.output)
        .with_context(|| format!("Cannot resolve {}.", options.output.display()))?;
    let file_name = requested
        .file_name()
        .context("The output path needs a file name.")?
        .to_owned();
    let parent = requested
        .parent()
        .context("The output path needs a parent folder.")?;
    fs::create_dir_all(parent).with_context(|| format!("Cannot create {}.", parent.display()))?;
    let parent = parent
        .canonicalize()
        .with_context(|| format!("Cannot read {}.", parent.display()))?;
    let output = parent.join(file_name);

    let source = std::path::absolute(&package.source).unwrap_or_else(|_| package.source.clone());
    let source = source.canonicalize().unwrap_or(source);
    ensure!(
        output != source,
        "Output path must be different from the source package"
    );

    let mut tmp = tempfile::NamedTempFile::new_in(&parent)
        .with_context(|| format!("Cannot create a temporary file in {}.", parent.display()))?;
    let (refs_updated, regenerated) = write_archive(
        package,
        plan,
        options,
        cancel,
        &mut progress,
        tmp.as_file_mut(),
    )?;
    tmp.persist(&output)
        .with_context(|| format!("Cannot write {}.", output.display()))?;

    Ok(RegenerateReport {
        output: options.output.clone(),
        regenerated,
        refs_updated,
        total_files: package.assets.iter().filter(|a| !a.is_folder()).count(),
    })
}

/// Rewrites every `guid: <hex32>` reference found in `mapping`.
///
/// Keys of `mapping` are lowercase old GUIDs; matching against the text is case-insensitive.
/// Returns the new text and the number of replaced references.
pub fn rewrite_guid_references(text: &str, mapping: &HashMap<String, String>) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut count = 0;
    for range in guid_refs(text) {
        let Some((_, new)) = mapped(mapping, &text[range.clone()]) else {
            continue;
        };
        out.push_str(&text[last..range.start]);
        out.push_str(new);
        last = range.end;
        count += 1;
    }
    if count == 0 {
        return (text.to_owned(), 0);
    }
    out.push_str(&text[last..]);
    (out, count)
}

fn write_archive(
    package: &Package,
    plan: &GuidPlan,
    options: &RegenerateOptions,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(usize, usize, &str),
    file: &mut fs::File,
) -> Result<(usize, usize)> {
    let mut archive = tar::Builder::new(GzEncoder::new(file, Compression::default()));
    let total = package.assets.len();
    let (mut refs_updated, mut regenerated) = (0usize, 0usize);

    for (index, asset) in package.assets.iter().enumerate() {
        cancelled(cancel)?;
        let remapped = plan.mapping.get(&asset.guid.to_ascii_lowercase());
        regenerated += usize::from(remapped.is_some());
        let out_guid = remapped.map_or(asset.guid.as_str(), String::as_str);

        append_entry(
            &mut archive,
            &format!("{out_guid}/pathname"),
            asset.path.as_bytes(),
        )?;
        if let Some(blob) = asset.data {
            let rewrite = options.rewrite_refs && !plan.mapping.is_empty() && is_text_asset(asset);
            let bytes = if rewrite {
                let bytes = read_text_blob(package, blob, &asset.path)?;
                let (bytes, count) = rewrite_bytes(bytes, &plan.mapping);
                refs_updated += count;
                bytes
            } else {
                package
                    .read(blob, u64::MAX)
                    .with_context(|| format!("Cannot read {}.", asset.path))?
            };
            append_entry(&mut archive, &format!("{out_guid}/asset"), &bytes)?;
        }
        if let Some(blob) = asset.meta {
            let bytes = read_text_blob(package, blob, &asset.path)?;
            let new_guid = remapped.map(String::as_str);
            let (bytes, count) = rewrite_meta(
                bytes,
                &asset.guid,
                new_guid,
                options.rewrite_refs,
                &plan.mapping,
            );
            refs_updated += count;
            append_entry(&mut archive, &format!("{out_guid}/asset.meta"), &bytes)?;
        }
        if let Some(blob) = asset.preview {
            let bytes = package
                .read(blob, u64::MAX)
                .with_context(|| format!("Cannot read the preview of {}.", asset.path))?;
            append_entry(&mut archive, &format!("{out_guid}/preview.png"), &bytes)?;
        }
        progress(index + 1, total, asset.path.as_str());
    }

    archive
        .into_inner()
        .and_then(|encoder| encoder.finish())
        .and_then(|file| file.sync_all())
        .with_context(|| format!("Cannot write {}.", options.output.display()))?;
    Ok((refs_updated, regenerated))
}

fn append_entry<W: Write>(archive: &mut tar::Builder<W>, name: &str, bytes: &[u8]) -> Result<()> {
    let mut header = tar::Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o644);
    archive
        .append_data(&mut header, name, bytes)
        .with_context(|| format!("Cannot write {name}."))
}

/// Rewrites a UTF-8 text blob. Binary content is returned unchanged.
fn rewrite_bytes(bytes: Vec<u8>, mapping: &HashMap<String, String>) -> (Vec<u8>, usize) {
    match String::from_utf8(bytes) {
        Ok(text) => {
            let (text, count) = rewrite_guid_references(&text, mapping);
            (text.into_bytes(), count)
        }
        Err(error) => (error.into_bytes(), 0),
    }
}

/// Updates the asset's own `guid:` header (when remapped) and, optionally, other references.
fn rewrite_meta(
    bytes: Vec<u8>,
    own_guid: &str,
    new_guid: Option<&str>,
    rewrite_refs: bool,
    mapping: &HashMap<String, String>,
) -> (Vec<u8>, usize) {
    let mut text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => return (error.into_bytes(), 0),
    };
    if let Some(new_guid) = new_guid
        && let Some(range) = header_guid_range(&text)
            .filter(|range| text[range.clone()].eq_ignore_ascii_case(own_guid))
    {
        text.replace_range(range, new_guid);
    }
    let mut count = 0;
    if rewrite_refs {
        let (rewritten, replaced) = rewrite_guid_references(&text, mapping);
        text = rewritten;
        count = replaced;
    }
    (text.into_bytes(), count)
}

fn read_text_blob(package: &Package, blob: Blob, path: &str) -> Result<Vec<u8>> {
    ensure!(
        blob.size <= TEXT_LIMIT,
        "{} is larger than 16 MiB and its GUID references cannot be rewritten safely.",
        path
    );
    package
        .read(blob, TEXT_LIMIT)
        .with_context(|| format!("Cannot read {path}."))
}

fn is_text_asset(asset: &Asset) -> bool {
    let extension = asset.extension();
    TEXT_EXTENSIONS.contains(&extension.as_str())
}

fn fresh_guid(used: &mut HashSet<String>) -> String {
    loop {
        let guid = uuid::Uuid::new_v4().simple().to_string();
        if used.insert(guid.clone()) {
            return guid;
        }
    }
}

/// Byte ranges of every 32-hex value that follows a standalone `guid:` (optional spaces or tabs).
fn guid_refs(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let bytes = text.as_bytes();
    text.match_indices(GUID_KEY).filter_map(move |(at, key)| {
        // Skip keys such as `m_guid:` where `guid:` is only a suffix of a longer identifier.
        if at > 0 && matches!(bytes[at - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_') {
            return None;
        }
        let mut start = at + key.len();
        while matches!(bytes.get(start), Some(b' ' | b'\t')) {
            start += 1;
        }
        let end = start + GUID_LEN;
        let value = bytes.get(start..end)?;
        let is_hex = value.iter().all(u8::is_ascii_hexdigit);
        (is_hex && !bytes.get(end).is_some_and(u8::is_ascii_hexdigit)).then_some(start..end)
    })
}

/// Returns the range of the `guid:` value on the first `guid:` line (the `.meta` header).
fn header_guid_range(text: &str) -> Option<Range<usize>> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if let Some(value) = line.strip_prefix(GUID_KEY) {
            let lead = value.len() - value.trim_start_matches([' ', '\t']).len();
            let start = offset + GUID_KEY.len() + lead;
            let end = start + GUID_LEN;
            return text
                .get(start..end)
                .filter(|v| v.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(|_| start..end);
        }
        offset += line.len();
    }
    None
}

/// Looks up the 32-hex `value` (any case) in `mapping`, returning `(old, new)`.
fn mapped<'a>(mapping: &'a HashMap<String, String>, value: &str) -> Option<(&'a str, &'a str)> {
    let mut key: [u8; GUID_LEN] = value.as_bytes().try_into().ok()?;
    key.make_ascii_lowercase();
    let key = std::str::from_utf8(&key).ok()?;
    mapping
        .get_key_value(key)
        .map(|(old, new)| (old.as_str(), new.as_str()))
}

/// Old GUIDs referenced in `text` that are remapped, skipping the `skip` range if given.
fn mapped_keys<'a>(
    text: &str,
    mapping: &'a HashMap<String, String>,
    skip: Option<&Range<usize>>,
) -> Vec<&'a str> {
    guid_refs(text)
        .filter(|range| Some(range) != skip)
        .filter_map(|range| mapped(mapping, &text[range]).map(|(old, _)| old))
        .collect()
}
