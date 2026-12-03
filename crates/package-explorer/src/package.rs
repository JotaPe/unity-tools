use anyhow::{Context, Result, bail, ensure};
use flate2::read::MultiGzDecoder;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs::{self, File},
    io::{BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const MAX_CACHE: u64 = 32 * 1024 * 1024 * 1024;
const MAX_PATH: u64 = 16 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct Blob {
    pub offset: u64,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct Asset {
    pub guid: String,
    pub path: String,
    pub data: Option<Blob>,
    pub meta: Option<Blob>,
    pub preview: Option<Blob>,
}

impl Asset {
    pub fn is_folder(&self) -> bool {
        self.data.is_none()
    }
    pub fn size(&self) -> u64 {
        self.data.map_or(0, |blob| blob.size)
    }
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
    pub fn extension(&self) -> String {
        if self.is_folder() {
            return String::new();
        }
        Path::new(self.name())
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
    }
    pub fn parent(&self) -> &str {
        self.path.rsplit_once('/').map_or("", |(parent, _)| parent)
    }
}

pub type PackageIndex = Package;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FolderLayout {
    #[default]
    KeepAssets,
    StripAssets,
    Flatten,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ConflictPolicy {
    #[default]
    Skip,
    RenameWithSuffix,
    Overwrite,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ExtractOptions {
    #[serde(default = "default_true")]
    pub smart_folder: bool,
    pub layout: FolderLayout,
    pub conflict: ConflictPolicy,
    pub include_meta: bool,
    pub include_tilde_folders: bool,
    pub extract_preview_png: bool,
    pub reveal_when_done: bool,
}
fn default_true() -> bool {
    true
}
impl Default for ExtractOptions {
    fn default() -> Self {
        Self {
            smart_folder: true,
            layout: Default::default(),
            conflict: Default::default(),
            include_meta: true,
            include_tilde_folders: true,
            extract_preview_png: false,
            reveal_when_done: false,
        }
    }
}
pub struct Package {
    pub source: PathBuf,
    pub assets: Vec<Asset>,
    pub folders: Vec<String>,
    pub cache_bytes: u64,
    pub packed_bytes: u64,
    pub file_count: usize,
    pub file_bytes: u64,
    pub folder_counts: std::collections::HashMap<String, usize>,
    cache: Mutex<File>,
}

#[derive(Default)]
struct Parts {
    pathname: Option<Blob>,
    data: Option<Blob>,
    meta: Option<Blob>,
    preview: Option<Blob>,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub stage: &'static str,
    pub bytes: u64,
    pub items: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtractActivityStatus {
    Extracting,
    Extracted,
    Skipped,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractActivity {
    pub path: String,
    pub size: u64,
    pub status: ExtractActivityStatus,
}

#[derive(Clone, Debug)]
pub struct ExtractProgress {
    pub stage: &'static str,
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_written: u64,
    pub bytes_total: u64,
    pub skipped: usize,
    pub current_path: Option<String>,
    pub activity: Option<ExtractActivity>,
    pub destination: Option<PathBuf>,
}

fn is_excluded_tilde(asset: &Asset, include_tilde_folders: bool) -> bool {
    !include_tilde_folders
        && (asset.parent().split('/').any(|s| s.ends_with('~'))
            || (asset.is_folder() && asset.name().ends_with('~')))
}

pub fn cancelled(cancel: &AtomicBool) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), "Operation canceled.");
    Ok(())
}

impl Package {
    pub fn open(
        path: &Path,
        cancel: &AtomicBool,
        mut progress: impl FnMut(Progress),
    ) -> Result<Self> {
        let source =
            File::open(path).with_context(|| format!("Cannot open {}.", path.display()))?;
        let mut decoder = MultiGzDecoder::new(BufReader::new(source));
        let mut cache =
            tempfile::tempfile().context("Cannot create the temporary package cache.")?;
        let mut buffer = vec![0u8; 128 * 1024];
        let mut total = 0u64;
        let mut last_update = Instant::now();
        loop {
            cancelled(cancel)?;
            let count = decoder
                .read(&mut buffer)
                .context("Cannot decompress the package. The file can be damaged or incomplete.")?;
            if count == 0 {
                break;
            }
            total += count as u64;
            ensure!(
                total <= MAX_CACHE,
                "The package exceeds the 32 GiB temporary cache limit."
            );
            cache.write_all(&buffer[..count]).context("Cannot write the package cache. Make sure that the temporary drive has free space.")?;
            if last_update.elapsed() > Duration::from_millis(80) {
                progress(Progress {
                    stage: "Reading package",
                    bytes: total,
                    items: 0,
                });
                last_update = Instant::now();
            }
        }
        cache.rewind()?;
        let mut groups = BTreeMap::<String, Parts>::new();
        {
            let mut archive = tar::Archive::new(BufReader::new(&mut cache));
            for entry in archive
                .entries()
                .context("Cannot read the package archive.")?
            {
                cancelled(cancel)?;
                let entry = entry.context("Cannot read an archive entry.")?;
                if entry.header().entry_type().is_dir() {
                    continue;
                }
                ensure!(
                    entry.header().entry_type().is_file(),
                    "The package contains an unsupported archive link or special file."
                );
                let path = entry.path()?.into_owned();
                let name = path
                    .to_str()
                    .context("An archive path is not valid UTF-8.")?
                    .trim_start_matches("./");
                let Some((guid, member)) = name.split_once('/') else {
                    continue;
                };
                if member.contains('/') {
                    continue;
                }
                let parts = groups.entry(guid.to_owned()).or_default();
                let slot = match member {
                    "pathname" => &mut parts.pathname,
                    "asset" => &mut parts.data,
                    "asset.meta" => &mut parts.meta,
                    "preview.png" => &mut parts.preview,
                    _ => continue,
                };
                ensure!(
                    slot.is_none(),
                    "The package repeats the archive entry {name}."
                );
                *slot = Some(Blob {
                    offset: entry.raw_file_position(),
                    size: entry.size(),
                });
                if last_update.elapsed() > Duration::from_millis(80) {
                    progress(Progress {
                        stage: "Indexing files",
                        bytes: total,
                        items: groups.len(),
                    });
                    last_update = Instant::now();
                }
            }
        }
        let mut assets = Vec::new();
        let mut folders = BTreeSet::new();
        let mut seen = HashSet::new();
        for (guid, parts) in groups {
            cancelled(cancel)?;
            let Some(blob) = parts.pathname else {
                continue;
            };
            ensure!(blob.size <= MAX_PATH, "An asset path exceeds 16 KiB.");
            let bytes = read_file_blob(&mut cache, blob, MAX_PATH)?;
            let text = std::str::from_utf8(&bytes)
                .context("An asset path is not valid UTF-8.")?
                .trim_start_matches('\u{feff}');
            let path = safe_path(text.lines().next().unwrap_or(""))?;
            ensure!(
                seen.insert(path.to_lowercase()),
                "The package contains conflicting paths: {path}."
            );
            let mut parent = path.as_str();
            if parts.data.is_none() {
                folders.insert(path.clone());
            }
            while let Some((prefix, _)) = parent.rsplit_once('/') {
                folders.insert(prefix.to_owned());
                parent = prefix;
            }
            assets.push(Asset {
                guid,
                path,
                data: parts.data,
                meta: parts.meta,
                preview: parts.preview,
            });
        }
        ensure!(
            !assets.is_empty(),
            "The package does not contain any asset paths."
        );
        assets.sort_by_cached_key(|asset| asset.path.to_lowercase());
        progress(Progress {
            stage: "Ready",
            bytes: total,
            items: assets.len(),
        });
        let mut folder_counts = std::collections::HashMap::new();
        let (mut file_count, mut file_bytes) = (0, 0);
        for asset in assets.iter().filter(|a| !a.is_folder()) {
            file_count += 1;
            file_bytes += asset.size();
            let mut prefix = asset.path.as_str();
            while let Some((folder, _)) = prefix.rsplit_once('/') {
                *folder_counts.entry(folder.to_owned()).or_default() += 1;
                prefix = folder;
            }
        }
        Ok(Self {
            packed_bytes: std::fs::metadata(path).map_or(0, |m| m.len()),
            file_count,
            file_bytes,
            folder_counts,
            source: path.to_owned(),
            assets,
            folders: folders.into_iter().collect(),
            cache_bytes: total,
            cache: Mutex::new(cache),
        })
    }

    pub fn read(&self, blob: Blob, limit: u64) -> Result<Vec<u8>> {
        let mut file = self
            .cache
            .lock()
            .map_err(|_| anyhow::anyhow!("The package cache is unavailable."))?;
        read_file_blob(&mut file, blob, limit)
    }

    pub fn selection(&self, paths: &BTreeSet<String>) -> Vec<usize> {
        self.assets
            .iter()
            .enumerate()
            .filter(|(_, asset)| {
                let mut path = asset.path.as_str();
                loop {
                    if paths.contains(path) {
                        return true;
                    }
                    match path.rsplit_once('/') {
                        Some((prefix, _)) => path = prefix,
                        None => return false,
                    }
                }
            })
            .map(|(index, _)| index)
            .collect()
    }

    pub(crate) fn planned_totals(&self, ids: &[usize], options: &ExtractOptions) -> (usize, u64) {
        let mut files_total = 0usize;
        let mut bytes_total = 0u64;
        for &id in ids {
            let Some(asset) = self.assets.get(id) else {
                continue;
            };
            if asset.is_folder() || is_excluded_tilde(asset, options.include_tilde_folders) {
                continue;
            }
            files_total += 1;
            bytes_total = bytes_total.saturating_add(asset.data.map_or(0, |b| b.size));
            if options.include_meta {
                bytes_total = bytes_total.saturating_add(asset.meta.map_or(0, |b| b.size));
            }
            if options.extract_preview_png {
                bytes_total = bytes_total.saturating_add(asset.preview.map_or(0, |b| b.size));
            }
        }
        (files_total, bytes_total)
    }

    pub fn extract(
        &self,
        ids: &[usize],
        destination: &Path,
        include_meta: bool,
        cancel: &AtomicBool,
        progress: impl FnMut(Progress),
    ) -> Result<ExtractReport> {
        self.extract_with_options(
            ids,
            destination,
            &ExtractOptions {
                include_meta,
                smart_folder: false,
                ..Default::default()
            },
            cancel,
            progress,
        )
    }

    pub fn extract_with_options(
        &self,
        ids: &[usize],
        destination: &Path,
        options: &ExtractOptions,
        cancel: &AtomicBool,
        mut progress: impl FnMut(Progress),
    ) -> Result<ExtractReport> {
        self.extract_with_progress(ids, destination, options, cancel, None, |p| {
            progress(Progress {
                stage: p.stage,
                bytes: p.bytes_written,
                items: p.files_done,
            })
        })
    }

    pub fn extract_with_progress(
        &self,
        ids: &[usize],
        destination: &Path,
        options: &ExtractOptions,
        cancel: &AtomicBool,
        reveal_when_done: Option<&AtomicBool>,
        mut progress: impl FnMut(ExtractProgress),
    ) -> Result<ExtractReport> {
        ensure!(
            destination.is_dir(),
            "The extraction destination is not a folder."
        );
        ensure!(
            !is_link(&fs::symlink_metadata(destination)?),
            "Choose a destination that is not a link or junction."
        );
        let smart = if options.smart_folder {
            smart_folder_name(&self.source)
        } else {
            None
        };
        let target = match smart {
            Some(name)
                if destination
                    .file_name()
                    .is_none_or(|n| n.to_string_lossy() != name) =>
            {
                let dir = destination.join(&name);
                match fs::symlink_metadata(&dir) {
                    Ok(meta) => ensure!(
                        meta.is_dir() && !is_link(&meta),
                        "Cannot create the package folder '{name}' here."
                    ),
                    Err(_) => fs::create_dir(&dir)?,
                }
                dir
            }
            _ => destination.to_owned(),
        };
        let root = target.canonicalize()?;
        let (files_total, bytes_total) = self.planned_totals(ids, options);
        progress(ExtractProgress {
            stage: "Preparing extraction",
            files_done: 0,
            files_total,
            bytes_written: 0,
            bytes_total,
            skipped: 0,
            current_path: None,
            activity: None,
            destination: Some(root.clone()),
        });
        let mut report = ExtractReport::default();
        let mut outputs = HashSet::new();
        let mut files_done = 0usize;
        let mut last_emit = Instant::now();
        for &id in ids {
            if cancel.load(Ordering::Relaxed) {
                report.canceled = true;
                break;
            }
            let Some(asset) = self.assets.get(id) else {
                continue;
            };
            if is_excluded_tilde(asset, options.include_tilde_folders) {
                continue;
            }
            let folder = asset.is_folder();
            let prev_skipped = report.skipped.len();
            let prev_files = report.files;
            if !folder && (files_done < 4 || last_emit.elapsed() >= Duration::from_millis(30)) {
                progress(ExtractProgress {
                    stage: "Extracting files...",
                    files_done,
                    files_total,
                    bytes_written: report.bytes,
                    bytes_total,
                    skipped: report.skipped.len(),
                    current_path: Some(asset.path.clone()),
                    activity: Some(ExtractActivity {
                        path: asset.path.clone(),
                        size: asset.size(),
                        status: ExtractActivityStatus::Extracting,
                    }),
                    destination: None,
                });
            }
            let outcome = (|| -> Result<()> {
                let original = safe_path(&asset.path)?;
                let base = match options.layout {
                    FolderLayout::KeepAssets => original.as_str(),
                    FolderLayout::StripAssets if folder && original == "Assets" => return Ok(()),
                    FolderLayout::StripAssets => {
                        original.strip_prefix("Assets/").unwrap_or(&original)
                    }
                    FolderLayout::Flatten if folder => return Ok(()),
                    FolderLayout::Flatten => asset.name(),
                };
                let parts = [
                    ("", asset.data),
                    (".meta", asset.meta.filter(|_| options.include_meta)),
                    (
                        ".preview.png",
                        asset.preview.filter(|_| options.extract_preview_png),
                    ),
                ];
                let mut relative = base.to_owned();
                if options.conflict == ConflictPolicy::RenameWithSuffix && !folder {
                    let path = Path::new(base);
                    for n in 1.. {
                        if !parts.iter().any(|(s, b)| {
                            let c = format!("{relative}{s}");
                            b.is_some()
                                && (outputs.contains(&c.to_lowercase())
                                    || fs::symlink_metadata(root.join(c)).is_ok())
                        }) {
                            break;
                        }
                        let stem = path.file_stem().unwrap().to_string_lossy();
                        let ext = path
                            .extension()
                            .map(|e| format!(".{}", e.to_string_lossy()))
                            .unwrap_or_default();
                        relative = path
                            .with_file_name(format!("{stem} ({n}){ext}"))
                            .to_string_lossy()
                            .replace('\\', "/");
                    }
                }
                if folder {
                    safe_directories(&root, Path::new(&relative))?;
                }
                for (suffix, blob) in parts {
                    if let Some(blob) = blob {
                        let target = format!("{relative}{suffix}");
                        self.export_blob(
                            &root,
                            &target,
                            blob,
                            options.conflict,
                            cancel,
                            &mut report,
                        )?;
                        outputs.insert(target.to_lowercase());
                    }
                }
                Ok(())
            })();
            let had_error = if let Err(error) = outcome {
                if cancel.load(Ordering::Relaxed) {
                    report.canceled = true;
                    break;
                }
                report.errors.push(format!("{}: {error:#}", asset.path));
                true
            } else {
                false
            };
            if !folder {
                files_done += 1;
                let status = if had_error {
                    ExtractActivityStatus::Error
                } else if report.skipped.len() > prev_skipped && report.files == prev_files {
                    ExtractActivityStatus::Skipped
                } else {
                    ExtractActivityStatus::Extracted
                };
                if files_done <= 8
                    || files_done == files_total
                    || status != ExtractActivityStatus::Extracted
                    || last_emit.elapsed() >= Duration::from_millis(30)
                {
                    progress(ExtractProgress {
                        stage: "Extracting files...",
                        files_done,
                        files_total,
                        bytes_written: report.bytes,
                        bytes_total,
                        skipped: report.skipped.len(),
                        current_path: Some(asset.path.clone()),
                        activity: Some(ExtractActivity {
                            path: asset.path.clone(),
                            size: asset.size(),
                            status,
                        }),
                        destination: None,
                    });
                    last_emit = Instant::now();
                }
            }
        }
        let should_reveal = reveal_when_done
            .map(|flag| flag.load(Ordering::Relaxed))
            .unwrap_or(options.reveal_when_done);
        if should_reveal
            && !report.canceled
            && let Err(err) = reveal_in_file_manager(&root)
        {
            report.errors.push(err.to_string());
        }
        Ok(report)
    }

    fn export_blob(
        &self,
        root: &Path,
        relative: &str,
        blob: Blob,
        conflict: ConflictPolicy,
        cancel: &AtomicBool,
        report: &mut ExtractReport,
    ) -> Result<()> {
        let relative = safe_path(relative)?;
        let path = root.join(&relative);
        safe_directories(root, Path::new(&relative).parent().unwrap())?;
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if conflict != ConflictPolicy::Overwrite {
                report.skipped.push(relative);
                return Ok(());
            }
            ensure!(
                meta.is_file() && !is_link(&meta),
                "Cannot overwrite a link or directory."
            );
        }
        let mut output = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        let result = (|| -> Result<()> {
            let mut input = self
                .cache
                .lock()
                .map_err(|_| anyhow::anyhow!("The package cache is unavailable."))?;
            input.seek(SeekFrom::Start(blob.offset))?;
            let mut remaining = blob.size;
            let mut buffer = vec![0u8; 128 * 1024];
            while remaining > 0 {
                cancelled(cancel)?;
                let amount = remaining.min(buffer.len() as u64) as usize;
                input.read_exact(&mut buffer[..amount])?;
                output.write_all(&buffer[..amount])?;
                remaining -= amount as u64;
            }
            output.flush()?;
            Ok(())
        })();
        result?;
        if conflict == ConflictPolicy::Overwrite {
            output.persist(path)?;
        } else if let Err(err) = output.persist_noclobber(path) {
            if err.error.kind() == std::io::ErrorKind::AlreadyExists {
                report.skipped.push(relative);
                return Ok(());
            }
            return Err(err.into());
        }
        report.files += 1;
        report.bytes += blob.size;
        Ok(())
    }
}

fn read_file_blob(file: &mut File, blob: Blob, limit: u64) -> Result<Vec<u8>> {
    ensure!(
        blob.size <= limit,
        "The file exceeds the preview size limit."
    );
    let size = usize::try_from(blob.size).context("The file is too large for this system.")?;
    file.seek(SeekFrom::Start(blob.offset))?;
    let mut bytes = vec![0u8; size];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    let path = std::path::absolute(path)?;
    #[cfg(windows)]
    std::process::Command::new("explorer.exe")
        .arg("/select,")
        .arg(path)
        .spawn()?;
    #[cfg(not(windows))]
    std::process::Command::new("xdg-open")
        .arg(path.parent().unwrap_or(&path))
        .spawn()?;
    Ok(())
}

/// Stage of a packing run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PackStage {
    /// Entries are collected.
    #[default]
    Scanning,
    /// Entries are written to the archive.
    Packing,
}

impl PackStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Scanning => "Scanning",
            Self::Packing => "Packing",
        }
    }
}

