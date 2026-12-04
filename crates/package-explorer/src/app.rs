use crate::{
    design::{self, Palette},
    icons::Icons,
    model::{Model, SelectionModifiers, format_size, parent},
};
use gpui::{prelude::*, *};
use gpui_component::{
    Icon, IconName, Root, Selectable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    resizable::{ResizableState, h_resizable, resizable_panel},
};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
};
mod menus;
pub mod modals;
#[cfg(feature = "qa")]
pub mod qa;
mod views;

pub fn run(initial: Option<PathBuf>) {
    launch(initial, size(px(1200.0), px(780.0)), None);
}
pub fn launch(
    initial: Option<PathBuf>,
    dimensions: Size<Pixels>,
    capture: Option<(String, PathBuf)>,
) {
    Application::new()
        .with_assets(gpui_component_assets::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            let bounds = Bounds::centered(None, dimensions, cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(720.0), px(480.0))),
                    ..unity_ui::chrome::window_options()
                },
                move |window, cx| {
                    window.set_window_title("Unity Package Explorer");
                    let view = cx.new(|cx| Explorer::new(initial, window, cx));
                    #[cfg(feature = "qa")]
                    if let Some((state, output)) = capture {
                        qa::start(&view, state, output, window, cx);
                    }
                    #[cfg(not(feature = "qa"))]
                    let _ = capture;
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
        });
}

pub struct Explorer {
    model: Model,
    icons: Icons,
    search: Entity<InputState>,
    text: Entity<InputState>,
    metadata: Entity<InputState>,
    focus: FocusHandle,
    image: Option<Arc<RenderImage>>,
    image_size: [usize; 2],
    preview_key: Option<(u64, u64)>,
    dark: bool,
    prefs: crate::preferences::AppPreferences,
    menu: Option<usize>,
    pack_source: Option<PathBuf>,
    pack_output: Option<PathBuf>,
    selection_bytes: u64,
    selected_folders: std::collections::HashMap<String, usize>,
    pack_meta: bool,
    pack_tilde: bool,
    regen_scope: crate::guid::GuidScope,
    regen_rewrite_refs: bool,
    regen_sync_folders: bool,
    regen_output: Option<PathBuf>,
    regen_plan: Option<crate::guid::GuidPlan>,
    original_prefs: Option<crate::preferences::AppPreferences>,
    active_modal: Option<modals::ActiveModal>,
    options: bool,
    preview_fold: Option<bool>,
    recent_selected: Option<usize>,
    columns: usize,
    card_width: f32,
    list_scroll: UniformListScrollHandle,
    grid_scroll: UniformListScrollHandle,
    wide_panels: Entity<ResizableState>,
    horizontal_panels: Entity<ResizableState>,
    _subscriptions: Vec<Subscription>,
}
impl Explorer {
    fn variant(&self) -> design::Variant {
        design::variant(self.dark, self.prefs.general.theme)
    }

