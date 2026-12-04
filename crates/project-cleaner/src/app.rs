//! The Project Cleaner GPUI view.

use crate::{
    cleaner::{CleanOptions, CleanReport, RemovalMethod, display_path},
    design::{self, Palette, Safety, Variant},
    modals::{CleanerModal, CleanerPreferencesTab},
    preferences::{CleanerPreferences, ThemeMode},
    rules::{CleanupTarget, SafetyTier, TargetKind},
    scanner::{self, ProjectScan},
    worker::{Event, Work, Worker},
};
use gpui::{prelude::*, *};
use gpui_component::{
    ActiveTheme, Icon, IconName, Root, Sizable,
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

mod modal_views;

pub fn run() {
    launch(false, String::new(), 1400.0, 860.0, None);
}

/// Opens the 1440x900 window filled with demo projects for screenshots.
#[cfg(feature = "qa")]
pub fn run_qa(mode: String, output: std::path::PathBuf) {
    let demo = !matches!(mode.as_str(), "" | "folder")
        && (mode == "--demo" || mode == "-" || qa_modal(&mode).is_some() || mode == "demo");
    launch(demo, mode, 1440.0, 900.0, Some(output));
}

fn qa_modal(mode: &str) -> Option<CleanerModal> {
    use CleanerPreferencesTab::*;
    Some(match mode {
        "prefs-general" => CleanerModal::Preferences(General),
        "prefs-scanning" => CleanerModal::Preferences(Scanning),
        "prefs-safety" => CleanerModal::Preferences(Safety),
        "prefs-shortcuts" => CleanerModal::Preferences(Shortcuts),
        "prefs-about" => CleanerModal::Preferences(About),
        "review-clean" => CleanerModal::ReviewClean,
        "clean-result" | "clean-cancelled" => CleanerModal::CleanResult,
        "first-run" => CleanerModal::FirstRunSetup,
        _ => return None,
    })
}

fn demo_projects() -> Vec<ProjectScan> {
    const GB: u64 = 1 << 30;
    const MB: u64 = 1 << 20;
    let mk = |root: &str,
              name: &str,
              open: bool,
              stale: bool,
              items: &[(&str, TargetKind, SafetyTier, u64)]| {
        let project = PathBuf::from(root).join(name);
        ProjectScan {
            path: project.clone(),
            open,
            stale,
            targets: items
                .iter()
                .map(|(rel, kind, tier, bytes)| CleanupTarget {
                    project: project.clone(),
                    path: project.join(rel),
                    kind: *kind,
                    tier: *tier,
                    bytes: *bytes,
                })
                .collect(),
        }
    };
    use SafetyTier::*;
    use TargetKind::*;
    vec![
        mk(
            "A:/Unity/World",
            "vrc-furality-9a",
            true,
            false,
            &[
                ("Library", Cache, Safe, 14 * GB + 300 * MB),
                ("Temp", Cache, Safe, 220 * MB),
                ("Logs", Cache, Safe, 18 * MB),
                ("Builds", BuildOutput, Review, 3 * GB),
                (
                    "Packages/com.unity.timeline",
                    UnusedPackage,
                    Review,
                    42 * MB,
                ),
            ],
        ),
        mk(
            "A:/Unity/Avatar",
            "furality-avatar-base",
            false,
            false,
            &[
                ("Library", Cache, Safe, 6 * GB + 100 * MB),
                ("obj", Cache, Safe, 90 * MB),
                (".vs", IdeFiles, Safe, 120 * MB),
                ("Packages/com.vrchat.base", UnusedPackage, Review, 310 * MB),
            ],
        ),
        mk(
            "A:/Unity/Sandbox",
            "udon-sandbox",
            false,
            true,
            &[
                ("Library", Cache, Safe, 2 * GB + 800 * MB),
                ("Temp", Cache, Safe, 40 * MB),
            ],
        ),
        mk(
            "A:/Unity/Archive",
            "old-shader-tests",
            false,
            true,
            &[
                ("Library", Cache, Safe, GB + 200 * MB),
                ("Build", BuildOutput, Review, 600 * MB),
            ],
        ),
    ]
}

fn launch(demo: bool, mode: String, w: f32, h: f32, output: Option<PathBuf>) {
    Application::new()
        .with_assets(gpui_component_assets::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(1000.0), px(600.0))),
                    ..unity_ui::chrome::window_options()
                },
                |window, cx| {
                    window.set_window_title("Project Cleaner");
                    let view = cx.new(|cx| ProjectCleaner::new(demo, window, cx));
                    if demo {
                        view.update(cx, |v, cx| {
                            v.load_demo(cx);
                            match qa_modal(&mode) {
                                Some(CleanerModal::CleanResult) if mode == "clean-cancelled" => {
                                    let targets = v.selected_targets();
                                    let first = targets.first().cloned();
                                    v.clean_report = Some(CleanReport {
                                        bytes: first.as_ref().map(|t| t.bytes).unwrap_or(0),
                                        removed: first.map(|t| vec![t.path]).unwrap_or_default(),
                                        errors: vec![
                                            "A:/Unity/Sandbox/udon-sandbox/Library: cancelled, partially deleted".into(),
                                        ],
                                        cancelled: true,
                                    });
                                    v.modal = Some(CleanerModal::CleanResult);
                                }
                                Some(CleanerModal::CleanResult) => {
                                    let targets = v.selected_targets();
                                    v.clean_report = Some(CleanReport {
                                        bytes: targets.iter().map(|t| t.bytes).sum(),
                                        removed: targets.iter().map(|t| t.path.clone()).collect(),
                                        errors: vec!["A:/Unity/Avatar/fox-avatar/Library: permission denied".into()],
                                        cancelled: false,
                                    });
                                    v.modal = Some(CleanerModal::CleanResult);
                                }
                                Some(CleanerModal::Preferences(tab)) => v.open_prefs(tab),
                                Some(m) => v.modal = Some(m),
                                None => {}
                            }
                            cx.notify();
                        });
                    }
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .expect("Cannot open the application window.");
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
            #[cfg(feature = "qa")]
            if let Some(output) = output.clone() {
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                    show_window();
                    cx.background_executor().timer(std::time::Duration::from_millis(600)).await;
                    capture(&output);
                    cx.update(|cx| cx.quit()).unwrap();
                }).detach();
            }
            #[cfg(not(feature = "qa"))]
            let _ = &output;
        });
}