impl std::fmt::Display for PackStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Debug, Default)]
pub struct PackProgress {
    /// `Scanning` while entries are collected, then `Packing` while they are written.
    pub stage: PackStage,
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// Package pathname of the current entry, e.g. `Assets/Scripts/A.cs`.
    pub current_path: String,
}

#[derive(Clone, Debug, Default)]
pub struct PackSummary {
    pub files: usize,
    pub folders: usize,
    pub bytes: u64,
    pub output: PathBuf,
    pub canceled: bool,
}

/// Marker error carried by the io error that aborts a packing copy on cancel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackCanceled;

impl std::fmt::Display for PackCanceled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The packing was canceled.")
    }
}

impl std::error::Error for PackCanceled {}

struct PackReporter<F: FnMut(&PackProgress)> {
    progress: PackProgress,
    report: F,
    last: Instant,
}

impl<F: FnMut(&PackProgress)> PackReporter<F> {
    fn emit(&mut self, force: bool) {
        if force || self.last.elapsed() >= Duration::from_millis(100) {
            (self.report)(&self.progress);
            self.last = Instant::now();
        }
    }
}

/// Streams a file into the archive while advancing the byte progress and honouring cancel,
/// so that a single multi-gigabyte asset still moves the bar.
struct PackReader<'a, F: FnMut(&PackProgress)> {
    inner: std::io::Take<File>,
    reporter: &'a mut PackReporter<F>,
    cancel: &'a AtomicBool,
    first: bool,
}