    fn new(initial: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = crate::preferences::AppPreferences::load().unwrap_or_default();
        design::theme(design::variant(true, prefs.general.theme), Some(window), cx);
        let first_run = !cfg!(feature = "qa")
            && crate::preferences::AppPreferences::config_path()
                .map(|p| !p.exists())
                .unwrap_or(false);
        let mut model = Model::new(None);
        model.extraction = Some(prefs.extraction.clone());
        model.include_meta = prefs.extraction.include_meta;
        model.destination = prefs.general.last_directory.clone();
        if let Some(path) = initial {
            model.open(path);
        }
        let updates = model.updates.clone();
        let icons = Icons::new(model.wake.clone());
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search package")
                .clean_on_escape()
        });
        let text = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .soft_wrap(false)
        });
        let metadata = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .soft_wrap(false)
        });
        let subscription = cx.subscribe_in(&search, window, |this, state, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                this.model.query = state.read(cx).value().to_string();
                this.model.rows_dirty = true;
                this.model.scroll_to = Some(0);
                this.refresh(window, cx);
            }
        });
        cx.spawn_in(window, async move |view, cx| {
            while updates.recv().await.is_ok() {
                let result = cx.update(|window, cx| {
                    view.update(cx, |this, cx| {
                        this.model.receive();
                        if let Some(path) = this.model.recent_new.take() {
                            this.prefs.recent_packages.retain(|e| e.path != path);
                            this.prefs
                                .recent_packages
                                .insert(0, crate::preferences::RecentPackageEntry { path });
                            this.prefs.recent_packages.truncate(100);
                            let _ = this.prefs.save();
                        }
                        this.icons.drain();
                        this.refresh(window, cx);
                    })
                });
                if !matches!(result, Ok(Ok(()))) {
                    break;
                }
            }
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window);
        Self {
            model,
            icons,
            search,
            text,
            metadata,
            focus,
            image: None,
            image_size: [0, 0],
            preview_key: None,
            dark: true,
            prefs,
            menu: None,
            pack_source: None,
            pack_output: None,
            selection_bytes: 0,
            selected_folders: Default::default(),
            pack_meta: true,
            pack_tilde: false,
            regen_scope: crate::guid::GuidScope::All,
            regen_rewrite_refs: true,
            regen_sync_folders: true,
            regen_output: None,
            regen_plan: None,
            original_prefs: None,
            active_modal: first_run.then_some(modals::ActiveModal::FirstRunSetup),
            preview_fold: None,
            recent_selected: None,
            options: false,
            columns: 1,
            card_width: 136.0,
            list_scroll: UniformListScrollHandle::new(),
            grid_scroll: UniformListScrollHandle::new(),
            wide_panels: cx.new(|_| ResizableState::default()),
            horizontal_panels: cx.new(|_| ResizableState::default()),
            _subscriptions: vec![subscription],
        }
    }
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.selection_bytes = 0;
        self.selected_folders.clear();
        if let Some(pk) = &self.model.package {
            for path in &self.model.selected {
                if let Some(&i) = self.model.asset_ids.get(path)
                    && !pk.assets[i].is_folder()
                {
                    self.selection_bytes += pk.assets[i].size();
                    let mut prefix = path.as_str();
                    while let Some((folder, _)) = prefix.rsplit_once('/') {
                        *self.selected_folders.entry(folder.to_owned()).or_default() += 1;
                        prefix = folder;
                    }
                }
            }
        }
        self.model.rebuild();
        if self.search.read(cx).value().as_ref() != self.model.query {
            self.search.update(cx, |state, cx| {
                state.set_value(self.model.query.clone(), window, cx)
            });
        }
        let key = (self.model.generation, self.model.request);
        if self.model.preview.is_none() {
            self.image = None;
            self.preview_key = None;
        } else if let Some(preview) = self.model.preview.as_mut()
            && self.preview_key != Some(key)
        {
            self.image = preview.image.take().map(|raster| {
                self.image_size = raster.size;
                design::render_image(raster)
            });
            self.text.update(cx, |state, cx| {
                state.set_value(preview.text.clone().unwrap_or_default(), window, cx)
            });
            self.metadata.update(cx, |state, cx| {
                state.set_value(preview.metadata.clone().unwrap_or_default(), window, cx)
            });
            self.preview_key = Some(key);
        }
        if let Some(index) = self.model.scroll_to.take() {
            self.list_scroll.scroll_to_item(index, ScrollStrategy::Top);
            self.grid_scroll
                .scroll_to_item(index / self.columns.max(1), ScrollStrategy::Top);
        }
        cx.notify();
    }
    fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(original) = self.original_prefs.take() {
            self.prefs = original;
            self.sync_settings();
            design::theme(self.variant(), Some(window), cx);
        }
        let closed = self.active_modal.take();
        if closed == Some(modals::ActiveModal::RegenerateGuids) {
            self.model.dismiss_regen_report();
        }
        if closed == Some(modals::ActiveModal::FirstRunSetup) {
            let _ = self.prefs.save();
        }
        self.focus.focus(window);
        cx.notify();
    }
    fn navigate(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        self.model.navigate(path);
        self.refresh(window, cx);
    }
    fn file_click(
        &mut self,
        index: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window);
        let mods = event.modifiers();
        self.model.click_row(
            index,
            SelectionModifiers {
                shift: mods.shift,
                control: mods.control || mods.platform,
            },
        );
        if event.click_count() == 2 {
            let row = self.model.rows[index].clone();
            if row.folder {
                self.model.navigate(row.path);
            } else {
                self.model.show_inspector = true;
            }
        }
        self.refresh(window, cx);
    }
    fn keyboard(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if key == "escape"
            && self.model.error.is_some()
            && (self.model.pack.is_some() || self.model.pack_result.is_some())
        {
            self.model.error = None;
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.model.pack.is_some() {
            self.model.cancel_pack();
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.model.pack_result.is_some() {
            self.model.dismiss_pack_result();
            self.focus.focus(window);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.model.pack.is_some() || self.model.pack_result.is_some() {
            return;
        }
        if key == "escape" && self.model.extraction_session.is_some() {
            if self
                .model
                .extraction_session
                .as_ref()
                .is_some_and(|s| s.is_running())
            {
                self.model.cancel_extraction();
            } else {
                self.model.dismiss_extraction();
                self.focus.focus(window);
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.model.extraction_session.is_some() {
            return;
        }
        if key == "escape" && self.active_modal.is_some() {
            self.close_modal(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.menu.is_some() && key == "escape" {
            self.menu = None;
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.active_modal.is_some() || self.menu.is_some() {
            return;
        }
        let mut handled = true;
        if (mods.control || mods.platform) && mods.shift && key == "g" {
            self.open_regenerate_guids(cx);
        } else if (mods.control || mods.platform) && mods.shift && key == "p" {
            self.active_modal = Some(modals::ActiveModal::PackFolder);
        } else if (mods.control || mods.platform) && mods.shift && key == "h" {
            self.model.extract_here();
        } else if (mods.control || mods.platform) && key == "," {
            self.active_modal = Some(modals::ActiveModal::Preferences(
                modals::PreferencesTab::General,
            ));
        } else if (mods.control || mods.platform) && key == "o" {
            self.model.open_picker();
        } else if (mods.control || mods.platform) && key == "f" {
            self.search.update(cx, |state, cx| state.focus(window, cx));
        } else if (mods.control || mods.platform) && key == "e" {
            self.model.extract_picker();
        } else if mods.alt && key == "p" {
            self.model.show_inspector = !self.model.show_inspector;
        } else if !self.focus.is_focused(window) {
            return;
        } else if (mods.control || mods.platform) && key == "a" {
            self.model.selected = self.model.rows.iter().map(|row| row.path.clone()).collect();
        } else if key == "backspace" {
            self.model.navigate(parent(&self.model.folder).to_owned());
        } else if key == "enter" {
            if let Some(path) = self.model.active.clone() {
                if self
                    .model
                    .rows
                    .iter()
                    .any(|row| row.path == path && row.folder)
                {
                    self.model.navigate(path);
                } else {
                    self.model.show_inspector = true;
                }
            }
        } else {
            let stride = if self.model.grid_view {
                self.columns as isize
            } else {
                1
            };
            let movement = match key {
                "down" => Some(stride),
                "up" => Some(-stride),
                "right" => Some(1),
                "left" => Some(-1),
                _ => None,
            };
            if let Some(movement) = movement {
                if !self.model.rows.is_empty() {
                    let old =
                        self.model.active.as_ref().and_then(|path| {
                            self.model.rows.iter().position(|row| &row.path == path)
                        });
                    let index = old.map_or(0, |i| {
                        i.saturating_add_signed(movement)
                            .min(self.model.rows.len() - 1)
                    });
                    self.model.click_row(
                        index,
                        SelectionModifiers {
                            shift: mods.shift,
                            control: mods.control,
                        },
                    );
                    self.model.scroll_to = Some(index);
                }
            } else {
                handled = false;
            }
        }
        if handled {
            cx.stop_propagation();
            self.refresh(window, cx);
        }
    }
    fn icon(&mut self, extension: &str, folder: bool, pixels: f32, p: Palette) -> AnyElement {
        match self.icons.get(extension, folder) {
            Some(image) => img(image)
                .size(px(pixels))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => Icon::new(if folder {
                IconName::Folder
            } else {
                IconName::File
            })
            .size(px(pixels))
            .text_color(p.accent)
            .into_any_element(),
        }
    }
    fn sort(&mut self, column: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.sort_column == column {
            self.model.descending = !self.model.descending;
        } else {
            self.model.sort_column = column;
            self.model.descending = false;
        }
        self.model.rows_dirty = true;
        self.refresh(window, cx);
    }
}

impl Render for Explorer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.model.rebuild();
        let p = design::palette_for(self.variant());
        let compact = false;
        let sizes = self.horizontal_panels.read(cx).sizes();
        let width = sizes
            .get(1)
            .map(|v| f32::from(*v))
            .filter(|v| *v > 100.0)
            .unwrap_or(f32::from(window.viewport_size().width) - 280.0);
        let width = if self.model.show_inspector && self.model.package.is_some() {
            width - 400.0
        } else {
            width
        };
        self.columns = if !self.model.grid_view {
            1
        } else {
            ((width - 16.0) / 124.0).floor().max(1.0) as usize
        };
        self.card_width =
            ((width - 8.0 - 4.0 * (self.columns - 1) as f32) / self.columns as f32).max(80.0);
        let sidebar = self.sidebar(cx);
        let browser = self.browser(compact, cx);
        let center = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.pane_content)
            .child(self.navigation(cx))
            .child(self.filter_bar(cx))
            .child(div().flex_1().min_h_0().child(browser))
            .into_any_element();
        let content = if self.model.show_inspector && self.model.package.is_some() {
            let inspector = self.inspector(compact, window, cx);
            h_resizable("preview-horizontal")
                .with_state(&self.wide_panels)
                .child(resizable_panel().child(center))
                .child(
                    resizable_panel()
                        .size(px(400.0))
                        .size_range(px(300.0)..px(700.0))
                        .child(inspector),
                )
                .into_any_element()
        } else {
            center
        };
        let mut root = div()
            .id("explorer")
            .relative()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(p.surface)
            .text_color(p.text)
            .text_size(px(13.0))
            .font_family("Segoe UI")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::keyboard))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                if let Some(path) = paths.paths().first() {
                    this.model.open(path.clone());
                    this.refresh(window, cx);
                }
            }))
            .child(self.menu_bar(cx))
            .child(self.toolbar(cx))
            .child(
                div().flex_1().min_h_0().child(
                    h_resizable("main-panels")
                        .with_state(&self.horizontal_panels)
                        .child(
                            resizable_panel()
                                .size(px(280.0))
                                .size_range(px(200.0)..px(400.0))
                                .child(sidebar),
                        )
                        .child(resizable_panel().child(content)),
                ),
            )
            .child(self.footer(cx));
        if let Some(menu) = self.menu {
            root = root.child(self.menu_overlay(menu, cx));
        }
        if self.active_modal.is_some() {
            root = root.child(self.modal_overlay(cx));
        }
        if self.model.extraction_session.is_some() {
            root = root.child(self.extraction_modal_overlay(cx));
        }
        if self.model.pack.is_some() || self.model.pack_result.is_some() {
            root = root.child(self.pack_modal_overlay(cx));
        }
        if self.options || self.model.error.is_some() || self.model.notice.is_some() {
            root = root.child(self.overlays(cx));
        }
        root
    }
}
