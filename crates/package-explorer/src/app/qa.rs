//! Native GPUI smoke and screenshot harness. Excluded from normal builds.
use super::*;
use std::time::{Duration, Instant};

pub fn start(
    view: &Entity<Explorer>,
    state: String,
    output: PathBuf,
    window: &mut Window,
    cx: &mut App,
) {
    view.update(cx, |_, cx| {
        cx.spawn_in(window, async move |view, cx| {
            let started = Instant::now();
            let context_state = state.strip_prefix("small-").unwrap_or(&state).to_owned();
            let mut configured = false;
            let mut destination = None;
            let mut settled = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let finished = cx
                    .update(|window, cx| {
                        view.update(cx, |app, cx| {
                            assert!(
                                started.elapsed() < Duration::from_secs(60),
                                "Native UI check timed out"
                            );
                            app.model.receive();
                            if !configured
                                && (app.model.package.is_some()
                                    || app.model.error.is_some()
                                    || state == "empty"
                                    || state == "packing"
                                    || state == "pack-done"
                                    || (state == "extracting" && app.model.busy.is_none()))
                            {
                                configured = true;
                                show_window();
                                settled = Instant::now();
                                if state == "light" || state == "dark" {
                                    app.dark = state == "dark";
                                    design::theme(app.variant(), Some(window), cx);
                                }
                                if state == "error" {
                                    assert!(app.model.error.is_some());
                                }
                                if let Some(package) = app.model.package.clone() {
                                    let image = state.contains("image");
                                    let grid_target = (state == "grid")
                                        .then(|| {
                                            package.assets.iter().find(|a| {
                                                a.path == "Assets/DoopToolkit/Art/T_Gradient.png"
                                            })
                                        })
                                        .flatten();
                                    let path = package
                                        .assets
                                        .iter()
                                        .find(|a| {
                                            if grid_target.is_some() {
                                                a.path == "Assets/DoopToolkit/Art/T_Gradient.png"
                                            } else if image {
                                                a.path.ends_with(".png")
                                            } else {
                                                a.path.ends_with(".cs")
                                            }
                                        })
                                        .or_else(|| package.assets.last())
                                        .expect("Package is empty")
                                        .path
                                        .clone();
                                    app.model.navigate(parent(&path).to_owned());
                                    app.model.select_path(&path);
                                    app.model.show_inspector = !matches!(
                                        state.as_str(),
                                        "overview"
                                            | "list"
                                            | "context"
                                            | "context-folder"
                                            | "context-multi"
                                    );
                                    if context_state.starts_with("context") || state == "selection"
                                    {
                                        app.model.show_inspector = false;
                                    }
                                    app.model.grid_view = state == "grid";
                                    app.model.metadata_tab = state == "metadata";
                                    if state == "extract" {
                                        let folder = tempfile::tempdir().unwrap();
                                        let assets = app
                                            .model
                                            .package
                                            .as_ref()
                                            .unwrap()
                                            .selection(&app.model.selected);
                                        app.model
                                            .events_tx
                                            .send(crate::worker::Event::Destination {
                                                generation: app.model.generation,
                                                assets,
                                                path: Some(folder.path().to_owned()),
                                            })
                                            .unwrap();
                                        destination = Some(folder);
                                        app.model.receive();
                                    }
                                    if state == "search" {
                                        app.model.query = ".cs".into();
                                        app.model.rows_dirty = true;
                                    }
                                    if state == "regen-guids" {
                                        let folder = parent(&path).to_owned();
                                        app.model.selected = package
                                            .assets
                                            .iter()
                                            .filter(|a| parent(&a.path) == folder)
                                            .take(3)
                                            .map(|a| a.path.clone())
                                            .collect();
                                        app.open_regenerate_guids(cx);
                                    }
                                }
                                app.active_modal = match state.as_str() {
                                    "prefs-general" => Some(modals::ActiveModal::Preferences(
                                        modals::PreferencesTab::General,
                                    )),
                                    "prefs-extraction" => Some(modals::ActiveModal::Preferences(
                                        modals::PreferencesTab::Extraction,
                                    )),
                                    "prefs-shortcuts" => Some(modals::ActiveModal::Preferences(
                                        modals::PreferencesTab::Shortcuts,
                                    )),
                                    "prefs-about" => Some(modals::ActiveModal::Preferences(
                                        modals::PreferencesTab::About,
                                    )),
                                    "pack-folder" => Some(modals::ActiveModal::PackFolder),
                                    "recent" => Some(modals::ActiveModal::RecentPackages),
                                    "first-run" => Some(modals::ActiveModal::FirstRunSetup),
                                    _ => app.active_modal.clone(),
                                };
                                if state == "extracting" {
                                    app.model.extraction_session =
                                        Some(crate::model::ExtractionSession {
                                            archive_name: "DoopToolkit-2.4.0.unitypackage".into(),
                                            destination: PathBuf::from("D:/Unpacked/DoopToolkit"),
                                            include_meta: true,
                                            conflict: crate::package::ConflictPolicy::Skip,
                                            reveal_when_done: Arc::new(
                                                std::sync::atomic::AtomicBool::new(true),
                                            ),
                                            started_at: Instant::now()
                                                .checked_sub(Duration::from_millis(1400))
                                                .unwrap_or_else(Instant::now),
                                            elapsed: Duration::from_millis(1400),
                                            stage: "Extracting files...".into(),
                                            files_done: 202,
                                            files_total: 316,
                                            bytes_written: 27_682_406,
                                            bytes_total: 43_201_331,
                                            skipped: 2,
                                            current_path: Some(
                                                "Assets/DoopToolkit/Art/T_Crate_Albedo.png".into(),
                                            ),
                                            recent: std::collections::VecDeque::from([
                                                crate::package::ExtractActivity {
                                                    path: "Assets/DoopToolkit/Art/T_Crate_Albedo.png"
                                                        .into(),
                                                    size: 1_468_006,
                                                    status: crate::package::ExtractActivityStatus::Extracting,
                                                },
                                                crate::package::ExtractActivity {
                                                    path: "Assets/DoopToolkit/Art/SM_Barrel.fbx"
                                                        .into(),
                                                    size: 2_726_298,
                                                    status: crate::package::ExtractActivityStatus::Extracted,
                                                },
                                                crate::package::ExtractActivity {
                                                    path: "Assets/DoopToolkit/Art/P_Crate.prefab"
                                                        .into(),
                                                    size: 18_432,
                                                    status: crate::package::ExtractActivityStatus::Extracted,
                                                },
                                                crate::package::ExtractActivity {
                                                    path: "Assets/DoopToolkit/Art/T_Noise.png"
                                                        .into(),
                                                    size: 1_048_576,
                                                    status: crate::package::ExtractActivityStatus::Skipped,
                                                },
                                            ]),
                                            cancel: Arc::new(
                                                std::sync::atomic::AtomicBool::new(false),
                                            ),
                                            finished: None,
                                        });
                                }
                                if state == "packing" {
                                    let cancel =
                                        Arc::new(std::sync::atomic::AtomicBool::new(false));
                                    let session = crate::model::PackSession {
                                        generation: 1,
                                        source: PathBuf::from("D:/Unity/DoopToolkit/Assets"),
                                        output: PathBuf::from(
                                            "D:/Packages/DoopToolkit-2.4.0.unitypackage",
                                        ),
                                        progress: crate::package::PackProgress {
                                            stage: crate::package::PackStage::Packing,
                                            files_done: 120,
                                            files_total: 450,
                                            bytes_done: 36_909_875,
                                            bytes_total: 125_829_120,
                                            current_path:
                                                "Assets/DoopToolkit/Art/T_Crate_Albedo.png".into(),
                                        },
                                        cancel: cancel.clone(),
                                        started: Instant::now()
                                            .checked_sub(Duration::from_millis(4200))
                                            .unwrap_or_else(Instant::now),
                                        canceled_at: None,
                                        last_progress: Instant::now(),
                                    };
                                    app.model.busy = Some(crate::model::Busy {
                                        label: session.status_label(),
                                        cancel,
                                    });
                                    app.model.pack = Some(session);
                                }
                                if state == "pack-done" {
                                    app.model.pack_result =
                                        Some(crate::package::PackSummary {
                                            files: 450,
                                            folders: 38,
                                            bytes: 125_829_120,
                                            output: PathBuf::from(
                                                "D:/Packages/DoopToolkit-2.4.0.unitypackage",
                                            ),
                                            canceled: false,
                                        });
                                }
                                app.refresh(window, cx);
                            }
                            configured
                                && (app.model.busy.is_none() || state == "packing")
                                && app.model.preview_cancel.is_none()
                                && settled.elapsed() > Duration::from_millis(1400)
                        })
                    })
                    .expect("Window closed")
                    .expect("View released");
                if finished {
                    if state == "selection" {
                        post_left_click(256, 325);
                        cx.background_executor()
                            .timer(Duration::from_millis(200))
                            .await;
                        cx.update(|_, cx| {
                            view.update(cx, |app, _| {
                                assert!(
                                    app.model.selected.is_empty(),
                                    "Checkbox did not clear selection"
                                )
                            })
                        })
                        .unwrap()
                        .unwrap();
                        post_left_click(256, 373);
                        cx.background_executor()
                            .timer(Duration::from_millis(200))
                            .await;
                        cx.update(|_, cx| {
                            view.update(cx, |app, _| {
                                assert_eq!(app.model.selected.len(), 1);
                                assert!(app.model.selected.contains(&app.model.rows[1].path));
                                println!("Native checkbox selection passed");
                            })
                        })
                        .unwrap()
                        .unwrap();
                    }
                    if context_state.starts_with("context") {
                        cx.update(|_window, cx| {
                            let position = if context_state == "context-folder" {
                                point(px(125.0), px(265.0))
                            } else {
                                point(px(400.0), px(325.0))
                            };
                            if context_state == "context-multi" {
                                view.update(cx, |app, cx| {
                                    app.model.selected = app
                                        .model
                                        .rows
                                        .iter()
                                        .take(2)
                                        .map(|row| row.path.clone())
                                        .collect();
                                    cx.notify();
                                })
                                .unwrap();
                            }
                            post_right_click(
                                f32::from(position.x) as i32,
                                f32::from(position.y) as i32,
                            );
                        })
                        .unwrap();
                        cx.background_executor()
                            .timer(Duration::from_millis(600))
                            .await;
                    }
                    if state == "keyboard" {
                        cx.update(|window, cx| {
                            let view = view.upgrade().unwrap();
                            let old = view.read(cx).model.active.clone();
                            window.dispatch_keystroke(Keystroke::parse("right").unwrap(), cx);
                            assert_ne!(view.read(cx).model.active, old);
                            window.dispatch_keystroke(Keystroke::parse("ctrl-a").unwrap(), cx);
                            assert_eq!(
                                view.read(cx).model.selected.len(),
                                view.read(cx).model.rows.len()
                            );
                            let old = view.read(cx).model.show_inspector;
                            window.dispatch_keystroke(Keystroke::parse("alt-p").unwrap(), cx);
                            assert_ne!(view.read(cx).model.show_inspector, old);
                            println!("GPUI keyboard routing passed");
                        })
                        .unwrap();
                    }
                    cx.update(|_, cx| {
                        view.update(cx, |app, _| {
                            if state != "error" {
                                assert!(app.model.error.is_none(), "{:?}", app.model.error);
                            }
                            if state.contains("image") {
                                assert!(app.image.is_some(), "Image preview is missing");
                            }
                            if state == "extract" {
                                let report = app
                                    .model
                                    .report
                                    .as_ref()
                                    .expect("Extraction report is missing");
                                assert!(
                                    report.files > 0
                                        && report.errors.is_empty()
                                        && !report.canceled
                                );
                                assert!(destination.as_ref().unwrap().path().exists());
                                println!("Extracted {} files", report.files);
                            }
                        })
                    })
                    .unwrap()
                    .unwrap();
                    capture(&output);
                    if context_state.starts_with("context") {
                        cx.update(|window, cx| {
                            if context_state == "context-multi" {
                                window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                            } else {
                                window.dispatch_keystroke(Keystroke::parse("down").unwrap(), cx);
                                window.dispatch_keystroke(Keystroke::parse("down").unwrap(), cx);
                                window.dispatch_keystroke(Keystroke::parse("enter").unwrap(), cx);
                            }
                        })
                        .unwrap();
                        cx.background_executor()
                            .timer(Duration::from_millis(300))
                            .await;
                        cx.update(|_, cx| {
                            view.update(cx, |app, _| {
                                if context_state == "context-folder" {
                                    assert_eq!(app.model.folder, "Assets");
                                } else if context_state == "context-multi" {
                                    assert_eq!(app.model.selected.len(), 2);
                                } else {
                                    assert!(
                                        app.model.show_inspector,
                                        "Context menu preview action did not run"
                                    );
                                }
                                println!("Context menu action passed: {state}");
                            })
                        })
                        .unwrap()
                        .unwrap();
                    }
                    cx.update(|_, cx| cx.quit()).unwrap();
                    break;
                }
            }
        })
        .detach();
    });
}