impl<F: FnMut(&PackProgress)> Read for PackReader<'_, F> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other(PackCanceled));
        }
        let count = self.inner.read(buffer)?;
        let progress = &mut self.reporter.progress;
        progress.bytes_done += count as u64;
        progress.bytes_total = progress.bytes_total.max(progress.bytes_done);
        let first = std::mem::take(&mut self.first);
        self.reporter.emit(first);
        Ok(count)
    }
}

fn is_pack_canceled(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause.downcast_ref::<PackCanceled>().is_some()
            || cause
                .downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.get_ref().is_some_and(|inner| inner.is::<PackCanceled>()))
    })
}

struct PackEntry {
    path: PathBuf,
    pathname: String,
    guid: String,
    meta: Option<PathBuf>,
    size: Option<u64>,
}

pub(crate) fn meta_guid(path: &Path) -> Result<Option<String>> {
    use std::io::BufRead;
    for line in BufReader::new(File::open(path)?.take(64 * 1024)).lines() {
        let line = line?;
        if let Some(value) = line.strip_prefix("guid:") {
            let id = value.trim();
            ensure!(
                id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid GUID in {}",
                path.display()
            );
            return Ok(Some(id.to_ascii_lowercase()));
        }
    }
    Ok(None)
}
pub fn pack_folder_to_unitypackage(
    source_dir: &Path,
    output_path: &Path,
    include_meta: bool,
    include_tilde_folders: bool,
) -> Result<PackSummary> {
    pack_folder_with_progress(
        source_dir,
        output_path,
        include_meta,
        include_tilde_folders,
        &AtomicBool::new(false),
        |_| {},
    )
}