#[cfg(all(feature = "qa", windows))]
fn capture(output: &std::path::Path) {
    use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    unsafe {
        let title: Vec<u16> = "Project Cleaner\0".encode_utf16().collect();
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        assert!(!hwnd.is_null(), "Cannot find GPUI window");
        let mut rect = RECT::default();
        assert_ne!(GetClientRect(hwnd, &mut rect), 0);
        let mut point = POINT::default();
        ClientToScreen(hwnd, &mut point);
        let width = rect.right;
        let height = rect.bottom;
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            screen,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        assert!(!bitmap.is_null());
        let previous = SelectObject(memory, bitmap);
        assert_ne!(
            BitBlt(
                memory, 0, 0, width, height, screen, point.x, point.y, SRCCOPY
            ),
            0
        );
        let mut bytes =
            std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize).to_vec();
        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        for pixel in bytes.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        image::save_buffer(
            output,
            &bytes,
            width as u32,
            height as u32,
            image::ColorType::Rgba8,
        )
        .unwrap();
        println!("Saved {}", output.display());
    }
}
#[cfg(all(feature = "qa", not(windows)))]
fn capture(_: &std::path::Path) {
    panic!("Native capture requires Windows");
}

#[cfg(all(feature = "qa", windows))]
fn show_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let title: Vec<u16> = "Project Cleaner\0".encode_utf16().collect();
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        SetForegroundWindow(hwnd);
    }
}
#[cfg(all(feature = "qa", not(windows)))]
fn show_window() {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Safe,
    Review,
    Packages,
}

impl Filter {
    fn accepts(self, t: &CleanupTarget) -> bool {
        match self {
            Filter::All => true,
            Filter::Safe => t.tier == SafetyTier::Safe,
            Filter::Review => t.tier != SafetyTier::Safe,
            Filter::Packages => t.kind == TargetKind::UnusedPackage,
        }
    }
}

type QuickFn = fn(&[ProjectScan]) -> Vec<CleanupTarget>;

pub struct ProjectCleaner {
    prefs: CleanerPreferences,
    projects: Vec<ProjectScan>,
    selected: HashSet<PathBuf>,
    expanded: HashSet<PathBuf>,
    inspected: Option<PathBuf>,
    filter: Filter,
    modal: Option<CleanerModal>,
    clean_report: Option<CleanReport>,
    status: String,
    scanning: bool,
    /// Progress label of the running clean; `None` when idle.
    busy: Option<String>,
    /// Cancellation flag of the running clean; `None` when idle.
    clean_cancel: Option<Arc<AtomicBool>>,
    /// When the running clean started; used to ignore accidental double clicks.
    clean_started: Option<std::time::Instant>,
    scan_generation: u64,
    action_generation: u64,
    cancel: Arc<AtomicBool>,
    worker: Worker,
    focus: FocusHandle,
    demo: bool,
    sort_desc: bool,
    meta_open: bool,
    opts_open: bool,
    scanned: usize,
    scan_start: Option<std::time::Instant>,
    last_scan: Option<String>,
    search: Entity<InputState>,
    query: String,
    exclude_input: Entity<InputState>,
    menu: Option<usize>,
    inspector_open: bool,
    prefs_snapshot: Option<CleanerPreferences>,
    flat: Vec<FlatRow>,
    _subscriptions: Vec<Subscription>,
}

/// One visible row of the virtualized results tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlatRow {
    Project(usize),
    Target(usize, usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    AddFolder,
    Rescan,
    Preferences,
    Quit,
    SelectSafe,
    SelectPackages,
    ClearSelection,
    ToggleInspector,
    ToggleTheme,
    FirstRun,
    Shortcuts,
    About,
}

const MENUS: [(&str, &[(&str, MenuAction)]); 4] = [
    (
        "File",
        &[
            ("Add Scan Folder…", MenuAction::AddFolder),
            ("Rescan", MenuAction::Rescan),
            ("Preferences…", MenuAction::Preferences),
            ("Quit", MenuAction::Quit),
        ],
    ),
    (
        "Edit",
        &[
            ("Select Safe Caches", MenuAction::SelectSafe),
            ("Select Unused Packages", MenuAction::SelectPackages),
            ("Clear Selection", MenuAction::ClearSelection),
        ],
    ),
    (
        "View",
        &[
            ("Toggle Inspector", MenuAction::ToggleInspector),
            ("Toggle Theme", MenuAction::ToggleTheme),
        ],
    ),
    (
        "Help",
        &[
            ("First Run Setup…", MenuAction::FirstRun),
            ("Shortcuts", MenuAction::Shortcuts),
            ("About", MenuAction::About),
        ],
    ),
];

fn variant_of(mode: ThemeMode) -> Variant {
    match mode {
        ThemeMode::UnityDarkClassic => Variant::UnityDarkClassic,
        ThemeMode::AppUiDark => Variant::AppUiDark,
    }
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

fn safety_of(t: &CleanupTarget) -> Safety {
    match t.tier {
        SafetyTier::Safe => Safety::Safe,
        SafetyTier::Review => Safety::Review,
        SafetyTier::Destructive => Safety::Destructive,
    }
}

fn clock_hhmm() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        % 86_400;
    format!("{:02}:{:02}", secs / 3600, (secs % 3600) / 60)
}

fn kind_label(k: TargetKind) -> &'static str {
    match k {
        TargetKind::Cache => "Cache",
        TargetKind::BuildOutput => "Build output",
        TargetKind::IdeFiles => "IDE files",
        TargetKind::UnusedPackage => "Unused package",
    }
}

fn target_name(t: &CleanupTarget) -> String {
    file_name(&t.path)
}

fn badge_label(s: Safety) -> &'static str {
    match s {
        Safety::Safe => "SAFE",
        Safety::Review | Safety::Mixed => "REVIEW",
        Safety::Destructive => "DESTRUCTIVE",
    }
}

fn footer_kv(k: &'static str, v: String, pal: &Palette) -> Div {
    div()
        .flex()
        .gap_3()
        .text_size(px(12.0))
        .child(
            div()
                .w(px(110.0))
                .flex_shrink_0()
                .text_color(pal.ink_muted)
                .child(k),
        )
        .child(div().flex_1().min_w_0().text_color(pal.ink).child(v))
}

