use crate::{
    package::{
        ConflictPolicy, ExtractActivity, ExtractActivityStatus, ExtractOptions, ExtractReport,
        PackProgress, PackStage, PackSummary, Package,
    },
    preview::Preview,
    worker::{self, Event, Work},
};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// How long a canceled pack may stay silent before a second cancel force-dismisses it.
const PACK_CANCEL_GRACE: Duration = Duration::from_secs(5);

/// A folder being packed into a `.unitypackage` on the worker thread.
#[derive(Clone, Debug)]
pub struct PackSession {
    /// Tag echoed by the worker; stale events from earlier packs are ignored.
    pub generation: u64,
    pub source: PathBuf,
    pub output: PathBuf,
    pub progress: PackProgress,
    pub cancel: Arc<AtomicBool>,
    pub started: Instant,
    /// When the cancel was requested, used to detect a worker that stopped reporting.
    pub canceled_at: Option<Instant>,
    /// When the last `PackProgress` arrived.
    pub last_progress: Instant,
}

impl PackSession {
    pub fn canceling(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// The scan pass has no total to measure against, so the bar stays indeterminate.
    pub fn indeterminate(&self) -> bool {
        self.progress.stage != PackStage::Packing
    }

    pub fn progress_ratio(&self) -> f32 {
        let p = &self.progress;
        let ratio = if p.bytes_total > 0 {
            p.bytes_done as f64 / p.bytes_total as f64
        } else if p.files_total > 0 {
            p.files_done as f64 / p.files_total as f64
        } else {
            0.0
        };
        (ratio as f32).clamp(0.0, 1.0)
    }

    pub fn percent(&self) -> u8 {
        (self.progress_ratio() * 100.0).round().clamp(0.0, 100.0) as u8
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn stage_label(&self) -> String {
        if self.canceling() {
            "Canceling...".into()
        } else if self.indeterminate() {
            "Scanning folder...".into()
        } else {
            "Packing files...".into()
        }
    }

    pub fn counts_label(&self) -> String {
        let p = &self.progress;
        format!(
            "{} / {} files · {} / {}",
            p.files_done,
            p.files_total,
            format_size(p.bytes_done),
            format_size(p.bytes_total)
        )
    }

    /// One-line label for the status bar.
    pub fn status_label(&self) -> String {
        format!("{} · {}", self.stage_label(), self.counts_label())
    }
}

#[derive(Clone, Debug)]
pub struct ExtractionSession {
    pub archive_name: String,
    pub destination: PathBuf,
    pub include_meta: bool,
    pub conflict: ConflictPolicy,
    pub reveal_when_done: Arc<AtomicBool>,
    pub started_at: Instant,
    pub elapsed: Duration,
    pub stage: String,
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_written: u64,
    pub bytes_total: u64,
    pub skipped: usize,
    pub current_path: Option<String>,
    pub recent: VecDeque<ExtractActivity>,
    pub cancel: Arc<AtomicBool>,
    pub finished: Option<Result<ExtractReport, String>>,
}

impl ExtractionSession {
    pub fn is_running(&self) -> bool {
        self.finished.is_none()
    }

    pub fn progress_ratio(&self) -> f32 {
        if let Some(Ok(report)) = &self.finished
            && !report.canceled
        {
            return 1.0;
        }
        let ratio = if self.bytes_total > 0 {
            self.bytes_written as f64 / self.bytes_total as f64
        } else if self.files_total > 0 {
            self.files_done as f64 / self.files_total as f64
        } else {
            0.0
        };
        (ratio as f32).clamp(0.0, 1.0)
    }

    pub fn percent(&self) -> u8 {
        (self.progress_ratio() * 100.0).round().clamp(0.0, 100.0) as u8
    }

    pub fn elapsed_duration(&self) -> Duration {
        if self.is_running() {
            self.started_at.elapsed()
        } else {
            self.elapsed
        }
    }

    pub fn throughput_bytes_per_sec(&self) -> u64 {
        let elapsed = self.elapsed_duration();
        if elapsed < Duration::from_millis(50) {
            return 0;
        }
        (self.bytes_written as f64 / elapsed.as_secs_f64()) as u64
    }

    pub fn push_activity(&mut self, entry: ExtractActivity) {
        if let Some(front) = self.recent.front_mut()
            && front.path == entry.path
            && front.status == ExtractActivityStatus::Extracting
        {
            *front = entry;
            return;
        }
        self.recent.push_front(entry);
        self.recent.truncate(20);
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    pub path: String,
    pub folder: bool,
    pub size: u64,
    pub extension: String,
}
impl Row {
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}
#[derive(Clone)]
pub struct TreeRow {
    pub path: String,
    pub depth: usize,
    pub children: bool,
}
pub struct Busy {
    pub label: String,
    pub cancel: Arc<AtomicBool>,
}

pub struct Model {
    pub events_tx: mpsc::Sender<Event>,
    pub updates: async_channel::Receiver<()>,
    pub wake: async_channel::Sender<()>,
    pub events: mpsc::Receiver<Event>,
    pub work: mpsc::Sender<Work>,
    pub package: Option<Arc<Package>>,
    pub generation: u64,
    pub request: u64,
    pub busy: Option<Busy>,
    pub preview_cancel: Option<Arc<AtomicBool>>,
    pub open_dialog: bool,
    pub destination: Option<PathBuf>,
    pub destination_dialog: bool,
    pub folder: String,
    pub query: String,
    pub selected: BTreeSet<String>,
    pub anchor: Option<String>,
    pub active: Option<String>,
    pub asset_ids: HashMap<String, usize>,
    pub expanded: BTreeSet<String>,
    pub rows: Vec<Row>,
    pub tree: Vec<TreeRow>,
    pub rows_dirty: bool,
    pub tree_dirty: bool,
    pub sort_column: usize,
    pub descending: bool,
    pub scroll_to: Option<usize>,
    pub preview: Option<Preview>,
    pub zoom: Option<f32>,
    pub metadata_tab: bool,
    pub include_meta: bool,
    pub filter: u8,
    pub archive_open: bool,
    pub settings_open: bool,
    pub status: String,
    pub error: Option<String>,
    pub report: Option<ExtractReport>,
    pub extraction_session: Option<ExtractionSession>,
    pub grid_view: bool,
    pub show_inspector: bool,
    pub extraction: Option<crate::package::ExtractOptions>,
    pub pending_path: Option<PathBuf>,
    pub recent_new: Option<PathBuf>,
    /// The pack currently running, if any.
    pub pack: Option<PackSession>,
    /// The last finished pack, shown as a result dialog.
    pub pack_result: Option<PackSummary>,
    /// A short dismissable message (used when packing is canceled).
    pub notice: Option<String>,
    pack_id: u64,
    /// True while GUID regeneration runs on the worker thread.
    pub regen_busy: bool,
    /// `(done, total, current path)` of the running GUID regeneration.
    pub regen_progress: Option<(usize, usize, String)>,
    /// The last finished GUID regeneration, shown as a result dialog.
    pub regen_report: Option<crate::guid::RegenerateReport>,
    /// Cancel flag of the running GUID regeneration.
    regen_cancel: Option<Arc<AtomicBool>>,
}

impl Model {
    pub fn new(initial: Option<PathBuf>) -> Self {
        let (events_tx, events) = mpsc::channel();
        let (wake, updates) = async_channel::bounded(1);
        let work = worker::start(wake.clone(), events_tx.clone());
        let mut app = Self {
            wake,
            updates,
            events_tx,
            events,
            work,
            package: None,
            generation: 0,
            request: 0,
            busy: None,
            preview_cancel: None,
            open_dialog: false,
            destination: None,
            destination_dialog: false,
            folder: String::new(),
            query: String::new(),
            selected: BTreeSet::new(),
            anchor: None,
            active: None,
            asset_ids: HashMap::new(),
            expanded: BTreeSet::new(),
            rows: Vec::new(),
            tree: Vec::new(),
            rows_dirty: true,
            tree_dirty: true,
            sort_column: 0,
            descending: false,
            scroll_to: None,
            preview: None,
            zoom: None,
            metadata_tab: false,
            include_meta: true,
            filter: 0,
            archive_open: true,
            settings_open: true,
            status: "Open a Unity package to start.".into(),
            error: None,
            report: None,
            extraction_session: None,
            grid_view: false,
            show_inspector: true,
            extraction: None,
            pending_path: None,
            recent_new: None,
            pack: None,
            pack_result: None,
            notice: None,
            pack_id: 0,
            regen_busy: false,
            regen_progress: None,
            regen_report: None,
            regen_cancel: None,
        };
        if let Some(path) = initial {
            app.open(path);
        }
        app
    }

    /// True while a long operation blocks opening, extracting or a second pack.
    pub fn is_busy(&self) -> bool {
        self.busy.is_some() || self.pack.is_some() || self.regen_busy
    }

    pub fn open(&mut self, path: PathBuf) {
        if self.pack.is_some() {
            return;
        }
        self.close();
        self.pending_path = Some(path.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.status = format!("Opening {}", path.display());
        self.busy = Some(Busy {
            label: "Reading package".into(),
            cancel: cancel.clone(),
        });
        let _ = self.work.send(Work::Open {
            generation: self.generation,
            path,
            cancel,
        });
    }

    pub fn close(&mut self) {
        if self.pack.is_some() {
            return;
        }
        if let Some(busy) = self.busy.take() {
            busy.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(session) = self.extraction_session.take() {
            session.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(cancel) = self.regen_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.regen_busy = false;
        self.regen_progress = None;
        self.regen_report = None;
        self.cancel_preview();
        self.generation += 1;
        self.package = None;
        self.asset_ids.clear();
        self.folder.clear();
        self.query.clear();
        self.selected.clear();
        self.active = None;
        self.anchor = None;
        self.preview = None;
        self.error = None;
        self.report = None;
        self.rows.clear();
        self.tree.clear();
        self.rows_dirty = true;
        self.tree_dirty = true;
        self.status = "Open a Unity package to start.".into();
    }

    /// Starts packing `source` into `output` on the worker thread.
    pub fn start_pack(
        &mut self,
        source: PathBuf,
        output: PathBuf,
        include_meta: bool,
        include_tilde_folders: bool,
    ) {
        if self.is_busy() {
            return;
        }
        self.pack_id += 1;
        let generation = self.pack_id;
        let cancel = Arc::new(AtomicBool::new(false));
        let session = PackSession {
            generation,
            source: source.clone(),
            output: output.clone(),
            progress: PackProgress {
                stage: PackStage::Scanning,
                ..Default::default()
            },
            cancel: cancel.clone(),
            started: Instant::now(),
            canceled_at: None,
            last_progress: Instant::now(),
        };
        self.error = None;
        self.notice = None;
        self.pack_result = None;
        self.status = session.status_label();
        self.busy = Some(Busy {
            label: session.status_label(),
            cancel: cancel.clone(),
        });
        self.pack = Some(session);
        if let Err(err) = self.work.send(Work::Pack {
            generation,
            source,
            output,
            include_meta,
            include_tilde_folders,
            cancel,
        }) {
            self.pack = None;
            self.busy = None;
            self.status = "Packing failed.".into();
            self.error = Some(err.to_string());
        }
    }

    pub fn cancel_pack(&mut self) {
        if self.pack_is_unresponsive() {
            self.force_dismiss_pack();
            return;
        }
        if let Some(session) = &mut self.pack {
            session.cancel.store(true, Ordering::Relaxed);
            if session.canceled_at.is_none() {
                session.canceled_at = Some(Instant::now());
            }
            self.status = "Canceling the pack...".into();
            if let Some(busy) = &mut self.busy {
                busy.label = "Canceling the pack...".into();
            }
        }
    }

    /// True when a cancel was requested and the worker has been silent since, long enough
    /// that the `Packed` event is assumed lost.
    pub fn pack_is_unresponsive(&self) -> bool {
        let Some(session) = &self.pack else {
            return false;
        };
        let Some(canceled_at) = session.canceled_at else {
            return false;
        };
        let quiet_since = canceled_at.max(session.last_progress);
        quiet_since.elapsed() >= PACK_CANCEL_GRACE
    }

    /// Drops a pack whose result never arrived, so the UI is not stuck on the dialog.
    pub fn force_dismiss_pack(&mut self) {
        if self.pack.take().is_none() {
            return;
        }
        self.busy = None;
        let message = "Packing stopped responding — no file was written.";
        self.status = message.into();
        self.notice = Some(message.into());
    }

    /// Closes the pack result dialog.
    pub fn dismiss_pack_result(&mut self) {
        self.pack_result = None;
    }

    /// Starts regenerating GUIDs described by `plan` on the worker thread.
    pub fn start_regenerate_guids(
        &mut self,
        plan: crate::guid::GuidPlan,
        options: crate::guid::RegenerateOptions,
    ) {
        if self.package.is_none() || self.regen_busy || self.is_busy() {
            return;
        }
        let Some(package) = self.package.clone() else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.regen_busy = true;
        self.regen_report = None;
        self.regen_progress = Some((0, plan.total_files, String::new()));
        self.regen_cancel = Some(cancel.clone());
        self.error = None;
        self.status = "Regenerating GUIDs...".into();
        if let Err(err) = self.work.send(Work::RegenerateGuids {
            generation: self.generation,
            package,
            plan,
            options,
            cancel,
        }) {
            self.regen_busy = false;
            self.regen_progress = None;
            self.regen_cancel = None;
            self.status = "Regenerating GUIDs failed.".into();
            self.error = Some(err.to_string());
        }
    }

    /// Requests cancellation of the running GUID regeneration.
    pub fn cancel_regenerate_guids(&mut self) {
        if !self.regen_busy {
            return;
        }
        if let Some(cancel) = &self.regen_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        self.status = "Canceling GUID regeneration...".into();
    }

    /// Closes the GUID regeneration result dialog.
    pub fn dismiss_regen_report(&mut self) {
        self.regen_report = None;
    }

    pub fn cancel_preview(&mut self) {
        if let Some(cancel) = self.preview_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.request += 1;
    }

    pub fn cancel_extraction(&mut self) {
        if let Some(session) = &mut self.extraction_session {
            session.cancel.store(true, Ordering::Relaxed);
            if session.is_running() {
                session.stage = "Canceling...".into();
            }
        }
        if let Some(busy) = &self.busy {
            busy.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn dismiss_extraction(&mut self) {
        if self
            .extraction_session
            .as_ref()
            .is_some_and(ExtractionSession::is_running)
        {
            self.cancel_extraction();
        }
        self.extraction_session = None;
        self.report = None;
    }

    pub fn toggle_reveal_when_done(&mut self) -> bool {
        let Some(session) = &self.extraction_session else {
            return false;
        };
        !session.reveal_when_done.fetch_xor(true, Ordering::Relaxed)
    }

    pub fn open_picker(&mut self) {
        if self.open_dialog {
            return;
        }
        self.open_dialog = true;
        let sender = self.events_tx.clone();
        let wake = self.wake.clone();
        thread::spawn(move || {
            let path = rfd::FileDialog::new()
                .set_title("Open a Unity package")
                .add_filter("Unity packages", &["unitypackage"])
                .pick_file();
            let _ = sender.send(Event::OpenDialog(path));
            let _ = wake.try_send(());
        });
    }

    pub fn extract_picker(&mut self) {
        self.extract_paths_picker(self.selected.clone());
    }

    /// Extracts the selection (or whole package) next to the package, no dialog.
    pub fn extract_here(&mut self) {
        if self.busy.is_some() || self.destination_dialog {
            return;
        }
        let Some(package) = &self.package else {
            return;
        };
        let Some(destination) = crate::package::extract_here_destination(&package.source) else {
            return;
        };
        let paths = if self.selected.is_empty() {
            BTreeSet::from([String::new()])
        } else {
            self.selected.clone()
        };
        let assets = self.extraction_assets(&paths);
        if assets.is_empty() {
            return;
        }
        self.destination_dialog = true;
        let _ = self.events_tx.send(Event::Destination {
            generation: self.generation,
            assets,
            path: Some(destination),
        });
        let _ = self.wake.try_send(());
    }

    /// A context click keeps a selected group, or selects only the clicked item.
    pub fn context_select(&mut self, path: &str) {
        if !self.selected.contains(path) {
            self.select_path(path);
        }
    }

    pub fn extraction_assets(&self, paths: &BTreeSet<String>) -> Vec<usize> {
        let Some(package) = &self.package else {
            return Vec::new();
        };
        if paths.contains("") {
            (0..package.assets.len()).collect()
        } else {
            package.selection(paths)
        }
    }

    pub fn extract_paths_picker(&mut self, paths: BTreeSet<String>) {
        if self.busy.is_some() || self.destination_dialog || paths.is_empty() {
            return;
        }
        let assets = self.extraction_assets(&paths);
        if assets.is_empty() {
            return;
        }
        self.destination_dialog = true;
        let sender = self.events_tx.clone();
        let wake = self.wake.clone();
        let generation = self.generation;
        if let Some(path) = self.destination.clone() {
            let _ = sender.send(Event::Destination {
                generation,
                assets,
                path: Some(path),
            });
            let _ = wake.try_send(());
            return;
        }
        thread::spawn(move || {
            let path = rfd::FileDialog::new()
                .set_title("Choose where to extract the selected files and folders")
                .pick_folder();
            let _ = sender.send(Event::Destination {
                generation,
                assets,
                path,
            });
            let _ = wake.try_send(());
        });
    }

    pub fn receive(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::OpenDialog(path) => {
                    self.open_dialog = false;
                    if let Some(path) = path {
                        self.open(path);
                    }
                }
                Event::Destination {
                    generation,
                    assets,
                    path,
                } => {
                    self.destination_dialog = false;
                    if generation != self.generation {
                        continue;
                    }
                    if let (Some(package), Some(destination)) = (&self.package, path) {
                        let cancel = Arc::new(AtomicBool::new(false));
                        let options = self.extraction.clone().unwrap_or_else(|| ExtractOptions {
                            include_meta: self.include_meta,
                            smart_folder: false,
                            ..Default::default()
                        });
                        let reveal_when_done = Arc::new(AtomicBool::new(options.reveal_when_done));
                        let (files_total, bytes_total) = package.planned_totals(&assets, &options);
                        let archive_name = package
                            .source
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| package.source.display().to_string());
                        self.report = None;
                        self.extraction_session = Some(ExtractionSession {
                            archive_name,
                            destination: destination.clone(),
                            include_meta: options.include_meta,
                            conflict: options.conflict,
                            reveal_when_done: reveal_when_done.clone(),
                            started_at: Instant::now(),
                            elapsed: Duration::ZERO,
                            stage: "Preparing extraction".into(),
                            files_done: 0,
                            files_total,
                            bytes_written: 0,
                            bytes_total,
                            skipped: 0,
                            current_path: None,
                            recent: VecDeque::new(),
                            cancel: cancel.clone(),
                            finished: None,
                        });
                        self.busy = Some(Busy {
                            label: "Extracting files".into(),
                            cancel: cancel.clone(),
                        });
                        let _ = match self.extraction.clone() {
                            Some(options) => self.work.send(Work::ExtractWithOptions {
                                generation,
                                package: package.clone(),
                                assets,
                                destination,
                                options,
                                cancel,
                                reveal_when_done,
                            }),
                            None => self.work.send(Work::Extract {
                                generation,
                                package: package.clone(),
                                assets,
                                destination,
                                include_meta: self.include_meta,
                                cancel,
                                reveal_when_done,
                            }),
                        };
                    }
                }
                Event::Progress {
                    generation,
                    progress,
                } if generation == self.generation => {
                    if self.pack.is_none()
                        && let Some(busy) = &mut self.busy
                    {
                        busy.label = format!(
                            "{} · {} · {} items",
                            progress.stage,
                            format_size(progress.bytes),
                            progress.items
                        );
                    }
                }
                Event::ExtractProgress {
                    generation,
                    progress,
                } if generation == self.generation => {
                    if let Some(session) = &mut self.extraction_session
                        && session.is_running()
                    {
                        if !session.cancel.load(Ordering::Relaxed) {
                            session.stage = progress.stage.into();
                        }
                        session.files_done = progress.files_done;
                        session.files_total = progress.files_total;
                        session.bytes_written = progress.bytes_written;
                        session.bytes_total = progress.bytes_total;
                        session.skipped = progress.skipped;
                        session.current_path = progress.current_path;
                        if let Some(destination) = progress.destination {
                            session.destination = destination;
                        }
                        if let Some(activity) = progress.activity {
                            session.push_activity(activity);
                        }
                    }
                    if self.pack.is_none()
                        && let Some(busy) = &mut self.busy
                    {
                        busy.label = format!(
                            "{} · {} · {} items",
                            progress.stage,
                            format_size(progress.bytes_written),
                            progress.files_done
                        );
                    }
                }
                Event::Opened { generation, result } if generation == self.generation => {
                    let canceled = self
                        .busy
                        .as_ref()
                        .is_some_and(|busy| busy.cancel.load(Ordering::Relaxed));
                    self.busy = None;
                    match result {
                        Ok(package) if !canceled => {
                            self.status = format!(
                                "{} assets · {} in temporary storage",
                                package.assets.len(),
                                format_size(package.cache_bytes)
                            );
                            self.asset_ids = package
                                .assets
                                .iter()
                                .enumerate()
                                .map(|(id, asset)| (asset.path.clone(), id))
                                .collect();
                            self.expanded = BTreeSet::from(["Assets".into()]);
                            self.package = Some(package);
                            self.recent_new = self.pending_path.take();
                            self.rows_dirty = true;
                            self.tree_dirty = true;
                        }
                        _ if canceled => self.status = "Opening canceled.".into(),
                        Err(error) => {
                            self.status = "The package did not open.".into();
                            self.error = Some(error);
                        }
                        _ => (),
                    }
                }
                Event::Previewed {
                    generation,
                    request,
                    result,
                } if generation == self.generation && request == self.request => {
                    self.preview_cancel = None;
                    match result {
                        Ok(preview) => {
                            self.preview = Some(preview);
                        }
                        Err(error) => {
                            self.preview = Some(Preview {
                                notes: vec![error],
                                ..Default::default()
                            })
                        }
                    }
                }
                Event::Extracted { generation, result } if generation == self.generation => {
                    self.busy = None;
                    let has_session = self.extraction_session.is_some();
                    if let Some(session) = &mut self.extraction_session {
                        session.elapsed = session.started_at.elapsed();
                        session.current_path = None;
                        while session
                            .recent
                            .front()
                            .is_some_and(|entry| entry.status == ExtractActivityStatus::Extracting)
                        {
                            session.recent.pop_front();
                        }
                        match &result {
                            Ok(report) => {
                                session.bytes_written = report.bytes;
                                session.skipped = report.skipped.len();
                                if report.canceled {
                                    session.stage = "Extraction canceled".into();
                                } else {
                                    session.files_done = session.files_total;
                                    session.stage = "Extraction complete".into();
                                }
                            }
                            Err(_) => {
                                session.stage = "Extraction failed".into();
                            }
                        }
                        session.finished = Some(result.clone());
                    }
                    match result {
                        Ok(report) => {
                            self.status = format!(
                                "{} {} files · {} skipped · {} errors",
                                if report.canceled {
                                    "Canceled after extracting"
                                } else {
                                    "Extracted"
                                },
                                report.files,
                                report.skipped.len(),
                                report.errors.len()
                            );
                            self.report = Some(report);
                        }
                        Err(error) => {
                            self.status = "Extraction failed.".into();
                            if !has_session {
                                self.error = Some(error);
                            }
                        }
                    }
                }
                Event::PackProgress {
                    generation,
                    progress,
                } => {
                    if let Some(session) = &mut self.pack
                        && session.generation == generation
                    {
                        session.progress = progress;
                        session.last_progress = Instant::now();
                        let label = session.status_label();
                        self.status = label.clone();
                        if let Some(busy) = &mut self.busy {
                            busy.label = label;
                        }
                    }
                }
                Event::Packed { generation, result } => {
                    if self
                        .pack
                        .as_ref()
                        .is_none_or(|session| session.generation != generation)
                    {
                        continue;
                    }
                    self.pack = None;
                    self.busy = None;
                    match result {
                        Ok(summary) if summary.canceled => {
                            self.status = "Packing canceled — no file was written.".into();
                            self.notice = Some("Packing canceled — no file was written.".into());
                        }
                        Ok(summary) => {
                            self.status = format!(
                                "Packed {} files · {} folders · {}",
                                summary.files,
                                summary.folders,
                                format_size(summary.bytes)
                            );
                            self.pack_result = Some(summary);
                        }
                        Err(error) => {
                            self.status = "Packing failed.".into();
                            self.error = Some(error);
                        }
                    }
                }
                Event::RegenerateProgress {
                    generation,
                    done,
                    total,
                    current,
                } if generation == self.generation && self.regen_busy => {
                    self.regen_progress = Some((done, total, current));
                }
                Event::Regenerated { generation, result } if generation == self.generation => {
                    let canceled = self
                        .regen_cancel
                        .take()
                        .is_some_and(|cancel| cancel.load(Ordering::Relaxed));
                    self.regen_busy = false;
                    self.regen_progress = None;
                    match result {
                        Ok(report) => {
                            self.status = if canceled {
                                "GUID regeneration canceled.".into()
                            } else {
                                format!(
                                    "Regenerated {} GUIDs · {} references updated",
                                    report.regenerated, report.refs_updated
                                )
                            };
                            self.regen_report = Some(report);
                        }
                        Err(_) if canceled => {
                            self.status = "GUID regeneration canceled.".into();
                        }
                        Err(error) => {
                            self.status = "Regenerating GUIDs failed.".into();
                            self.error = Some(error);
                        }
                    }
                }
                _ => (),
            }
        }
    }

    pub fn rebuild(&mut self) {
        let Some(package) = &self.package else {
            return;
        };
        if self.rows_dirty {
            let query = self.query.to_lowercase();
            let mut rows = package
                .assets
                .iter()
                .map(|asset| Row {
                    path: asset.path.clone(),
                    folder: asset.is_folder(),
                    size: asset.size(),
                    extension: asset.extension(),
                })
                .collect::<Vec<_>>();
            let known: BTreeSet<_> = rows.iter().map(|row| row.path.clone()).collect();
            rows.extend(
                package
                    .folders
                    .iter()
                    .filter(|path| !known.contains(*path))
                    .map(|path| Row {
                        path: path.clone(),
                        folder: true,
                        size: 0,
                        extension: String::new(),
                    }),
            );
            let filter = self.filter;
            let selected = &self.selected;
            rows.retain(|row| {
                if !row.folder
                    && (filter == 1 && !selected.contains(&row.path)
                        || filter == 2 && selected.contains(&row.path))
                {
                    return false;
                }
                if query.is_empty() {
                    parent(&row.path) == self.folder
                } else {
                    row.path.to_lowercase().contains(&query)
                }
            });
            let key = |row: &Row| {
                let value = match self.sort_column {
                    1 => row.extension.clone(),
                    3 => row.path.to_lowercase(),
                    _ => row.name().to_lowercase(),
                };
                (
                    if self.sort_column == 2 { row.size } else { 0 },
                    value,
                    row.path.clone(),
                )
            };
            if self.descending {
                rows.sort_by_cached_key(|row| (!row.folder, std::cmp::Reverse(key(row))));
            } else {
                rows.sort_by_cached_key(|row| (!row.folder, key(row)));
            }
            self.rows = rows;
            self.rows_dirty = false;
        }
        if self.tree_dirty {
            let parents: BTreeSet<_> = package
                .folders
                .iter()
                .map(|path| parent(path).to_owned())
                .collect();
            self.tree = package
                .folders
                .iter()
                .filter(|path| {
                    let mut prefix = parent(path);
                    while !prefix.is_empty() {
                        if !self.expanded.contains(prefix) {
                            return false;
                        }
                        prefix = parent(prefix);
                    }
                    true
                })
                .map(|path| TreeRow {
                    path: path.clone(),
                    depth: path.matches('/').count(),
                    children: parents.contains(path),
                })
                .collect();
            self.tree_dirty = false;
        }
    }

    pub fn select_path(&mut self, path: &str) {
        self.selected = BTreeSet::from([path.to_owned()]);
        self.anchor = Some(path.to_owned());
        self.activate(path);
    }

    pub fn activate(&mut self, path: &str) {
        self.cancel_preview();
        self.active = Some(path.to_owned());
        self.preview = None;
        self.zoom = None;
        self.metadata_tab = false;
        if let (Some(package), Some(&asset)) = (&self.package, self.asset_ids.get(path)) {
            let cancel = Arc::new(AtomicBool::new(false));
            self.preview_cancel = Some(cancel.clone());
            let _ = self.work.send(Work::Preview {
                generation: self.generation,
                request: self.request,
                package: package.clone(),
                asset,
                cancel,
            });
        }
    }

    pub fn click_row(&mut self, index: usize, modifiers: SelectionModifiers) {
        let path = self.rows[index].path.clone();
        if modifiers.shift
            && let Some(anchor) = &self.anchor
            && let Some(start) = self.rows.iter().position(|row| &row.path == anchor)
        {
            if !modifiers.control {
                self.selected.clear();
            }
            self.selected.extend(
                self.rows[start.min(index)..=start.max(index)]
                    .iter()
                    .map(|row| row.path.clone()),
            );
        } else if modifiers.control {
            if !self.selected.remove(&path) {
                self.selected.insert(path.clone());
            }
            self.anchor = Some(path.clone());
        } else {
            self.selected = BTreeSet::from([path.clone()]);
            self.anchor = Some(path.clone());
        }
        self.activate(&path);
    }

    pub fn navigate(&mut self, path: String) {
        self.cancel_preview();
        self.active = None;
        self.preview = None;
        self.zoom = None;
        let mut prefix = path.as_str();
        while !prefix.is_empty() {
            self.expanded.insert(prefix.to_owned());
            prefix = parent(prefix);
        }
        self.tree_dirty = true;
        self.folder = path;
        self.query.clear();
        self.selected.clear();
        self.anchor = None;
        self.rows_dirty = true;
        self.scroll_to = Some(0);
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        if let Some(busy) = &self.busy {
            busy.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(session) = &self.extraction_session {
            session.cancel.store(true, Ordering::Relaxed);
        }
        self.cancel_preview();
    }
}

#[derive(Clone, Copy, Default)]
pub struct SelectionModifiers {
    pub shift: bool,
    pub control: bool,
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}
pub fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GiB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    use flate2::{Compression, write::GzEncoder};

    fn fixture() -> tempfile::NamedTempFile {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut tar =
            tar::Builder::new(GzEncoder::new(file.reopen().unwrap(), Compression::fast()));
        for (name, bytes) in [
            ("a/pathname", &b"Assets/Scripts/A.cs"[..]),
            ("a/asset", b"class A {}"),
            ("b/pathname", b"Assets/Scripts/B.cs"),
            ("b/asset", b"class B {}"),
            ("c/pathname", b"Assets/Scripts/C.cs"),
            ("c/asset", b"class C {}"),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar.append_data(&mut header, name, bytes).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();
        file
    }

    fn loaded() -> (Model, tempfile::NamedTempFile) {
        let file = fixture();
        let mut app = Model::new(None);
        let package =
            Arc::new(Package::open(file.path(), &AtomicBool::new(false), |_| {}).unwrap());
        app.events_tx
            .send(Event::Opened {
                generation: app.generation,
                result: Ok(package),
            })
            .unwrap();
        app.receive();
        app.navigate("Assets/Scripts".into());
        app.rebuild();
        (app, file)
    }

    #[test]
    fn search_and_selection_work_after_sorting() {
        let (mut app, _file) = loaded();
        assert_eq!(app.rows.len(), 3);
        app.click_row(0, SelectionModifiers::default());
        app.click_row(
            2,
            SelectionModifiers {
                shift: true,
                control: false,
            },
        );
        assert_eq!(app.selected.len(), 3);
        app.click_row(
            1,
            SelectionModifiers {
                shift: false,
                control: true,
            },
        );
        assert_eq!(app.selected.len(), 2);
        app.descending = true;
        app.rows_dirty = true;
        app.rebuild();
        assert_eq!(app.rows[0].name(), "C.cs");
        assert!(app.selected.contains("Assets/Scripts/A.cs"));
        app.query = "b.CS".into();
        app.rows_dirty = true;
        app.rebuild();
        assert_eq!(app.rows.len(), 1);
        assert_eq!(app.rows[0].name(), "B.cs");
    }

    #[test]
    fn ignores_results_from_a_closed_package_and_an_old_selection() {
        let (mut app, _file) = loaded();
        let generation = app.generation;
        app.close();
        app.events_tx
            .send(Event::Previewed {
                generation,
                request: app.request,
                result: Ok(Preview {
                    text: Some("old".into()),
                    ..Default::default()
                }),
            })
            .unwrap();
        app.events_tx
            .send(Event::Previewed {
                generation: app.generation,
                request: app.request - 1,
                result: Ok(Preview {
                    text: Some("old".into()),
                    ..Default::default()
                }),
            })
            .unwrap();
        app.receive();
        assert!(app.preview.is_none());
        assert!(app.package.is_none());
    }
    #[test]
    fn a_running_pack_blocks_other_work_and_reports_its_result() {
        let mut app = Model::new(None);
        app.start_pack(
            PathBuf::from("source"),
            PathBuf::from("out.unitypackage"),
            true,
            false,
        );
        let session = app.pack.as_ref().expect("The pack did not start");
        let generation = session.generation;
        assert!(app.is_busy() && app.busy.is_some());
        app.start_pack(PathBuf::from("other"), PathBuf::from("other"), true, false);
        assert_eq!(app.pack.as_ref().unwrap().generation, generation);
        app.events_tx
            .send(Event::PackProgress {
                generation,
                progress: PackProgress {
                    stage: PackStage::Packing,
                    files_done: 2,
                    files_total: 4,
                    bytes_done: 50,
                    bytes_total: 100,
                    current_path: "Assets/A.cs".into(),
                },
            })
            .unwrap();
        app.events_tx
            .send(Event::PackProgress {
                generation: generation + 7,
                progress: PackProgress {
                    stage: PackStage::Packing,
                    files_done: 99,
                    ..Default::default()
                },
            })
            .unwrap();
        app.receive();
        let session = app.pack.as_ref().unwrap();
        assert_eq!(session.progress.files_done, 2);
        assert_eq!(session.percent(), 50);
        app.events_tx
            .send(Event::Packed {
                generation,
                result: Ok(PackSummary {
                    files: 4,
                    folders: 1,
                    bytes: 100,
                    output: PathBuf::from("out.unitypackage"),
                    canceled: false,
                }),
            })
            .unwrap();
        app.receive();
        assert!(app.pack.is_none() && app.busy.is_none());
        assert_eq!(app.pack_result.as_ref().unwrap().files, 4);
        assert!(app.error.is_none() && app.notice.is_none());
    }

    #[test]
    fn a_silent_canceled_pack_is_dismissed_only_after_the_grace_period() {
        let mut app = Model::new(None);
        app.start_pack(
            PathBuf::from("source"),
            PathBuf::from("out.unitypackage"),
            true,
            false,
        );
        app.cancel_pack();
        // A quick second click must not dismiss the dialog.
        app.cancel_pack();
        assert!(app.pack.is_some() && app.notice.is_none());
        let session = app.pack.as_mut().unwrap();
        let long_ago = Instant::now()
            .checked_sub(PACK_CANCEL_GRACE + Duration::from_secs(1))
            .expect("The clock is too young for this test");
        session.canceled_at = Some(long_ago);
        session.last_progress = long_ago;
        // Progress after the cancel restarts the grace period.
        let generation = session.generation;
        app.events_tx
            .send(Event::PackProgress {
                generation,
                progress: PackProgress {
                    stage: PackStage::Packing,
                    ..Default::default()
                },
            })
            .unwrap();
        app.receive();
        app.cancel_pack();
        assert!(app.pack.is_some() && app.notice.is_none());
        app.pack.as_mut().unwrap().last_progress = long_ago;
        app.cancel_pack();
        assert!(app.pack.is_none() && app.busy.is_none() && app.pack_result.is_none());
        assert_eq!(
            app.notice.as_deref(),
            Some("Packing stopped responding — no file was written.")
        );
        assert!(app.error.is_none());
    }

    #[test]
    fn a_canceled_pack_leaves_a_notice_and_no_result() {
        let mut app = Model::new(None);
        app.start_pack(
            PathBuf::from("source"),
            PathBuf::from("out.unitypackage"),
            true,
            false,
        );
        let generation = app.pack.as_ref().unwrap().generation;
        app.cancel_pack();
        assert!(app.pack.as_ref().unwrap().canceling());
        app.events_tx
            .send(Event::Packed {
                generation,
                result: Ok(PackSummary {
                    canceled: true,
                    ..Default::default()
                }),
            })
            .unwrap();
        app.receive();
        assert!(app.pack.is_none() && app.pack_result.is_none());
        assert!(app.notice.is_some() && app.error.is_none());
    }

    #[test]
    fn context_click_preserves_a_group_and_replaces_it_for_another_item() {
        let (mut app, _file) = loaded();
        app.selected = BTreeSet::from(["Assets/Scripts/A.cs".into(), "Assets/Scripts/B.cs".into()]);
        app.context_select("Assets/Scripts/B.cs");
        assert_eq!(app.selected.len(), 2);
        app.context_select("Assets/Scripts/C.cs");
        assert_eq!(app.selected, BTreeSet::from(["Assets/Scripts/C.cs".into()]));
        assert_eq!(app.active.as_deref(), Some("Assets/Scripts/C.cs"));
    }

    #[test]
    fn extraction_scope_is_independent_of_search_and_supports_package_root() {
        let (mut app, _file) = loaded();
        app.query = "A.cs".into();
        app.rows_dirty = true;
        app.rebuild();
        assert_eq!(app.rows.len(), 1);
        assert_eq!(
            app.extraction_assets(&BTreeSet::from(["Assets/Scripts".into()]))
                .len(),
            3
        );
        assert_eq!(
            app.extraction_assets(&BTreeSet::from([String::new()]))
                .len(),
            3
        );
        assert_eq!(
            app.extraction_assets(&BTreeSet::from(["Assets/Scripts/A.cs".into()]))
                .len(),
            1
        );
        assert!(app.extraction_assets(&BTreeSet::new()).is_empty());
    }

    #[test]
    fn extraction_session_tracks_progress_recent_activity_and_completion() {
        let (mut app, _file) = loaded();
        let dest = tempfile::tempdir().unwrap();
        app.extraction = Some(ExtractOptions {
            smart_folder: false,
            include_meta: false,
            reveal_when_done: false,
            ..Default::default()
        });
        let assets = app.extraction_assets(&BTreeSet::from([String::new()]));
        let generation = app.generation;
        app.events_tx
            .send(Event::Destination {
                generation,
                assets,
                path: Some(dest.path().to_path_buf()),
            })
            .unwrap();
        app.receive();

        let session = app.extraction_session.as_ref().expect("session started");
        assert_eq!(session.files_total, 3);
        assert_eq!(session.bytes_total, 30);
        assert!(!session.reveal_when_done.load(Ordering::Relaxed));

        // Wait for worker thread to finish extraction and deliver events.
        let deadline = Instant::now() + Duration::from_secs(5);
        while app
            .extraction_session
            .as_ref()
            .is_some_and(ExtractionSession::is_running)
        {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for extraction"
            );
            app.receive();
            thread::sleep(Duration::from_millis(5));
        }

        let session = app.extraction_session.as_ref().expect("session retained");
        assert!(!session.is_running());
        assert_eq!(session.stage, "Extraction complete");
        assert_eq!(session.files_done, 3);
        assert_eq!(session.files_total, 3);
        assert_eq!(session.bytes_written, 30);
        assert_eq!(session.bytes_total, 30);
        assert_eq!(session.progress_ratio(), 1.0);
        assert_eq!(session.percent(), 100);
        assert!(session.current_path.is_none());
        assert_eq!(session.recent.len(), 3);
        assert!(
            session
                .recent
                .iter()
                .all(|a| a.status == ExtractActivityStatus::Extracted)
        );
        assert!(matches!(session.finished, Some(Ok(ref r)) if r.files == 3 && !r.canceled));
        assert!(app.report.as_ref().is_some_and(|r| r.files == 3));
        assert!(app.busy.is_none());
        assert!(app.error.is_none());
    }

    #[test]
    fn extraction_session_methods_cancel_toggle_dismiss_and_errors() {
        let (mut app, _file) = loaded();
        assert!(!app.toggle_reveal_when_done());

        let cancel = Arc::new(AtomicBool::new(false));
        let reveal = Arc::new(AtomicBool::new(false));
        let mut session = ExtractionSession {
            archive_name: "Test.unitypackage".into(),
            destination: PathBuf::from("/tmp/out"),
            include_meta: true,
            conflict: ConflictPolicy::Skip,
            reveal_when_done: reveal.clone(),
            started_at: Instant::now(),
            elapsed: Duration::ZERO,
            stage: "Extracting files...".into(),
            files_done: 1,
            files_total: 4,
            bytes_written: 2000,
            bytes_total: 4000,
            skipped: 0,
            current_path: Some("Assets/A.cs".into()),
            recent: VecDeque::new(),
            cancel: cancel.clone(),
            finished: None,
        };
        assert!(session.is_running());
        assert_eq!(session.progress_ratio(), 0.5);
        assert_eq!(session.percent(), 50);

        let completed_speed = ExtractionSession {
            elapsed: Duration::from_secs(2),
            finished: Some(Ok(ExtractReport {
                canceled: true,
                ..Default::default()
            })),
            ..session.clone()
        };
        assert_eq!(completed_speed.throughput_bytes_per_sec(), 1000);

        let by_files = ExtractionSession {
            bytes_written: 0,
            bytes_total: 0,
            ..session.clone()
        };
        assert_eq!(by_files.progress_ratio(), 0.25);
        assert_eq!(by_files.percent(), 25);

        // Replacing leading Extracting entry in place and capping at 20 entries.
        session.push_activity(ExtractActivity {
            path: "Assets/A.cs".into(),
            size: 10,
            status: ExtractActivityStatus::Extracting,
        });
        session.push_activity(ExtractActivity {
            path: "Assets/A.cs".into(),
            size: 10,
            status: ExtractActivityStatus::Extracted,
        });
        assert_eq!(session.recent.len(), 1);
        assert_eq!(session.recent[0].status, ExtractActivityStatus::Extracted);
        for i in 0..25 {
            session.push_activity(ExtractActivity {
                path: format!("Assets/File{i}.cs"),
                size: 1,
                status: ExtractActivityStatus::Extracted,
            });
        }
        assert_eq!(session.recent.len(), 20);
        session.push_activity(ExtractActivity {
            path: "Assets/InFlight.cs".into(),
            size: 5,
            status: ExtractActivityStatus::Extracting,
        });
        assert_eq!(session.recent.len(), 20);

        // Throughput is 0 for very short durations (< 50ms).
        let short = ExtractionSession {
            started_at: Instant::now(),
            elapsed: Duration::from_millis(10),
            finished: Some(Err("boom".into())),
            ..session.clone()
        };
        assert_eq!(short.throughput_bytes_per_sec(), 0);

        app.extraction_session = Some(session);
        app.busy = Some(Busy {
            label: "Extracting".into(),
            cancel: cancel.clone(),
        });

        assert!(app.toggle_reveal_when_done());
        assert!(reveal.load(Ordering::Relaxed));
        assert!(!app.toggle_reveal_when_done());
        assert!(!reveal.load(Ordering::Relaxed));

        app.cancel_extraction();
        assert!(cancel.load(Ordering::Relaxed));
        assert_eq!(
            app.extraction_session.as_ref().unwrap().stage,
            "Canceling..."
        );

        // Error event updates session directly without setting model.error.
        app.events_tx
            .send(Event::Extracted {
                generation: app.generation,
                result: Err("disk full".into()),
            })
            .unwrap();
        app.receive();
        let failed = app.extraction_session.as_ref().unwrap();
        assert!(!failed.is_running());
        assert_eq!(failed.stage, "Extraction failed");
        assert!(failed.current_path.is_none());
        assert_ne!(failed.recent[0].status, ExtractActivityStatus::Extracting);
        assert_eq!(
            failed.finished.as_ref().unwrap().as_ref().unwrap_err(),
            "disk full"
        );
        assert!(app.error.is_none());

        // Dismiss clears session and report; dismissing while running also cancels.
        app.report = Some(ExtractReport::default());
        app.dismiss_extraction();
        assert!(app.extraction_session.is_none());
        assert!(app.report.is_none());

        let running_cancel = Arc::new(AtomicBool::new(false));
        app.extraction_session = Some(ExtractionSession {
            archive_name: "Running.unitypackage".into(),
            destination: PathBuf::from("/tmp/out"),
            include_meta: false,
            conflict: ConflictPolicy::Overwrite,
            reveal_when_done: Arc::new(AtomicBool::new(false)),
            started_at: Instant::now(),
            elapsed: Duration::ZERO,
            stage: "Extracting files...".into(),
            files_done: 0,
            files_total: 1,
            bytes_written: 0,
            bytes_total: 10,
            skipped: 0,
            current_path: None,
            recent: VecDeque::new(),
            cancel: running_cancel.clone(),
            finished: None,
        });
        app.dismiss_extraction();
        assert!(running_cancel.load(Ordering::Relaxed));
        assert!(app.extraction_session.is_none());
    }
}