/// Packs a folder into a `.unitypackage`, reporting progress and honouring `cancel`.
///
/// A first pass scans the folder ([`PackStage::Scanning`]), then the entries are written
/// ([`PackStage::Packing`]). On cancel the temporary file is removed, the output path is left
/// untouched and `PackSummary::canceled` is `true`.
pub fn pack_folder_with_progress(
    source_dir: &Path,
    output_path: &Path,
    include_meta: bool,
    include_tilde_folders: bool,
    cancel: &AtomicBool,
    progress: impl FnMut(&PackProgress),
) -> Result<PackSummary> {
    use flate2::{Compression, write::GzEncoder};
    let root = source_dir
        .canonicalize()
        .with_context(|| format!("Cannot read {}.", source_dir.display()))?;
    ensure!(root.is_dir(), "Source must be a directory");
    let out = std::path::absolute(output_path)
        .with_context(|| format!("Cannot resolve {}.", output_path.display()))?;
    let out_parent = out.parent().context("Missing output parent")?.to_owned();
    let parent = out_parent
        .canonicalize()
        .with_context(|| format!("Cannot read the output folder {}.", out_parent.display()))?;
    let out = parent.join(out.file_name().context("Invalid output filename")?);
    let mut tmp = tempfile::NamedTempFile::new_in(&parent)
        .with_context(|| format!("Cannot create a temporary file in {}.", parent.display()))?;
    let tmp_path = tmp.path().to_owned();

    let mut reporter = PackReporter {
        progress: PackProgress {
            stage: PackStage::Scanning,
            ..Default::default()
        },
        report: progress,
        last: Instant::now(),
    };
    reporter.emit(true);

    let mut entries = Vec::new();
    let mut summary = PackSummary {
        output: out.clone(),
        ..Default::default()
    };
    let mut guids = HashSet::new();
    let mut dirs = vec![root.clone()];
    let (mut scanned_files, mut scanned_bytes) = (0usize, 0u64);
    while let Some(dir) = dirs.pop() {
        let listing =
            fs::read_dir(&dir).with_context(|| format!("Cannot read {}.", dir.display()))?;
        for entry in listing {
            if cancel.load(Ordering::Relaxed) {
                summary.canceled = true;
                return Ok(summary);
            }
            let path = entry
                .with_context(|| format!("Cannot read {}.", dir.display()))?
                .path();
            if path == out || path == tmp_path {
                continue;
            }
            let m = fs::symlink_metadata(&path)
                .with_context(|| format!("Cannot read {}.", path.display()))?;
            if is_link(&m) || (!m.is_file() && !m.is_dir()) {
                continue;
            }
            let name = path
                .file_name()
                .unwrap()
                .to_str()
                .with_context(|| format!("Non-UTF8 asset name in {}.", dir.display()))?;
            if (!include_tilde_folders && m.is_dir() && name.ends_with('~'))
                || name.to_ascii_lowercase().ends_with(".meta")
            {
                continue;
            }
            let rel = path
                .strip_prefix(&root)?
                .to_str()
                .with_context(|| format!("Non-UTF8 asset path: {}", path.display()))?
                .replace(std::path::MAIN_SEPARATOR, "/");
            let pathname = safe_path(&format!("Assets/{rel}"))
                .with_context(|| format!("Cannot pack {}.", path.display()))?;
            let meta = path.with_file_name(format!("{name}.meta"));
            let has_meta = match fs::symlink_metadata(&meta) {
                Ok(m) => m.is_file() && !is_link(&m),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
                Err(e) => {
                    return Err(
                        anyhow::Error::new(e).context(format!("Cannot read {}.", meta.display()))
                    );
                }
            };
            let guid = if has_meta {
                meta_guid(&meta)
                    .with_context(|| format!("Cannot read {}.", meta.display()))?
                    .with_context(|| {
                        format!("Missing GUID in Unity metadata: {}", meta.display())
                    })?
            } else {
                uuid::Uuid::new_v4().simple().to_string()
            };
            ensure!(
                guids.insert(guid.clone()),
                "Duplicate GUID: {guid} ({})",
                path.display()
            );
            if m.is_file() {
                scanned_files += 1;
                scanned_bytes += m.len();
                reporter.progress.files_total = scanned_files;
                reporter.progress.bytes_total = scanned_bytes;
            } else {
                dirs.push(path.clone());
            }
            reporter.progress.current_path = pathname.clone();
            reporter.emit(false);
            entries.push(PackEntry {
                path,
                pathname,
                guid,
                meta: (include_meta && has_meta).then_some(meta),
                size: m.is_file().then_some(m.len()),
            });
        }
    }
    reporter.progress.current_path.clear();
    reporter.emit(true);

    reporter.progress.stage = PackStage::Packing;
    reporter.emit(true);
    let mut tar = tar::Builder::new(GzEncoder::new(tmp.as_file_mut(), Compression::default()));
    let mut canceled = false;
    for (index, entry) in entries.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            canceled = true;
            break;
        }
        reporter.progress.current_path = entry.pathname.clone();
        reporter.emit(index == 0);
        let guid = &entry.guid;
        let mut header = tar::Header::new_gnu();
        header.set_size(entry.pathname.len() as u64);
        header.set_mode(0o644);
        tar.append_data(
            &mut header,
            format!("{guid}/pathname"),
            entry.pathname.as_bytes(),
        )
        .with_context(|| format!("Cannot pack {}.", entry.path.display()))?;
        if entry.size.is_some() {
            let file = File::open(&entry.path)
                .with_context(|| format!("Cannot open {}.", entry.path.display()))?;
            let size = file
                .metadata()
                .with_context(|| format!("Cannot read {}.", entry.path.display()))?
                .len();
            let mut header = tar::Header::new_gnu();
            header.set_size(size);
            header.set_mode(0o644);
            let before = reporter.progress.bytes_done;
            let reader = PackReader {
                inner: file.take(size),
                reporter: &mut reporter,
                cancel,
                first: true,
            };
            if let Err(error) = tar
                .append_data(&mut header, format!("{guid}/asset"), reader)
                .with_context(|| format!("Cannot pack {}.", entry.path.display()))
            {
                if is_pack_canceled(&error) {
                    canceled = true;
                    break;
                }
                return Err(error);
            }
            let copied = reporter.progress.bytes_done - before;
            ensure!(
                copied == size,
                "{} changed while packing ({copied} of {size} bytes)",
                entry.path.display()
            );
            reporter.progress.files_done += 1;
            summary.files += 1;
            summary.bytes += size;
        } else {
            summary.folders += 1;
        }
        if let Some(meta) = &entry.meta {
            tar.append_path_with_name(meta, format!("{guid}/asset.meta"))
                .with_context(|| format!("Cannot pack {}.", meta.display()))?;
        }
        reporter.emit(false);
    }
    if canceled || cancel.load(Ordering::Relaxed) {
        drop(tar);
        drop(tmp);
        summary.canceled = true;
        return Ok(summary);
    }
    tar.into_inner()
        .and_then(|encoder| encoder.finish())
        .and_then(|file| file.sync_all())
        .with_context(|| format!("Cannot write {}.", out.display()))?;
    tmp.persist(&out)
        .with_context(|| format!("Cannot write {}.", out.display()))?;
    reporter.progress.current_path.clear();
    reporter.progress.files_total = summary.files;
    reporter.progress.files_done = summary.files;
    reporter.progress.bytes_total = summary.bytes.max(reporter.progress.bytes_done);
    reporter.progress.bytes_done = reporter.progress.bytes_total;
    reporter.emit(true);
    Ok(summary)
}