#[cfg(windows)]
fn capture(output: &std::path::Path) {
    use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    unsafe {
        let title: Vec<u16> = "Unity Package Explorer\0".encode_utf16().collect();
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
#[cfg(not(windows))]
fn capture(_: &std::path::Path) {
    panic!("Native capture requires Windows");
}

#[cfg(windows)]
fn show_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let title: Vec<u16> = "Unity Package Explorer\0".encode_utf16().collect();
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
#[cfg(not(windows))]
fn show_window() {}

#[cfg(windows)]
fn post_right_click(x: i32, y: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let title: Vec<u16> = "Unity Package Explorer\0".encode_utf16().collect();
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        let position = ((y as u32) << 16 | x as u32) as isize;
        assert_ne!(PostMessageW(hwnd, WM_RBUTTONDOWN, 2, position), 0);
        assert_ne!(PostMessageW(hwnd, WM_RBUTTONUP, 0, position), 0);
    }
}
#[cfg(not(windows))]
fn post_right_click(_: i32, _: i32) {
    panic!("Native input requires Windows");
}

#[cfg(windows)]
fn post_left_click(x: i32, y: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let title: Vec<u16> = "Unity Package Explorer\0".encode_utf16().collect();
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        let position = ((y as u32) << 16 | x as u32) as isize;
        assert_ne!(PostMessageW(hwnd, WM_LBUTTONDOWN, 1, position), 0);
        assert_ne!(PostMessageW(hwnd, WM_LBUTTONUP, 0, position), 0);
    }
}
#[cfg(not(windows))]
fn post_left_click(_: i32, _: i32) {
    panic!("Native input requires Windows");
}