fn badge(s: Safety, pal: &Palette) -> Div {
    let tone = design::safety_tone(s);
    div()
        .px(px(6.0))
        .h(px(16.0))
        .flex()
        .items_center()
        .flex_shrink_0()
        .rounded(px(2.0))
        .border_1()
        .border_color(pal.tone_border(tone))
        .bg(pal.tone_bg(tone))
        .text_color(pal.tone(tone))
        .text_size(px(10.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(badge_label(s))
}

impl ProjectCleaner {
    fn new(demo: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = CleanerPreferences::load().unwrap_or_default();
        design::theme(variant_of(prefs.general.theme), Some(window), cx);
        let (worker, events) = Worker::spawn();
        cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update(cx, |this, cx| this.on_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Filter projects and packages")
                .clean_on_escape()
        });
        let exclude_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Pattern, e.g. node_modules or */Archive/*")
        });
        let sub = cx.subscribe_in(&search, window, |this, state, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.query = state.read(cx).value().to_string();
                cx.notify();
            }
        });
        let first_run = prefs.general.roots.is_empty();
        let focus = cx.focus_handle();
        focus.focus(window);
        let mut this = Self {
            prefs,
            projects: Vec::new(),
            selected: HashSet::new(),
            expanded: HashSet::new(),
            inspected: None,
            filter: Filter::All,
            modal: first_run.then_some(CleanerModal::FirstRunSetup),
            clean_report: None,
            status: "No scan yet".into(),
            scanning: false,
            busy: None,
            clean_cancel: None,
            clean_started: None,
            scan_generation: 0,
            action_generation: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            worker,
            focus,
            demo: false,
            sort_desc: true,
            meta_open: true,
            opts_open: true,
            scanned: 0,
            scan_start: None,
            last_scan: None,
            search,
            query: String::new(),
            exclude_input,
            menu: None,
            inspector_open: true,
            prefs_snapshot: None,
            flat: Vec::new(),
            _subscriptions: vec![sub],
        };
        if !demo && !first_run {
            this.rescan(cx);
        }
        this
    }

    fn load_demo(&mut self, cx: &mut Context<Self>) {
        self.demo = true;
        self.modal = None;
        self.cancel.store(true, Ordering::Relaxed);
        self.scan_generation += 1;
        self.action_generation += 1;
        self.busy = None;
        self.clean_cancel = None;
        self.clean_started = None;
        self.prefs.general.roots = vec![
            PathBuf::from("A:/Unity/World"),
            PathBuf::from("A:/Unity/Avatar"),
            PathBuf::from("A:/Unity/Sandbox"),
            PathBuf::from("A:/Unity/Archive"),
        ];
        self.prefs.scanning.max_depth = 32;
        self.projects = demo_projects();
        self.scanning = false;
        self.scanned = 1284;
        self.last_scan = Some("14:32 · 4.2s".into());
        self.expanded = self
            .projects
            .iter()
            .take(2)
            .map(|p| p.path.clone())
            .collect();
        let first = &self.projects[0].targets;
        self.inspected = Some(first[0].path.clone());
        self.selected = self
            .projects
            .iter()
            .flat_map(|p| p.targets.iter())
            .filter(|t| t.tier == SafetyTier::Safe)
            .map(|t| t.path.clone())
            .collect();
        if let Some(w) = self.projects[2].targets.last() {
            self.selected.insert(w.path.clone());
        }
        cx.notify();
    }

    fn pal(&self) -> Palette {
        design::palette_for(variant_of(self.prefs.general.theme))
    }

    fn save(&self) {
        if !self.demo {
            let _ = self.prefs.save();
        }
    }

    fn on_event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::ScanProgress {
                generation,
                current_path,
            } => {
                if generation == self.scan_generation {
                    self.scanned += 1;
                    if self.busy.is_none() {
                        self.status = format!("Scanning {}", display_path(&current_path));
                    }
                }
            }
            Event::Scanned { generation, result } => {
                if generation != self.scan_generation {
                    return;
                }
                self.scanning = false;
                let secs = self
                    .scan_start
                    .map(|t| t.elapsed().as_secs_f32())
                    .unwrap_or(0.0);
                self.last_scan = Some(format!("{} · {secs:.1}s", clock_hhmm()));
                match result {
                    Ok(projects) => {
                        let bytes: u64 = projects
                            .iter()
                            .flat_map(|p| &p.targets)
                            .map(|t| t.bytes)
                            .sum();
                        if self.busy.is_none() {
                            self.status = format!(
                                "{} projects · {} reclaimable",
                                projects.len(),
                                format_size(bytes)
                            );
                        }
                        self.projects = projects;
                        let all: HashSet<&PathBuf> = self
                            .projects
                            .iter()
                            .flat_map(|p| &p.targets)
                            .map(|t| &t.path)
                            .collect();
                        self.selected.retain(|p| all.contains(p));
                    }
                    Err(e) => self.status = format!("Scan failed: {e}"),
                }
            }
            Event::CleanProgress {
                generation,
                done,
                total,
                current_path,
            } => {
                if generation == self.action_generation && self.busy.is_some() {
                    let label = format!("Cleaning {done}/{total}");
                    if !self.cancelling() {
                        self.status = format!("{label} · {}", display_path(&current_path));
                    }
                    self.busy = Some(label);
                }
            }
            Event::Cleaned { generation, report } => {
                if generation == self.action_generation {
                    self.busy = None;
                    self.clean_cancel = None;
                    self.clean_started = None;
                    self.status = if report.cancelled {
                        format!(
                            "Clean cancelled · removed {} · freed {}",
                            report.removed.len(),
                            format_size(report.bytes)
                        )
                    } else {
                        format!(
                            "Removed {} items · freed {} · {} errors",
                            report.removed.len(),
                            format_size(report.bytes),
                            report.errors.len()
                        )
                    };
                    let removed: HashSet<&PathBuf> = report.removed.iter().collect();
                    self.selected.retain(|p| !removed.contains(p));
                    self.clean_report = Some(report);
                    self.modal = Some(CleanerModal::CleanResult);
                    self.rescan(cx);
                }
            }
        }
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if key == "escape" {
            if self.menu.take().is_some() || self.modal.take().is_some() {
                cx.notify();
            } else if self.busy.is_some() {
                self.cancel_clean(cx);
            }
            return;
        }
        if key == "enter" && self.modal == Some(CleanerModal::ReviewClean) {
            self.start_clean(cx);
            return;
        }
        if self.modal.is_some() || !ev.keystroke.modifiers.secondary() {
            return;
        }
        match key {
            "r" => self.rescan(cx),
            "," => self.open_prefs(CleanerPreferencesTab::General),
            "f" => self.search.update(cx, |s, cx| s.focus(window, cx)),
            _ => return,
        }
        cx.notify();
    }

    fn rescan(&mut self, cx: &mut Context<Self>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.scan_generation += 1;
        if self.prefs.general.roots.is_empty() {
            self.scanning = false;
            self.projects.clear();
            self.status = "No scan roots".into();
        } else {
            self.scanning = true;
            self.status = "Scanning…".into();
            self.scanned = 0;
            self.scan_start = Some(std::time::Instant::now());
            self.worker.send(Work::Scan {
                generation: self.scan_generation,
                roots: self.prefs.general.roots.clone(),
                options: self.prefs.scanning.clone(),
                cancel: self.cancel.clone(),
            });
        }
        cx.notify();
    }

    fn add_folder(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            if let Some(handle) = rfd::AsyncFileDialog::new().pick_folder().await {
                let path = handle.path().to_path_buf();
                let _ = this.update(cx, |this, cx| {
                    if !this.prefs.general.roots.contains(&path) {
                        this.prefs.general.roots.push(path);
                        this.save();
                    }
                    if this.modal == Some(CleanerModal::FirstRunSetup) {
                        cx.notify();
                    } else {
                        this.rescan(cx);
                    }
                });
            }
        })
        .detach();
    }

    fn all_targets(&self) -> impl Iterator<Item = &CleanupTarget> {
        self.projects.iter().flat_map(|p| p.targets.iter())
    }

    fn selected_targets(&self) -> Vec<CleanupTarget> {
        self.all_targets()
            .filter(|t| self.selected.contains(&t.path))
            .cloned()
            .collect()
    }

    fn toggle_target(&mut self, t: &CleanupTarget, on: bool) {
        if on {
            self.selected.insert(t.path.clone());
        } else {
            self.selected.remove(&t.path);
        }
    }

    fn quick_select(&mut self, targets: Vec<CleanupTarget>) {
        self.selected = targets.into_iter().map(|t| t.path).collect();
    }

    fn clean_options(&self) -> CleanOptions {
        self.prefs.safety.clone()
    }

    fn start_clean(&mut self, cx: &mut Context<Self>) {
        self.modal = None;
        if self.selected.is_empty() || self.busy.is_some() {
            cx.notify();
            return;
        }
        let targets = self.selected_targets();
        self.action_generation += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        self.clean_cancel = Some(cancel.clone());
        self.clean_started = Some(std::time::Instant::now());
        self.busy = Some("Cleaning…".into());
        self.status = format!("Cleaning {} targets…", targets.len());
        self.worker.send(Work::Clean {
            generation: self.action_generation,
            targets,
            options: self.clean_options(),
            cancel,
        });
        cx.notify();
    }

    /// Asks the running clean to stop after the target it is working on.
    fn cancel_clean(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = &self.clean_cancel {
            cancel.store(true, Ordering::Relaxed);
            self.status = "Cancelling clean…".into();
            cx.notify();
        }
    }

    /// True once cancellation was requested and the worker has not reported back.
    fn cancelling(&self) -> bool {
        self.clean_cancel
            .as_ref()
            .is_some_and(|c| c.load(Ordering::Relaxed))
    }

    fn request_clean(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_empty() || self.busy.is_some() {
            return;
        }
        self.modal = Some(CleanerModal::ReviewClean);
        cx.notify();
    }

    // ---- rendering ----

    fn btn(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        pal: &Palette,
    ) -> Stateful<Div> {
        let hv = pal.button_hover;
        div()
            .id(id)
            .h(px(22.0))
            .px_3()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.0))
            .bg(pal.button)
            .border_1()
            .border_color(pal.field)
            .text_size(px(12.0))
            .text_color(pal.ink)
            .cursor_pointer()
            .hover(move |s| s.bg(hv))
            .child(label.into())
    }

    fn band(text: &'static str, h: f32, pal: &Palette) -> Div {
        div()
            .h(px(h))
            .flex_shrink_0()
            .flex()
            .items_center()
            .px_3()
            .bg(pal.pane_header)
            .border_b_1()
            .border_color(pal.divider)
            .text_size(px(11.0))
            .text_color(pal.ink_muted)
            .child(text)
    }

    fn title_bar(&self, pal: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut bar = div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                gpui_component::Icon::new(gpui_component::IconName::Inbox)
                    .size(px(16.0))
                    .text_color(pal.accent),
            )
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Project Cleaner"),
            );
        let hv = pal.hover;
        for (mi, (title, items)) in MENUS.iter().enumerate() {
            let open = self.menu == Some(mi);
            let mut item = div()
                .id(SharedString::from(format!("menu-{mi}")))
                .relative()
                .occlude()
                .px_2()
                .h(px(22.0))
                .flex()
                .items_center()
                .rounded(px(3.0))
                .cursor_pointer()
                .text_color(pal.muted)
                .when(open, |d| d.bg(hv))
                .hover(move |s| s.bg(hv))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.menu = if this.menu == Some(mi) {
                        None
                    } else {
                        Some(mi)
                    };
                    cx.notify();
                }))
                .child(*title);
            if open {
                let mut drop = div()
                    .absolute()
                    .top(px(24.0))
                    .left_0()
                    .w(px(220.0))
                    .py_1()
                    .flex()
                    .flex_col()
                    .occlude()
                    .bg(pal.panel)
                    .border_1()
                    .border_color(pal.divider)
                    .rounded(px(3.0))
                    .shadow_md()
                    .text_size(px(12.0))
                    .text_color(pal.ink);
                for (ii, (label, action)) in items.iter().enumerate() {
                    let action = *action;
                    drop = drop.child(
                        div()
                            .id(SharedString::from(format!("menu-{mi}-{ii}")))
                            .h(px(24.0))
                            .px_3()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(hv))
                            .child(*label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.menu = None;
                                this.run_menu(action, window, cx);
                            })),
                    );
                }
                item = item.child(deferred(drop).with_priority(10));
            }
            bar = bar.child(item);
        }
        unity_ui::chrome::TitleBar::new(*pal)
            .child(bar)
            .into_any_element()
    }

    fn run_menu(&mut self, action: MenuAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            MenuAction::AddFolder => self.add_folder(cx),
            MenuAction::Rescan => self.rescan(cx),
            MenuAction::Preferences => self.open_prefs(CleanerPreferencesTab::General),
            MenuAction::Quit => cx.quit(),
            MenuAction::SelectSafe => self.quick_select(scanner::caches_only(&self.projects)),
            MenuAction::SelectPackages => {
                self.quick_select(scanner::unused_packages(&self.projects))
            }
            MenuAction::ClearSelection => self.selected.clear(),
            MenuAction::ToggleInspector => self.inspector_open = !self.inspector_open,
            MenuAction::ToggleTheme => {
                let mode = match self.prefs.general.theme {
                    ThemeMode::UnityDarkClassic => ThemeMode::AppUiDark,
                    ThemeMode::AppUiDark => ThemeMode::UnityDarkClassic,
                };
                self.set_theme(mode, window, cx);
            }
            MenuAction::FirstRun => self.modal = Some(CleanerModal::FirstRunSetup),
            MenuAction::Shortcuts => self.open_prefs(CleanerPreferencesTab::Shortcuts),
            MenuAction::About => self.open_prefs(CleanerPreferencesTab::About),
        }
        cx.notify();
    }

    fn set_theme(&mut self, mode: ThemeMode, window: &mut Window, cx: &mut Context<Self>) {
        self.prefs.general.theme = mode;
        design::theme(variant_of(mode), Some(window), cx);
        self.save();
    }

    fn open_prefs(&mut self, tab: CleanerPreferencesTab) {
        if !matches!(self.modal, Some(CleanerModal::Preferences(_))) {
            self.prefs_snapshot = Some(self.prefs.clone());
        }
        self.modal = Some(CleanerModal::Preferences(tab));
    }

    fn toolbar(&self, pal: &Palette, cx: &mut Context<Self>) -> Div {
        let depth = self.prefs.scanning.max_depth;
        let depth_label = if depth >= 32 {
            "Unlimited".to_string()
        } else {
            depth.to_string()
        };
        let folders = self.scanned.max(self.prefs.general.roots.len());
        let right = if self.scanning {
            self.status.clone()
        } else {
            format!(
                "Scanned {} folders · {} projects found",
                folders,
                self.projects.len()
            )
        };
        div()
            .h(px(32.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .bg(pal.toolbar)
            .border_b_1()
            .border_color(pal.divider)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(12.0))
                    .child(div().text_color(pal.ink_muted).child("Depth"))
                    .child(
                        div()
                            .id("depth")
                            .h(px(22.0))
                            .w(px(92.0))
                            .px_2()
                            .flex()
                            .items_center()
                            .justify_between()
                            .rounded(px(3.0))
                            .bg(pal.field)
                            .border_1()
                            .border_color(pal.field_border)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let d = &mut this.prefs.scanning.max_depth;
                                *d = match *d {
                                    1..=1 => 2,
                                    2..=3 => 4,
                                    4..=7 => 8,
                                    8..=31 => 32,
                                    _ => 1,
                                };
                                this.save();
                                cx.notify();
                            }))
                            .child(depth_label)
                            .child(div().text_color(pal.ink_muted).child("▾")),
                    ),
            )
            .child(
                Checkbox::new("hidden")
                    .label("Include hidden")
                    .checked(self.prefs.scanning.include_hidden)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.prefs.scanning.include_hidden = *checked;
                        this.save();
                        cx.notify();
                    })),
            )
            .child(
                Self::btn("rescan", "Rescan", pal)
                    .on_click(cx.listener(|this, _, _, cx| this.rescan(cx))),
            )
            .child(div().flex_1())
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(px(12.0))
                    .text_color(pal.ink_muted)
                    .child(right),
            )
            .child(
                Self::btn("settings", "⚙", pal)
                    .w(px(24.0))
                    .px_0()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_prefs(CleanerPreferencesTab::General);
                        cx.notify();
                    })),
            )
    }

    fn sidebar(&self, pal: &Palette, cx: &mut Context<Self>) -> Div {
        let hv = pal.hover;
        let mut roots = div()
            .id("roots")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .overflow_y_scroll()
            .max_h(px(220.0));
        for (i, root) in self.prefs.general.roots.iter().enumerate() {
            let count = self
                .projects
                .iter()
                .filter(|p| p.path.starts_with(root))
                .count();
            roots = roots.child(
                div()
                    .id(SharedString::from(format!("root-{i}")))
                    .h(px(26.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .text_size(px(12.0))
                    .hover(move |s| s.bg(hv))
                    .child(div().text_color(pal.ink_muted).child("▾"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_color(pal.ink)
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::new(IconName::Folder).size(px(14.)))
                            .child(root.display().to_string()),
                    )
                    .child(div().text_color(pal.ink_muted).child(count.to_string()))
                    .child(
                        div()
                            .id(SharedString::from(format!("root-rm-{i}")))
                            .w(px(14.0))
                            .text_color(pal.ink_dim)
                            .cursor_pointer()
                            .child("×")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if i < this.prefs.general.roots.len() {
                                    this.prefs.general.roots.remove(i);
                                    this.save();
                                    this.rescan(cx);
                                }
                            })),
                    ),
            );
        }
        roots = roots.child(
            div()
                .id("add-folder")
                .h(px(26.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .px_3()
                .text_size(px(12.0))
                .text_color(pal.accent)
                .cursor_pointer()
                .hover(move |s| s.bg(hv))
                .child("+ Add Folder…")
                .on_click(cx.listener(|this, _, _, cx| this.add_folder(cx))),
        );
        let presets: [(&'static str, QuickFn); 3] = [
            ("Caches only (safe)", scanner::caches_only),
            ("Unused packages", scanner::unused_packages),
            ("Build outputs", scanner::build_outputs),
        ];
        let mut quick = div().flex().flex_col();
        for (i, (label, f)) in presets.into_iter().enumerate() {
            let t = f(&self.projects);
            let bytes: u64 = t.iter().map(|t| t.bytes).sum();
            quick = quick.child(
                div()
                    .id(SharedString::from(format!("quick-{i}")))
                    .h(px(26.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .text_size(px(12.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hv))
                    .child(div().text_color(pal.ink).child(label))
                    .child(div().text_color(pal.ink_muted).child(format_size(bytes)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let targets = f(&this.projects);
                        this.quick_select(targets);
                        cx.notify();
                    })),
            );
        }
        div()
            .w(px(280.0))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(pal.pane_nav)
            .border_r_1()
            .border_color(pal.divider)
            .child(Self::band("SCAN ROOTS", 28.0, pal))
            .child(roots)
            .child(Self::band("QUICK SELECT", 28.0, pal))
            .child(quick)
            .child(div().flex_1().min_h_0())
            .child(
                div()
                    .m_3()
                    .flex_shrink_0()
                    .p_3()
                    .rounded(px(3.0))
                    .bg(pal.field)
                    .border_1()
                    .border_color(pal.divider)
                    .text_size(px(11.0))
                    .text_color(pal.ink_muted)
                    .flex().items_start().gap_2().child(Icon::new(IconName::Info).size(px(14.)).flex_shrink_0())
                    .child(div().flex_1().min_w_0().child("Safe items are rebuilt by Unity on next open. Project source files (Assets/ and ProjectSettings/) are never deleted.")),
            )
    }

    fn visible_count(&self) -> usize {
        (0..self.projects.len())
            .filter(|&pi| !self.visible_targets(pi).is_empty())
            .count()
    }

    fn filter_tabs(&self, pal: &Palette, cx: &mut Context<Self>) -> Div {
        let mut seg = div()
            .flex()
            .rounded(px(3.0))
            .border_1()
            .border_color(pal.field_border)
            .overflow_hidden();
        let n_all = self.all_targets().count();
        for (i, (f, label)) in [
            (Filter::All, format!("All ({n_all})")),
            (Filter::Safe, "Safe".to_string()),
            (Filter::Review, "Review".to_string()),
            (Filter::Packages, "Packages".to_string()),
        ]
        .into_iter()
        .enumerate()
        {
            let on = self.filter == f;
            seg = seg.child(
                div()
                    .id(SharedString::from(format!("filter-{i}")))
                    .h(px(20.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .text_size(px(12.0))
                    .bg(if on { pal.selection } else { pal.button })
                    .text_color(if on { pal.ink_strong } else { pal.ink })
                    .cursor_pointer()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filter = f;
                        cx.notify();
                    })),
            );
        }
        div()
            .h(px(30.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .bg(pal.pane_header)
            .border_b_1()
            .border_color(pal.divider)
            .child(seg)
            .child(div().flex_1())
            .child(
                div()
                    .id("sort")
                    .text_size(px(12.0))
                    .text_color(pal.ink_muted)
                    .cursor_pointer()
                    .child(if self.sort_desc {
                        "Sort Size ↓ ▾"
                    } else {
                        "Sort Size ↑ ▾"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sort_desc = !this.sort_desc;
                        cx.notify();
                    })),
            )
            .child(
                div().w(px(220.0)).child(
                    Input::new(&self.search)
                        .small()
                        .prefix(gpui_component::Icon::new(gpui_component::IconName::Search))
                        .cleanable(true),
                ),
            )
    }

    fn col_header(pal: &Palette) -> Div {
        let h = |t: &'static str| div().text_size(px(10.0)).text_color(pal.ink_muted).child(t);
        div()
            .h(px(22.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .bg(pal.toolbar)
            .border_b_1()
            .border_color(pal.divider)
            .child(div().flex_1().min_w_0().pl(px(36.0)).child(h("NAME")))
            .child(div().w(px(170.0)).child(h("DETAILS")))
            .child(div().w(px(92.0)).child(h("SAFETY")))
            .child(div().w(px(70.0)).flex().justify_end().child(h("SIZE")))
    }

    /// Indices of the targets of project `pi` that pass the tab filter and the live search.
    fn visible_targets(&self, pi: usize) -> Vec<usize> {
        let project = &self.projects[pi];
        let q = self.query.trim().to_lowercase();
        let project_hit =
            q.is_empty() || project.path.to_string_lossy().to_lowercase().contains(&q);
        project
            .targets
            .iter()
            .enumerate()
            .filter(|(_, t)| self.filter.accepts(t))
            .filter(|(_, t)| {
                project_hit
                    || target_name(t).to_lowercase().contains(&q)
                    || t.path.to_string_lossy().to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Flattens the visible, expanded projects and targets for `uniform_list`.
    fn build_flat(&self) -> Vec<FlatRow> {
        let mut keyed: Vec<(usize, Vec<usize>, u64)> = (0..self.projects.len())
            .filter_map(|pi| {
                let vis = self.visible_targets(pi);
                if vis.is_empty() {
                    return None;
                }
                let total = vis
                    .iter()
                    .map(|&ti| self.projects[pi].targets[ti].bytes)
                    .sum();
                Some((pi, vis, total))
            })
            .collect();
        keyed.sort_by_key(|(_, _, total)| *total);
        if self.sort_desc {
            keyed.reverse();
        }
        let mut flat = Vec::new();
        for (pi, vis, _) in keyed {
            flat.push(FlatRow::Project(pi));
            if self.expanded.contains(&self.projects[pi].path) {
                flat.extend(vis.into_iter().map(|ti| FlatRow::Target(pi, ti)));
            }
        }
        flat
    }

    fn render_flat_row(&self, row: FlatRow, cx: &mut Context<Self>) -> AnyElement {
        let pal = self.pal();
        let pal = &pal;
        let hv = pal.hover;
        match row {
            FlatRow::Project(pi) => {
                let project = &self.projects[pi];
                let visible = self.visible_targets(pi);
                let expanded = self.expanded.contains(&project.path);
                let ids: Vec<CleanupTarget> = visible
                    .iter()
                    .map(|&ti| project.targets[ti].clone())
                    .collect();
                let sel_count = ids
                    .iter()
                    .filter(|t| self.selected.contains(&t.path))
                    .count();
                let all_sel = !ids.is_empty() && sel_count == ids.len();
                let partial = sel_count > 0 && !all_sel;
                let total: u64 = ids.iter().map(|t| t.bytes).sum();
                let mixed = if ids.iter().all(|t| t.tier == SafetyTier::Safe) {
                    Safety::Safe
                } else {
                    Safety::Mixed
                };
                let ppath = project.path.clone();
                let mut details = format!("{} items", visible.len());
                if project.open {
                    details = "Open in Unity".into();
                } else if project.stale {
                    details.push_str(" · stale");
                }
                div()
                    .id(SharedString::from(format!("proj-{pi}")))
                    .h(px(26.0))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .border_b_1()
                    .border_color(pal.divider)
                    .text_size(px(12.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hv))
                    .on_click(cx.listener({
                        let ppath = ppath.clone();
                        move |this, _, _, cx| {
                            if !this.expanded.remove(&ppath) {
                                this.expanded.insert(ppath.clone());
                            }
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(12.0))
                                    .text_color(pal.ink_muted)
                                    .child(if expanded { "▾" } else { "▸" }),
                            )
                            .child(if partial {
                                // Indeterminate state: gpui-component's Checkbox has none, so
                                // draw a matching box with a dash. Clicking selects every target.
                                let theme = cx.theme();
                                let (fill, mark) = (theme.primary, theme.primary_foreground);
                                let radius = theme.radius.min(px(4.));
                                div()
                                    .id(SharedString::from(format!("proj-cb-{pi}")))
                                    .size_4()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .border_1()
                                    .border_color(fill)
                                    .rounded(radius)
                                    .bg(fill)
                                    .child(div().w(px(8.0)).h(px(2.0)).rounded(px(1.0)).bg(mark))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        for t in &ids {
                                            this.toggle_target(t, true);
                                        }
                                        cx.notify();
                                    }))
                                    .into_any_element()
                            } else {
                                Checkbox::new(SharedString::from(format!("proj-cb-{pi}")))
                                    .checked(all_sel)
                                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                        for t in &ids {
                                            this.toggle_target(t, *checked);
                                        }
                                        cx.notify();
                                    }))
                                    .into_any_element()
                            })
                            .child(
                                Icon::new(if expanded {
                                    IconName::FolderOpen
                                } else {
                                    IconName::Folder
                                })
                                .size(px(14.)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_color(pal.ink_strong)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(file_name(&ppath)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(170.0))
                            .overflow_hidden()
                            .text_color(pal.ink_muted)
                            .child(details),
                    )
                    .child(
                        div()
                            .w(px(88.))
                            .flex()
                            .items_center()
                            .child(badge(mixed, pal)),
                    )
                    .child(
                        div()
                            .w(px(70.0))
                            .text_right()
                            .text_color(pal.ink_muted)
                            .child(format_size(total)),
                    )
                    .into_any_element()
            }
            FlatRow::Target(pi, ti) => {
                let t = &self.projects[pi].targets[ti];
                let safety = safety_of(t);
                let checked = self.selected.contains(&t.path);
                let target = t.clone();
                let inspect = t.path.clone();
                let bg = if self.inspected.as_ref() == Some(&t.path) {
                    pal.selection
                } else {
                    pal.pane_content
                };
                div()
                    .id(SharedString::from(format!("t-{pi}-{ti}")))
                    .h(px(26.0))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .bg(bg)
                    .border_b_1()
                    .border_color(pal.divider)
                    .text_size(px(12.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hv))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.inspected = Some(inspect.clone());
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .pl(px(22.0))
                            .child(
                                Checkbox::new(SharedString::from(format!("t-cb-{pi}-{ti}")))
                                    .checked(checked)
                                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                        this.toggle_target(&target, *on);
                                        cx.notify();
                                    })),
                            )
                            .child(Icon::new(IconName::Inbox).size(px(14.)))
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_color(pal.ink)
                                    .child(target_name(t)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(170.0))
                            .overflow_hidden()
                            .text_color(pal.ink_muted)
                            .child(kind_label(t.kind)),
                    )
                    .child(
                        div()
                            .w(px(88.))
                            .flex()
                            .items_center()
                            .child(badge(safety, pal)),
                    )
                    .child(
                        div()
                            .w(px(70.0))
                            .text_right()
                            .text_color(pal.ink_muted)
                            .child(format_size(t.bytes)),
                    )
                    .into_any_element()
            }
        }
    }

    fn results(&mut self, pal: &Palette, cx: &mut Context<Self>) -> Div {
        self.flat = self.build_flat();
        let body: AnyElement = if self.flat.is_empty() {
            div()
                .p_6()
                .text_color(pal.ink_muted)
                .child(if self.scanning {
                    "Scanning…"
                } else if self.projects.is_empty() {
                    "No Unity projects found. Add a folder to scan."
                } else {
                    "No projects or packages match the current filter."
                })
                .into_any_element()
        } else {
            uniform_list(
                "results",
                self.flat.len(),
                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                    range
                        .filter_map(|i| this.flat.get(i).copied())
                        .map(|row| this.render_flat_row(row, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .h_full()
            .into_any_element()
        };
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(pal.pane_content)
            .child(self.filter_tabs(pal, cx))
            .child(Self::col_header(pal))
            .child(div().flex_1().min_h_0().child(body))
    }

    fn foldout(id: &'static str, title: &'static str, open: bool, pal: &Palette) -> Stateful<Div> {
        div()
            .id(id)
            .h(px(24.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .bg(pal.hover)
            .border_b_1()
            .border_color(pal.divider)
            .text_size(px(12.0))
            .text_color(pal.ink_strong)
            .cursor_pointer()
            .child(div().w(px(10.0)).text_color(pal.ink_muted).child(if open {
                "▾"
            } else {
                "▸"
            }))
            .child(title)
    }

    fn inspector(&self, pal: &Palette, cx: &mut Context<Self>) -> Div {
        let selected = self.selected_targets();
        let idle = self.busy.is_none() && !selected.is_empty();
        let cleaning = self.busy.is_some();
        let cancelling = self.cancelling();
        let total: u64 = selected.iter().map(|t| t.bytes).sum();
        let sum = |f: &dyn Fn(&CleanupTarget) -> bool| -> u64 {
            selected.iter().filter(|t| f(t)).map(|t| t.bytes).sum()
        };
        let safe = sum(&|t| t.kind != TargetKind::UnusedPackage && t.tier == SafetyTier::Safe);
        let pkgs = sum(&|t| t.kind == TargetKind::UnusedPackage);
        let kv = |k: &'static str, v: String, c: Hsla| {
            div()
                .flex()
                .gap_3()
                .text_size(px(12.0))
                .child(
                    div()
                        .w(px(130.0))
                        .flex_shrink_0()
                        .text_color(pal.ink_muted)
                        .child(k),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_color(c)
                        .child(v),
                )
        };
        let found = self
            .inspected
            .as_ref()
            .and_then(|p| self.all_targets().find(|t| &t.path == p))
            .cloned();
        let mut header = div()
            .h(px(30.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .bg(pal.pane_header)
            .border_b_1()
            .border_color(pal.divider)
            .text_size(px(12.0));
        let mut meta = div().flex().flex_col().gap_1().p_3();
        match &found {
            Some(t) => {
                header = header
                    .child(div().text_color(pal.ink_strong).child(target_name(t)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_color(pal.ink_muted)
                            .child(file_name(&t.project)),
                    )
                    .child(badge(safety_of(t), pal).rounded_full());
                let reveal = t.project.clone();
                meta = meta
                    .child(kv("Path", display_path(&t.path), pal.ink))
                    .child(kv("Type", kind_label(t.kind).to_string(), pal.ink))
                    .child(kv("Safety", badge_label(safety_of(t)).to_string(), pal.ink))
                    .child(kv("Size on disk", format_size(t.bytes), pal.ink))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(pal.ink_muted)
                                    .child("Open in Unity"),
                            )
                            .child(Self::btn("open-unity", "Open", pal).on_click(cx.listener(
                                move |_, _, _, cx| {
                                    cx.reveal_path(&reveal);
                                },
                            ))),
                    );
            }
            None => {
                header = header.child(div().text_color(pal.ink_muted).child("Inspector"));
                meta = meta.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.ink_muted)
                        .child("Select an item to inspect it."),
                );
            }
        }
        let opts = &self.prefs.safety;
        let perm = opts.removal_method == RemovalMethod::PermanentDelete;
        let remove_to = div()
            .id("remove-to")
            .h(px(22.0))
            .w(px(150.0))
            .px_2()
            .flex()
            .items_center()
            .justify_between()
            .rounded(px(3.0))
            .bg(pal.field)
            .border_1()
            .border_color(pal.field_border)
            .text_size(px(12.0))
            .cursor_pointer()
            .child(if perm {
                "Permanent Delete"
            } else {
                "Recycle Bin"
            })
            .child(div().text_color(pal.ink_muted).child("▾"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.prefs.safety.removal_method = if perm {
                    RemovalMethod::RecycleBin
                } else {
                    RemovalMethod::PermanentDelete
                };
                this.save();
                cx.notify();
            }));
        let options = div().flex().flex_col().gap_2().p_3().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(12.0))
                .child(div().text_color(pal.ink_muted).child("Remove To"))
                .child(remove_to),
        );
        let footer = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(pal.panel)
            .border_t_1()
            .border_color(pal.divider)
            .child(footer_kv("Safe caches", format_size(safe), pal))
            .child(footer_kv("Packages", format_size(pkgs), pal))
            .child(
                div().flex().items_center().gap_2().child(
                    div()
                        .id("clean")
                        .flex_1()
                        .h(px(30.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(3.0))
                        .bg(if cleaning { pal.button } else { pal.danger })
                        .when(cleaning, |d| d.border_1().border_color(pal.field_border))
                        .text_size(px(13.0))
                        .text_color(if cleaning {
                            pal.ink
                        } else {
                            rgb(0xffffff).into()
                        })
                        .cursor_pointer()
                        .opacity(if idle || (cleaning && !cancelling) {
                            1.0
                        } else {
                            0.5
                        })
                        .child(match (&self.busy, cancelling) {
                            (Some(_), true) => "Cancelling…".to_string(),
                            (Some(label), false) => format!("Cancel · {label}"),
                            (None, _) => format!("Clean Selected · {}", format_size(total)),
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.busy.is_some() {
                                // Guard against a double click on "Clean" immediately
                                // cancelling the clean it just started.
                                let fresh = this.clean_started.is_some_and(|t| {
                                    t.elapsed() < std::time::Duration::from_millis(600)
                                });
                                if !fresh {
                                    this.cancel_clean(cx);
                                }
                            } else {
                                this.request_clean(cx);
                            }
                        })),
                ),
            );
        div()
            .w(px(400.0))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(pal.panel)
            .border_l_1()
            .border_color(pal.divider)
            .child(header)
            .child(
                div()
                    .id("inspector-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .child(
                        Self::foldout("fo-meta", "Details", self.meta_open, pal).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.meta_open = !this.meta_open;
                                cx.notify();
                            }),
                        ),
                    )
                    .children(self.meta_open.then_some(meta))
                    .child(
                        Self::foldout("fo-opts", "Remove Options", self.opts_open, pal).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.opts_open = !this.opts_open;
                                cx.notify();
                            }),
                        ),
                    )
                    .children(self.opts_open.then_some(options)),
            )
            .child(footer)
    }

    fn status_bar(&self, pal: &Palette) -> Div {
        let shown_bytes: u64 = self
            .all_targets()
            .filter(|t| self.filter.accepts(t))
            .map(|t| t.bytes)
            .sum();
        let sel: u64 = self.selected_targets().iter().map(|t| t.bytes).sum();
        let last = self.last_scan.clone().unwrap_or_else(|| "—".into());
        div()
            .h(px(22.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_4()
            .px_3()
            .bg(pal.tabbar)
            .border_t_1()
            .border_color(pal.divider)
            .text_size(px(11.0))
            .text_color(pal.ink_muted)
            .child(format!(
                "{} of {} projects shown · {}",
                self.visible_count(),
                self.projects.len(),
                format_size(shown_bytes)
            ))
            .child(format!("{} selected to free", format_size(sel)))
            .child(div().flex_1())
            .child(format!("Last scan {last}"))
    }
}

impl Render for ProjectCleaner {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = self.pal();
        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(pal.window)
            .text_color(pal.ink)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.on_key(ev, window, cx);
            }))
            .child(self.title_bar(&pal, cx))
            .child(self.toolbar(&pal, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(&pal, cx))
                    .child(self.results(&pal, cx))
                    .children(self.inspector_open.then(|| self.inspector(&pal, cx))),
            )
            .child(self.status_bar(&pal));
        if self.menu.is_some() {
            root = root.child(div().absolute().inset_0().occlude().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.menu = None;
                    cx.notify();
                }),
            ));
        }
        if let Some(modal) = self.modal.clone() {
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hsla(0.0, 0.0, 0.0, 0.55))
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.modal = None;
                            cx.notify();
                        }),
                    )
                    .child(self.modal_view(&modal, &pal, cx)),
            );
        }
        root
    }
}