#[derive(Clone, Default, Debug)]
pub struct ExtractReport {
    pub files: usize,
    pub bytes: u64,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
    pub canceled: bool,
}

/// Destination for "Extract Here": the directory containing the package file.
pub fn extract_here_destination(package_source: &Path) -> Option<PathBuf> {
    package_source
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
}

/// Folder name derived from the package file name, e.g. `Tool-1.0.unitypackage` -> `Tool-1.0`.
pub fn smart_folder_name(source: &Path) -> Option<String> {
    let stem = source.file_stem()?.to_string_lossy();
    let name: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim().trim_end_matches('.').trim().to_owned();
    (!name.is_empty() && name != "." && name != "..").then_some(name)
}

pub fn safe_path(path: &str) -> Result<String> {
    let path = path.replace('\\', "/");
    ensure!(
        !path.is_empty() && !path.starts_with('/'),
        "The asset path is empty or absolute."
    );
    for component in path.split('/') {
        ensure!(
            !component.is_empty() && component != "." && component != "..",
            "The asset path contains an invalid folder name."
        );
        ensure!(
            !component.ends_with([' ', '.']),
            "A path component ends with a dot or space."
        );
        ensure!(
            !component
                .chars()
                .any(|c| c.is_control() || "<>:\"|?*".contains(c)),
            "The asset path contains characters that Windows does not support."
        );
        let stem = component.split('.').next().unwrap_or("").to_uppercase();
        let numbered = stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"));
        ensure!(
            !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                && !numbered.is_some_and(|s| matches!(
                    s,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )),
            "The asset path uses a Windows device name."
        );
    }
    Ok(path)
}

