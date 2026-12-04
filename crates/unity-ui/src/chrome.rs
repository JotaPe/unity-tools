use crate::design::Palette;
use gpui::{prelude::*, *};
#[cfg(not(windows))]
use gpui_component::InteractiveElementExt;
use gpui_component::{ActiveTheme, Icon, IconName, Sizable};

pub fn window_options() -> WindowOptions {
    WindowOptions {
        titlebar: Some(gpui_component::TitleBar::title_bar_options()),
        ..Default::default()
    }
}

/// Custom 30px Unity-styled titlebar with reliable cross-platform window controls.
///
/// Unlike `gpui_component::TitleBar` (which omits click handlers on Windows and relies
/// solely on non-client `WindowControlArea` hit-testing), this titlebar keeps only the
/// empty drag spacer as `WindowControlArea::Drag` and handles Minimize, Maximize/Restore,
/// and Close as normal client-area buttons with explicit actions on both Windows and Linux.
#[derive(IntoElement)]
pub struct TitleBar {
    palette: Palette,
    children: Vec<AnyElement>,
}

impl TitleBar {
    pub fn new(palette: Palette) -> Self {
        Self {
            palette,
            children: Vec::new(),
        }
    }
}

impl ParentElement for TitleBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

#[cfg(target_os = "linux")]
struct DragState {
    should_move: bool,
}

#[cfg(target_os = "linux")]
impl Render for DragState {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[cfg(windows)]
fn hwnd_of(window: &Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => {
            Some(win32.hwnd.get() as windows_sys::Win32::Foundation::HWND)
        }
        _ => None,
    }
}

#[cfg(windows)]
fn start_window_drag(window: &Window) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SC_MOVE, WM_SYSCOMMAND};
    const SC_MOVE_CAPTION: usize = (SC_MOVE as usize) | 0x0002;
    if let Some(hwnd) = hwnd_of(window) {
        // SAFETY: `hwnd` is borrowed from the live `Window` on the UI thread.
        // Releasing capture before posting `WM_SYSCOMMAND` (`SC_MOVE | HTCAPTION`)
        // hands off the drag to Win32's native move loop without re-entering GPUI.
        unsafe {
            ReleaseCapture();
            PostMessageW(hwnd, WM_SYSCOMMAND, SC_MOVE_CAPTION, 0);
        }
    }
}

fn toggle_maximize(window: &mut Window) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SW_MAXIMIZE, SW_NORMAL, ShowWindowAsync,
        };
        if let Some(hwnd) = hwnd_of(window) {
            let cmd = if window.is_maximized() {
                SW_NORMAL
            } else {
                SW_MAXIMIZE
            };
            // SAFETY: `hwnd` is borrowed from the live `Window` via `HasWindowHandle` on
            // the UI thread; `ShowWindowAsync` accepts a valid HWND and show-command flag.
            unsafe {
                ShowWindowAsync(hwnd, cmd);
            }
            window.refresh();
            return;
        }
    }
    window.zoom_window();
}

fn close_window(window: &mut Window) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
        if let Some(hwnd) = hwnd_of(window) {
            // SAFETY: `hwnd` is borrowed from the live `Window` via `HasWindowHandle`;
            // posting `WM_CLOSE` with zero WPARAM/LPARAM triggers standard close handling.
            let posted = unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
            if posted != 0 {
                return;
            }
        }
    }
    window.remove_window();
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = self.palette;
        let left_pad = if cfg!(target_os = "macos") {
            px(80.0)
        } else {
            px(12.0)
        };

        #[allow(unused_mut)]
        let mut drag = div()
            .id("title-bar-drag")
            .flex_1()
            .h_full()
            .min_w(px(16.0));
        #[cfg(not(windows))]
        {
            drag = drag.window_control_area(WindowControlArea::Drag);
        }

        #[cfg(target_os = "macos")]
        {
            drag = drag.on_double_click(|_, window, _| window.titlebar_double_click());
        }

        #[cfg(target_os = "linux")]
        {
            let state = window.use_state(cx, |_, _| DragState { should_move: false });
            drag = drag
                .on_double_click(|_, window, _| toggle_maximize(window))
                .on_mouse_down(MouseButton::Right, |ev, window, _| {
                    window.show_window_menu(ev.position);
                })
                .on_mouse_down_out(window.listener_for(&state, |state, _, _, _| {
                    state.should_move = false;
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    window.listener_for(&state, |state, _, _, _| {
                        state.should_move = true;
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    window.listener_for(&state, |state, _, _, _| {
                        state.should_move = false;
                    }),
                )
                .on_mouse_move(window.listener_for(&state, |state, _, window, _| {
                    if state.should_move {
                        state.should_move = false;
                        window.start_window_move();
                    }
                }));
        }

        let controls = if cfg!(target_os = "macos") {
            div().id("window-controls")
        } else {
            let maximized = window.is_maximized();
            let danger_bg = cx.theme().danger;
            let danger_active = cx.theme().danger_active;
            let danger_fg = cx.theme().danger_foreground;

            let control_btn = |id: &'static str, icon: IconName, close: bool| {
                let hover_bg = if close { danger_bg } else { p.hover };
                let active_bg = if close { danger_active } else { p.divider };
                let hover_fg = if close { danger_fg } else { p.ink_strong };
                div()
                    .id(id)
                    .flex()
                    .w(px(36.0))
                    .h_full()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_color(p.ink)
                    .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                    .active(move |s| s.bg(active_bg).text_color(hover_fg))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(Icon::new(icon).small())
            };

            div()
                .id("window-controls")
                .flex()
                .items_center()
                .flex_shrink_0()
                .h_full()
                .child(
                    control_btn("window-minimize", IconName::WindowMinimize, false).on_click(
                        |_, window, cx| {
                            cx.stop_propagation();
                            window.minimize_window();
                        },
                    ),
                )
                .child(
                    control_btn(
                        "window-maximize",
                        if maximized {
                            IconName::WindowRestore
                        } else {
                            IconName::WindowMaximize
                        },
                        false,
                    )
                    .on_click(|_, window, cx| {
                        cx.stop_propagation();
                        toggle_maximize(window);
                    }),
                )
                .child(
                    control_btn("window-close", IconName::WindowClose, true).on_click(
                        |_, window, cx| {
                            cx.stop_propagation();
                            close_window(window);
                        },
                    ),
                )
        };

        let bar = div()
            .id("title-bar")
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .h(px(30.0))
            .pl(left_pad)
            .bg(p.tabbar)
            .border_b_1()
            .border_color(p.divider);
        #[cfg(windows)]
        let bar = bar.on_mouse_down(MouseButton::Left, |ev, window, cx| {
            cx.stop_propagation();
            if ev.click_count == 2 {
                toggle_maximize(window);
            } else {
                start_window_drag(window);
            }
        });
        bar
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .h_full()
                    .children(self.children),
            )
            .child(drag)
            .child(controls)
    }
}

pub fn render_titlebar(
    app_title: &'static str,
    p: &Palette,
    menu_items: &[&'static str],
) -> AnyElement {
    let mut bar = div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            Icon::new(IconName::Inbox)
                .size(px(16.0))
                .text_color(p.accent),
        )
        .child(div().font_weight(FontWeight::SEMIBOLD).child(app_title));
    for &item in menu_items {
        bar = bar.child(div().text_color(p.muted).child(item));
    }
    TitleBar::new(*p).child(bar).into_any_element()
}
