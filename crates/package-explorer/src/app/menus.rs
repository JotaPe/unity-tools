use super::*;
use gpui_component::menu::{PopupMenu, PopupMenuItem};

impl Explorer {
    pub(super) fn menu_overlay(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        use modals::{ActiveModal as M, PreferencesTab as T};
        const ITEMS: [&[&str]; 4] = [
            &[
                "Open Package…",
                "Recent Packages…",
                "Pack Folder…",
                "Extract Here",
                "Close Package",
                "Preferences…",
                "Quit",
            ],
            &[
                "Select All",
                "Select None",
                "Invert Selection",
                "Regenerate GUIDs…",
            ],
            &["List View", "Grid View", "Toggle Inspector", "Toggle Theme"],
            &["First Run Setup…", "Shortcuts", "About"],
        ];
        let p = design::palette_for(self.variant());
        let mut list = div()
            .absolute()
            .top(px(30.))
            .left(px([140., 182., 226., 274.][index]))
            .w(px(192.))
            .bg(p.panel)
            .border_1()
            .border_color(p.divider)
            .p_1()
            .occlude();
        for (i, &name) in ITEMS[index].iter().enumerate() {
            list = list.child(
                div()
                    .id(("command", i))
                    .px_3()
                    .py_1()
                    .cursor_pointer()
                    .hover(|el| el.bg(p.selection))
                    .child(name)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.menu = None;
                        match (index, i) {
                            (0, 0) => this.model.open_picker(),
                            (0, 1) => this.active_modal = Some(M::RecentPackages),
                            (0, 2) => this.active_modal = Some(M::PackFolder),
                            (0, 3) => this.model.extract_here(),
                            (0, 4) => this.model.close(),
                            (0, 5) => this.active_modal = Some(M::Preferences(T::General)),
                            (0, 6) => cx.quit(),
                            (1, 0) => this
                                .model
                                .selected
                                .extend(this.model.rows.iter().map(|r| r.path.clone())),
                            (1, 1) => this.model.selected.clear(),
                            (1, 2) => {
                                for row in &this.model.rows {
                                    if !this.model.selected.remove(&row.path) {
                                        this.model.selected.insert(row.path.clone());
                                    }
                                }
                            }
                            (1, 3) => this.open_regenerate_guids(cx),
                            (2, 0) => this.model.grid_view = false,
                            (2, 1) => this.model.grid_view = true,
                            (2, 2) => this.model.show_inspector = !this.model.show_inspector,
                            (2, 3) => {
                                this.dark = !this.dark;
                                design::theme(this.variant(), Some(w), cx);
                            }
                            (3, 0) => this.active_modal = Some(M::FirstRunSetup),
                            (3, 1) => this.active_modal = Some(M::Preferences(T::Shortcuts)),
                            (3, 2) => this.active_modal = Some(M::Preferences(T::About)),
                            _ => {}
                        }
                        if index == 1 {
                            this.model.rows_dirty = true;
                        }
                        this.refresh(w, cx);
                    })),
            );
        }
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("menu-dismiss")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.menu = None;
                            cx.notify();
                        }),
                    ),
            )
            .child(list)
            .into_any_element()
    }
    pub(super) fn item_context(
        &self,
        path: String,
        folder: bool,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let view = cx.entity().downgrade();
        move |menu, window, cx| {
            let Ok((paths, disabled, focus)) = view.update(cx, |this, cx| {
                this.model.context_select(&path);
                this.refresh(window, cx);
                (
                    this.model.selected.clone(),
                    this.model.busy.is_some() || this.model.destination_dialog,
                    this.focus.clone(),
                )
            }) else {
                return menu;
            };
            let open = view.clone();
            let open_path = path.clone();
            let extract = view.clone();
            let copy_paths = paths.iter().cloned().collect::<Vec<_>>().join("\n");
            let label = if paths.len() > 1 {
                format!("Extract {} selected items…", paths.len())
            } else if folder {
                "Extract folder and contents…".into()
            } else {
                "Extract this file…".into()
            };
            menu.min_w(px(260.0))
                .action_context(focus)
                .label(if paths.len() > 1 {
                    format!("{} selected items", paths.len())
                } else {
                    path.rsplit('/').next().unwrap_or(&path).to_owned()
                })
                .item(
                    PopupMenuItem::new(if folder {
                        "Open folder"
                    } else {
                        "Preview file"
                    })
                    .icon(if folder {
                        IconName::Folder
                    } else {
                        IconName::File
                    })
                    .disabled(paths.len() > 1)
                    .on_click(move |_, window, cx| {
                        let _ = open.update(cx, |this, cx| {
                            if folder {
                                this.model.navigate(open_path.clone());
                            } else {
                                this.model.select_path(&open_path);
                                this.model.show_inspector = true;
                            }
                            this.refresh(window, cx);
                        });
                    }),
                )
                .separator()
                .item(
                    PopupMenuItem::new(label)
                        .icon(IconName::ArrowDown)
                        .disabled(disabled)
                        .on_click(move |_, _, cx| {
                            let _ = extract.update(cx, |this, cx| {
                                this.model.extract_paths_picker(paths.clone());
                                cx.notify();
                            });
                        }),
                )
                .when(folder, |menu| {
                    menu.label("Includes every nested file and folder.")
                })
                .separator()
                .item(
                    PopupMenuItem::new("Copy package path")
                        .icon(IconName::Copy)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_paths.clone()))
                        }),
                )
        }
    }
}