pub(crate) fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_type().is_symlink() || meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn safe_directories(root: &Path, relative: &Path) -> Result<()> {
    let mut current = root.to_owned();
    for part in relative.components() {
        if !matches!(part, std::path::Component::Normal(_)) {
            bail!("The output folder contains an invalid path component.");
        }
        current.push(part);
        match fs::create_dir(&current) {
            Ok(()) => (),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error.into()),
        }
        let meta = fs::symlink_metadata(&current)?;
        ensure!(
            meta.is_dir() && !is_link(&meta),
            "An output folder is a link, junction, or file: {}.",
            current.display()
        );
        ensure!(
            current.canonicalize()?.starts_with(root),
            "An output folder leaves the destination."
        );
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;

    #[test]
    fn removes_the_temporary_cache_when_the_package_closes() {
        let source = tempfile::NamedTempFile::new().unwrap();
        let mut archive = tar::Builder::new(GzEncoder::new(
            source.reopen().unwrap(),
            Compression::fast(),
        ));
        let bytes = b"Assets/Empty";
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        archive
            .append_data(&mut header, "folder/pathname", &bytes[..])
            .unwrap();
        archive.into_inner().unwrap().finish().unwrap();
        let package = Package::open(source.path(), &AtomicBool::new(false), |_| {}).unwrap();
        let cache_path = {
            let file = package.cache.lock().unwrap();
            let mut buffer = vec![0u16; 32768];
            // SAFETY: the guard keeps the handle open, and buffer has the advertised number of writable UTF-16 units.
            let length = unsafe {
                GetFinalPathNameByHandleW(
                    file.as_raw_handle(),
                    buffer.as_mut_ptr(),
                    buffer.len() as u32,
                    0,
                )
            };
            assert!(length > 0 && (length as usize) < buffer.len());
            PathBuf::from(std::ffi::OsString::from_wide(&buffer[..length as usize]))
        };
        assert!(cache_path.exists());
        drop(package);
        assert!(
            !cache_path.exists(),
            "The temporary cache remained after the package closed."
        );
    }
}

#[cfg(test)]
mod extract_progress_tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};

    fn build_package(entries: &[(&str, &[u8])]) -> (tempfile::NamedTempFile, Package) {
        let source = tempfile::NamedTempFile::new().unwrap();
        let mut archive = tar::Builder::new(GzEncoder::new(
            source.reopen().unwrap(),
            Compression::fast(),
        ));
        for (name, bytes) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            archive.append_data(&mut header, name, *bytes).unwrap();
        }
        archive.into_inner().unwrap().finish().unwrap();
        let package = Package::open(source.path(), &AtomicBool::new(false), |_| {}).unwrap();
        (source, package)
    }

    #[test]
    fn extract_with_progress_reports_totals_activities_and_excludes_tilde_folders() {
        let (_source, package) = build_package(&[
            ("dir/pathname", b"Assets/Scripts"),
            ("a/pathname", b"Assets/Scripts/A.cs"),
            ("a/asset", b"0123456789"),
            ("a/asset.meta", b"meta1"),
            ("a/preview.png", b"png1"),
            ("b/pathname", b"Assets/Scripts/B.cs"),
            ("b/asset", b"01234567890123456789"),
            ("b/asset.meta", b"meta22"),
            ("tilde_dir/pathname", b"Assets/Docs~"),
            ("tilde_file/pathname", b"Assets/Docs~/Readme.md"),
            ("tilde_file/asset", b"ignored tilde payload"),
        ]);
        let output = tempfile::tempdir().unwrap();
        let ids: Vec<usize> = (0..package.assets.len()).collect();
        let options = ExtractOptions {
            smart_folder: false,
            include_meta: true,
            include_tilde_folders: false,
            extract_preview_png: true,
            reveal_when_done: false,
            ..Default::default()
        };
        let mut events = Vec::new();
        let report = package
            .extract_with_progress(
                &ids,
                output.path(),
                &options,
                &AtomicBool::new(false),
                None,
                |p| events.push(p),
            )
            .unwrap();

        assert!(report.errors.is_empty());
        assert!(!report.canceled);
        assert_eq!(report.files, 5);
        assert_eq!(report.bytes, 45);
        assert!(!output.path().join("Assets/Docs~").exists());

        let first = events.first().expect("initial progress event");
        assert_eq!(first.stage, "Preparing extraction");
        assert_eq!(first.files_done, 0);
        assert_eq!(first.files_total, 2);
        assert_eq!(first.bytes_written, 0);
        assert_eq!(first.bytes_total, 45);
        assert_eq!(first.skipped, 0);
        assert_eq!(
            first.destination,
            Some(output.path().canonicalize().unwrap())
        );
        assert!(first.current_path.is_none());
        assert!(first.activity.is_none());

        let activities: Vec<_> = events.iter().filter_map(|e| e.activity.as_ref()).collect();
        assert!(activities.iter().any(|a| {
            a.path == "Assets/Scripts/A.cs"
                && a.size == 10
                && a.status == ExtractActivityStatus::Extracting
        }));
        assert!(activities.iter().any(|a| {
            a.path == "Assets/Scripts/A.cs"
                && a.size == 10
                && a.status == ExtractActivityStatus::Extracted
        }));
        assert!(activities.iter().any(|a| {
            a.path == "Assets/Scripts/B.cs"
                && a.size == 20
                && a.status == ExtractActivityStatus::Extracted
        }));
        assert!(!activities.iter().any(|a| a.path.contains("Docs~")));

        let last = events.last().expect("final progress event");
        assert_eq!(last.files_done, 2);
        assert_eq!(last.files_total, 2);
        assert_eq!(last.bytes_written, 45);
        assert_eq!(last.bytes_total, 45);
        assert_eq!(last.skipped, 0);
    }

    #[test]
    fn extract_with_progress_reports_skipped_cancel_and_atomic_reveal_override() {
        let (_source, package) = build_package(&[
            ("a/pathname", b"Assets/A.cs"),
            ("a/asset", b"alpha"),
            ("b/pathname", b"Assets/B.cs"),
            ("b/asset", b"beta!"),
        ]);
        let output = tempfile::tempdir().unwrap();
        let ids: Vec<usize> = (0..package.assets.len()).collect();
        let options = ExtractOptions {
            smart_folder: false,
            include_meta: false,
            conflict: ConflictPolicy::Skip,
            reveal_when_done: true,
            ..Default::default()
        };
        let reveal_override = AtomicBool::new(false);
        let first_report = package
            .extract_with_progress(
                &ids,
                output.path(),
                &options,
                &AtomicBool::new(false),
                Some(&reveal_override),
                |_| {},
            )
            .unwrap();
        assert_eq!(first_report.files, 2);
        assert!(first_report.errors.is_empty());

        let mut second_events = Vec::new();
        let second_report = package
            .extract_with_progress(
                &ids,
                output.path(),
                &options,
                &AtomicBool::new(false),
                Some(&reveal_override),
                |p| second_events.push(p),
            )
            .unwrap();
        assert_eq!(second_report.files, 0);
        assert_eq!(second_report.skipped.len(), 2);
        assert!(second_report.errors.is_empty());
        let skipped_activities: Vec<_> = second_events
            .iter()
            .filter_map(|e| e.activity.as_ref())
            .filter(|a| a.status == ExtractActivityStatus::Skipped)
            .collect();
        assert_eq!(skipped_activities.len(), 2);
        assert_eq!(second_events.last().unwrap().skipped, 2);

        let cancel_dir = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let canceled_report = package
            .extract_with_progress(
                &ids,
                cancel_dir.path(),
                &options,
                &cancel,
                Some(&reveal_override),
                |p| {
                    if p.activity
                        .as_ref()
                        .is_some_and(|a| a.status == ExtractActivityStatus::Extracting)
                    {
                        cancel.store(true, Ordering::Relaxed);
                    }
                },
            )
            .unwrap();
        assert!(canceled_report.canceled);
        assert_eq!(canceled_report.files, 0);
    }
}
