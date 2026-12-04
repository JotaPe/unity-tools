use super::*;
use gpui_component::menu::ContextMenuExt;

pub(super) fn ubtn(id: impl Into<ElementId>, label: &str, p: design::Palette) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(22.0))
        .px_2()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_1()
        .rounded(px(3.0))
        .border_1()
        .border_color(p.field_border)
        .bg(p.button)
        .text_size(px(12.0))
        .text_color(p.text)
        .cursor_pointer()
        .hover(|el| el.bg(p.button_hover))
        .child(label.to_owned())
}

fn ibtn(id: impl Into<ElementId>, icon: IconName, p: design::Palette) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(22.0))
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(3.0))
        .border_1()
        .border_color(p.field_border)
        .bg(p.button)
        .cursor_pointer()
        .hover(|el| el.bg(p.button_hover))
        .child(Icon::new(icon).size(px(14.0)).text_color(p.text))
}

fn disabled_el(el: Stateful<Div>, off: bool) -> Stateful<Div> {
    if off {
        el.opacity(0.45).cursor_default()
    } else {
        el
    }
}

impl Explorer {
    /// 30px title / menu bar.
    pub(super) fn menu_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let mut bar = div().flex().items_center().gap_1().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .pr_2()
                .text_size(px(12.0))
                .text_color(p.ink_strong)
                .font_weight(FontWeight::SEMIBOLD)
                .child(Icon::new(IconName::Inbox).size(px(14.0)))
                .child("Package Explorer"),
        );
        for (i, name) in ["File", "Edit", "View", "Help"].into_iter().enumerate() {
            bar = bar.child(
                div()
                    .id(("menu", i))
                    .px_2()
                    .py_1()
                    .rounded(px(3.))
                    .text_size(px(12.0))
                    .text_color(p.ink)
                    .cursor_pointer()
                    .hover(|el| el.bg(p.hover))
                    .child(name)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.menu = Some(i);
                        cx.notify();
                    })),
            );
        }
        unity_ui::chrome::TitleBar::new(p)
            .child(bar)
            .into_any_element()
    }

    /// 30px contents-pane header: nav buttons, breadcrumbs, search, view switch.
    pub(super) fn navigation(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let mut crumbs = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_1()
            .overflow_hidden()
            .text_size(px(12.0))
            .child(
                div()
                    .id("root-crumb")
                    .cursor_pointer()
                    .child("Package")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.navigate(String::new(), window, cx)),
                    ),
            );
        let mut path = String::new();
        for (index, part) in self
            .model
            .folder
            .split('/')
            .filter(|s| !s.is_empty())
            .enumerate()
        {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(part);
            let target = path.clone();
            crumbs = crumbs.child(div().text_color(p.muted).child(">")).child(
                div()
                    .id(("crumb", index))
                    .cursor_pointer()
                    .whitespace_nowrap()
                    .child(part.to_owned())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.navigate(target.clone(), window, cx)
                    })),
            );
        }
        let at_root = self.model.folder.is_empty();
        let grid = self.model.grid_view;
        div()
            .h(px(30.0))
            .flex_shrink_0()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .bg(p.pane_header)
            .border_b_1()
            .border_color(p.divider)
            .child(disabled_el(
                ibtn("back", IconName::ArrowLeft, p).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.navigate(parent(&this.model.folder).to_owned(), window, cx)
                    },
                )),
                at_root,
            ))
            .child(disabled_el(
                ibtn("fwd", IconName::ArrowRight, p).on_click(|_, _, _| {}),
                true,
            ))
            .child(disabled_el(
                ibtn("up", IconName::ArrowUp, p).on_click(cx.listener(|this, _, window, cx| {
                    this.navigate(parent(&this.model.folder).to_owned(), window, cx)
                })),
                at_root,
            ))
            .child(crumbs)
            .child(
                div().w(px(220.0)).child(
                    Input::new(&self.search)
                        .small()
                        .prefix(Icon::new(IconName::Search))
                        .cleanable(true),
                ),
            )
            .child(
                div()
                    .flex()
                    .gap_px()
                    .child(
                        ibtn("list", IconName::Menu, p)
                            .when(!grid, |el| el.bg(p.selection))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.grid_view = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        ibtn("grid", IconName::LayoutDashboard, p)
                            .when(grid, |el| el.bg(p.selection))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.grid_view = true;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    /// 28px filter sub-bar.
    pub(super) fn filter_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let total = self.model.package.as_ref().map_or(0, |pk| pk.file_count);
        let sel = self.model.selected.len().min(total);
        let skipped = total.saturating_sub(sel);
        let mut tabs = div().flex().gap_px();
        for (i, label) in [
            format!("All ({total})"),
            format!("Selected ({sel})"),
            format!("Skipped ({skipped})"),
        ]
        .into_iter()
        .enumerate()
        {
            let on = self.model.filter == i as u8;
            tabs = tabs.child(
                ubtn(("filter", i), &label, p)
                    .when(on, |el| el.bg(p.selection))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.model.filter = i as u8;
                        this.model.rows_dirty = true;
                        this.refresh(window, cx);
                    })),
            );
        }
        div()
            .h(px(28.0))
            .flex_shrink_0()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .bg(p.toolbar)
            .border_b_1()
            .border_color(p.divider)
            .child(tabs)
            .child(div().w(px(1.0)).h(px(16.0)).bg(p.divider))
            .child(
                ubtn("sel-all", "Select All", p).on_click(cx.listener(|this, _, window, cx| {
                    this.model.selected = this.model.rows.iter().map(|r| r.path.clone()).collect();
                    this.refresh(window, cx);
                })),
            )
            .child(
                ubtn("sel-none", "None", p).on_click(cx.listener(|this, _, window, cx| {
                    this.model.selected.clear();
                    this.refresh(window, cx);
                })),
            )
            .child(
                ubtn("sel-inv", "Invert", p).on_click(cx.listener(|this, _, window, cx| {
                    let all: Vec<_> = this.model.rows.iter().map(|r| r.path.clone()).collect();
                    this.model.selected = all
                        .into_iter()
                        .filter(|path| !this.model.selected.contains(path))
                        .collect();
                    this.refresh(window, cx);
                })),
            )
            .child(div().flex_1())
            .child(
                ubtn(
                    "sort",
                    &format!(
                        "Sort {} {}",
                        ["Name", "Type", "Size", "Path"][self.model.sort_column],
                        if self.model.descending { "▴" } else { "▾" }
                    ),
                    p,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.model.sort_column = (this.model.sort_column + 1) % 4;
                    this.model.rows_dirty = true;
                    this.refresh(window, cx);
                })),
            )
            .into_any_element()
    }

    /// 32px flat Unity toolbar.
    pub(super) fn toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let none = self.model.package.is_none();
        div()
            .h(px(32.0))
            .flex_shrink_0()
            .px_2()
            .flex()
            .items_center()
            .gap_1()
            .bg(p.toolbar)
            .border_b_1()
            .border_color(p.divider)
            .child(
                ubtn("open", "Open Package…", p).on_click(cx.listener(|this, _, _, cx| {
                    this.model.open_picker();
                    cx.notify();
                })),
            )
            .child(ubtn("pack-folder", "Pack Folder…", p).on_click(cx.listener(
                |this, _, _, cx| {
                    this.active_modal = Some(modals::ActiveModal::PackFolder);
                    cx.notify();
                },
            )))
            .child(disabled_el(
                ubtn("extract-here", "Extract Here", p).on_click(cx.listener(|this, _, _, cx| {
                    this.model.extract_here();
                    cx.notify();
                })),
                none || self.model.busy.is_some(),
            ))
            .child(disabled_el(
                ubtn("regen-guids", "Regenerate GUIDs…", p).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.open_regenerate_guids(cx);
                    },
                )),
                none || self.model.busy.is_some() || self.model.regen_busy,
            ))
            .child(disabled_el(
                ibtn("refresh", IconName::Redo, p).on_click(cx.listener(|this, _, window, cx| {
                    this.model.rows_dirty = true;
                    this.model.tree_dirty = true;
                    this.refresh(window, cx);
                })),
                none,
            ))
            .child(ibtn("history", IconName::Calendar, p).on_click(cx.listener(
                |this, _, _, cx| {
                    this.active_modal = Some(modals::ActiveModal::RecentPackages);
                    cx.notify();
                },
            )))
            .child(div().flex_1())
            .child(
                ibtn("settings", IconName::Settings, p).on_click(cx.listener(|this, _, _, cx| {
                    this.active_modal = Some(modals::ActiveModal::Preferences(
                        modals::PreferencesTab::General,
                    ));
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    /// 280px folders sidebar.
    pub(super) fn sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let tree = uniform_list(
            "folder-tree",
            self.model.tree.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let p = design::palette_for(this.variant());
                range
                    .map(|index| {
                        let node = this.model.tree[index].clone();
                        let path = node.path.clone();
                        let toggle_path = path.clone();
                        let selected = this
                            .selected_folders
                            .get(&path)
                            .copied()
                            .unwrap_or_default();
                        let total = this
                            .model
                            .package
                            .as_ref()
                            .and_then(|pk| pk.folder_counts.get(&path))
                            .copied()
                            .unwrap_or_default();
                        let active = this.model.folder == path;
                        let context = this.item_context(path.clone(), true, cx);
                        div()
                            .id(("folder", index))
                            .w_full()
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .gap_1()
                            .pl(px(6.0 + node.depth as f32 * 14.0))
                            .pr_2()
                            .text_size(px(12.0))
                            .text_color(p.text)
                            .when(active, |el| el.bg(p.selection))
                            .hover(|el| if active { el } else { el.bg(p.hover) })
                            .cursor_pointer()
                            .child(
                                div()
                                    .id(("expand", index))
                                    .size(px(14.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(node.children, |el| {
                                        el.child(
                                            Icon::new(if this.model.expanded.contains(&path) {
                                                IconName::ChevronDown
                                            } else {
                                                IconName::ChevronRight
                                            })
                                            .size(px(12.0))
                                            .text_color(p.muted),
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, window, cx| {
                                                cx.stop_propagation();
                                                if !this.model.expanded.remove(&toggle_path) {
                                                    this.model.expanded.insert(toggle_path.clone());
                                                }
                                                this.model.tree_dirty = true;
                                                this.refresh(window, cx);
                                            }),
                                        )
                                    }),
                            )
                            .child(this.icon("", true, 16.0, p))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_ellipsis()
                                    .overflow_hidden()
                                    .child(node.path.rsplit('/').next().unwrap_or("").to_owned()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(p.muted)
                                    .child(format!("{selected}/{total}")),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.navigate(path.clone(), window, cx)
                            }))
                            .context_menu(context)
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.pane_nav)
            .border_r_1()
            .border_color(p.divider)
            .child(
                div()
                    .h(px(28.0))
                    .flex_shrink_0()
                    .px_2()
                    .flex()
                    .items_center()
                    .bg(p.pane_header)
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.muted)
                    .child("FOLDERS"),
            )
            .child(tree)
            .child(
                div()
                    .m_2()
                    .p_2()
                    .flex()
                    .gap_2()
                    .items_start()
                    .flex_shrink_0()
                    .rounded(px(3.0))
                    .bg(p.field)
                    .border_1()
                    .border_color(p.divider)
                    .text_size(px(11.0))
                    .text_color(p.muted)
                    .child(Icon::new(IconName::Info).size(px(14.0)).flex_shrink_0())
                    .child(div().flex_1().min_w_0().child(
                        "Counts show selected / total entries. Drop another .unitypackage anywhere to switch.",
                    )),
            )
            .into_any_element()
    }
    fn card(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = self.model.rows[index].clone();
        let p = design::palette_for(self.variant());
        let selected = self.model.selected.contains(&row.path);
        div()
            .id(("card", index))
            .w(px(self.card_width))
            .flex_shrink_0()
            .min_w_0()
            .h(px(110.0))
            .rounded(px(3.0))
            .border_1()
            .border_color(if selected {
                p.accent
            } else {
                gpui::transparent_black()
            })
            .when(selected, |el| el.bg(p.selection))
            .hover(|el| el.bg(p.raised))
            .cursor_pointer()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .py_3()
            .px_2()
            .gap_2()
            .child(self.icon(&row.extension, row.folder, 44.0, p))
            .child(
                div()
                    .w_full()
                    .h(px(34.0))
                    .text_center()
                    .text_xs()
                    .overflow_hidden()
                    .child(row.name().to_owned()),
            )
            .child(
                div()
                    .text_color(p.muted)
                    .text_size(px(10.0))
                    .child(if row.folder {
                        "Folder".into()
                    } else {
                        format_size(row.size)
                    }),
            )
            .when(selected, |el| {
                el.child(
                    div()
                        .absolute()
                        .right_2()
                        .top_2()
                        .size(px(15.0))
                        .rounded_sm()
                        .bg(p.accent)
                        .child(
                            Icon::new(IconName::Check)
                                .size(px(14.0))
                                .text_color(p.surface),
                        ),
                )
            })
            .on_click(
                cx.listener(move |this, event, window, cx| {
                    this.file_click(index, event, window, cx)
                }),
            )
            .context_menu(self.item_context(row.path.clone(), row.folder, cx))
            .into_any_element()
    }
    fn file_row(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = self.model.rows[index].clone();
        let p = design::palette_for(self.variant());
        div()
            .id(("row", index))
            .w_full()
            .h(px(26.0))
            .border_b_1()
            .border_color(p.line.opacity(0.45))
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .cursor_pointer()
            .when(self.model.selected.contains(&row.path), |el| {
                el.bg(p.selection)
            })
            .hover(|el| el.bg(p.raised))
            .child(
                div()
                    .id(("selection", index))
                    .w(px(32.0))
                    .h(px(40.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.focus.focus(window);
                        this.model.click_row(
                            index,
                            SelectionModifiers {
                                control: true,
                                shift: false,
                            },
                        );
                        this.refresh(window, cx);
                    }))
                    .child(
                        div()
                            .size(px(15.0))
                            .rounded_sm()
                            .border_1()
                            .border_color(if self.model.selected.contains(&row.path) {
                                p.accent
                            } else {
                                p.line
                            })
                            .when(self.model.selected.contains(&row.path), |el| {
                                el.bg(p.accent).child(
                                    Icon::new(IconName::Check)
                                        .size(px(13.0))
                                        .text_color(gpui::white()),
                                )
                            }),
                    ),
            )
            .child(self.icon(&row.extension, row.folder, 18.0, p))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_ellipsis()
                    .child(row.name().to_owned()),
            )
            .when(!self.model.query.is_empty(), |el| {
                el.child(
                    div()
                        .w(px(160.0))
                        .text_xs()
                        .text_color(p.muted)
                        .text_ellipsis()
                        .child(row.path.clone()),
                )
            })
            .child(
                div()
                    .w(px(75.0))
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(p.muted)
                    .child(if row.folder {
                        "Folder".into()
                    } else {
                        row.extension.clone()
                    }),
            )
            .child(
                div()
                    .w(px(85.0))
                    .flex_shrink_0()
                    .text_right()
                    .font_family("Consolas")
                    .text_xs()
                    .flex_shrink_0()
                    .child(if row.folder {
                        String::new()
                    } else {
                        format_size(row.size)
                    }),
            )
            .on_click(
                cx.listener(move |this, event, window, cx| {
                    this.file_click(index, event, window, cx)
                }),
            )
            .context_menu(self.item_context(row.path.clone(), row.folder, cx))
            .into_any_element()
    }
    pub(super) fn browser(&mut self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let mut body = div()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .p_1()
            .gap_1()
            .bg(p.pane_content);

        if self.model.package.is_none() {
            return body
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_4()
                        .child(
                            Icon::new(IconName::Inbox)
                                .size(px(48.0))
                                .text_color(p.accent),
                        )
                        .child(div().text_xl().child("Explore your Unity packages"))
                        .child(
                            div()
                                .text_color(p.muted)
                                .child("Open a package, or drop a .unitypackage file here."),
                        )
                        .child(
                            Button::new("empty-open")
                                .primary()
                                .label(if compact { "Open" } else { "Open package" })
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.model.open_picker();
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element();
        }
        if self.model.rows.is_empty() {
            return body
                .child(
                    div()
                        .p_5()
                        .text_color(p.muted)
                        .child(if self.model.query.is_empty() {
                            "This folder is empty."
                        } else {
                            "No files match this search."
                        }),
                )
                .into_any_element();
        }
        if self.model.grid_view && !compact {
            let count = self.model.rows.len().div_ceil(self.columns);
            body = body.child(
                uniform_list(
                    "file-grid",
                    count,
                    cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                        range
                            .map(|grid_row| {
                                let mut row = div().w_full().h(px(116.0)).flex().gap_1();
                                for col in 0..this.columns {
                                    let index = grid_row * this.columns + col;
                                    row = if index < this.model.rows.len() {
                                        row.child(this.card(index, cx))
                                    } else {
                                        row.child(div().flex_1())
                                    };
                                }
                                row
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(self.grid_scroll.clone())
                .flex_1()
                .min_h_0(),
            );
        } else {
            body = body
                .child(
                    div()
                        .h(px(32.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_3()
                        .px_2()
                        .text_xs()
                        .text_color(p.muted)
                        .child(
                            Button::new("name-sort").ghost().label("Name").on_click(
                                cx.listener(|this, _, window, cx| this.sort(0, window, cx)),
                            ),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("type-sort")
                                .ghost()
                                .label("Type")
                                .w(px(65.0))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.sort(1, window, cx)),
                                ),
                        )
                        .child(
                            Button::new("size-sort")
                                .ghost()
                                .label("Size")
                                .w(px(85.0))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.sort(2, window, cx)),
                                ),
                        ),
                )
                .child(
                    uniform_list(
                        "file-list",
                        self.model.rows.len(),
                        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                            range
                                .map(|index| this.file_row(index, cx))
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(self.list_scroll.clone())
                    .flex_1()
                    .min_h_0(),
                );
        }
        body.into_any_element()
    }
    pub(super) fn inspector(
        &mut self,
        compact: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = design::palette_for(self.variant());
        let active = self.model.active.clone();
        let name = active
            .as_deref()
            .map(|a| a.rsplit('/').next().unwrap_or("").to_owned())
            .unwrap_or_else(|| "No selection".into());
        let folder_path = active
            .as_deref()
            .map(|a| parent(a).to_owned())
            .unwrap_or_default();
        let is_sel = active
            .as_ref()
            .is_some_and(|a| self.model.selected.contains(a));
        let ext = active
            .as_deref()
            .and_then(|a| self.model.asset_ids.get(a))
            .and_then(|&i| {
                self.model
                    .package
                    .as_ref()
                    .map(|pk| pk.assets[i].extension())
            })
            .unwrap_or_default();
        let header = div()
            .h(px(30.0))
            .flex_shrink_0()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .bg(p.pane_header)
            .border_b_1()
            .border_color(p.divider)
            .child(self.icon(&ext, false, 16.0, p))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_ellipsis()
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(p.muted)
                            .text_ellipsis()
                            .child(folder_path),
                    ),
            )
            .when(is_sel, |el| {
                el.child(
                    div()
                        .h(px(18.0))
                        .px_2()
                        .flex()
                        .items_center()
                        .rounded_full()
                        .text_size(px(10.0))
                        .bg(p.selection)
                        .text_color(gpui::white())
                        .child("Selected"),
                )
            });
        let outer = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.panel)
            .border_l_1()
            .border_color(p.divider)
            .child(header);
        let mut pane = div()
            .id("inspector-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        let Some(path) = active else {
            return outer
                .child(
                    div()
                        .p_3()
                        .text_color(p.muted)
                        .child("Select a file to preview it."),
                )
                .child(self.inspector_footer(cx))
                .into_any_element();
        };
        let asset = self.model.package.as_ref().and_then(|pk| {
            self.model
                .asset_ids
                .get(&path)
                .map(|&i| pk.assets[i].clone())
        });
        // preview header
        if let Some(asset) = &asset {
            let guid = asset.guid.clone();
            let dims = if self.image.is_some() {
                format!("{}×{} · ", self.image_size[0], self.image_size[1])
            } else {
                String::new()
            };
            let thumb = match self
                .image
                .as_ref()
                .filter(|_| self.prefs.preview_diff.show_previews)
            {
                Some(image) => img(image.clone())
                    .size(px(64.0))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
                None => self.icon(&asset.extension(), false, 40.0, p),
            };
            let extract_path = path.clone();
            pane = pane.child(
                div()
                    .flex_shrink_0()
                    .p_2()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .size(px(64.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(p.field)
                            .border_1()
                            .border_color(p.divider)
                            .child(thumb),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_size(px(11.0)).text_color(p.muted).child(format!(
                                "{dims}{} · {}",
                                asset.extension(),
                                format_size(asset.size())
                            )))
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(ubtn("extract-file", "Extract File…", p).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            this.model.extract_paths_picker(
                                                std::collections::BTreeSet::from([
                                                    extract_path.clone()
                                                ]),
                                            );
                                            cx.notify();
                                        }),
                                    ))
                                    .child(ubtn("copy-guid", "Copy GUID", p).on_click(
                                        cx.listener(move |_, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                guid.clone(),
                                            ));
                                        }),
                                    ))
                                    .child(ubtn("regen-guid", "Regenerate GUID…", p).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.open_regenerate_guids(cx);
                                        }),
                                    )),
                            ),
                    ),
            );
        }
        // foldouts
        let foldout = |id: &'static str, label: &'static str, open: bool, p: design::Palette| {
            div()
                .id(id)
                .h(px(22.0))
                .flex_shrink_0()
                .px_2()
                .flex()
                .items_center()
                .gap_1()
                .bg(p.pane_header)
                .border_t_1()
                .border_color(p.divider)
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .child(
                    Icon::new(if open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .size(px(12.0)),
                )
                .child(label)
        };
        let row = |k: &str, v: String| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(11.0))
                .child(
                    div()
                        .w(px(96.0))
                        .flex_shrink_0()
                        .text_color(p.muted)
                        .child(k.to_owned()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_ellipsis()
                        .overflow_hidden()
                        .child(v),
                )
        };
        let form_row = |k: &str, field: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(11.0))
                .child(
                    div()
                        .w(px(105.0))
                        .flex_shrink_0()
                        .text_color(p.muted)
                        .child(k.to_owned()),
                )
                .child(div().flex_1().min_w_0().child(field))
        };
        let field_btn = |b: Stateful<Div>| {
            b.flex_1()
                .min_w_0()
                .h(px(22.0))
                .bg(p.button)
                .border_color(p.field_border)
                .overflow_hidden()
                .into_any_element()
        };
        let mut folds = div().flex().flex_col().flex_shrink_0();
        folds = folds.child(
            foldout("archive-fold", "Archive Entry", self.model.archive_open, p).on_click(
                cx.listener(|this, _, _, cx| {
                    this.model.archive_open = !this.model.archive_open;
                    cx.notify();
                }),
            ),
        );
        if self.model.archive_open
            && let Some(asset) = &asset
        {
            let mut members = div().flex().gap_1();
            for (label, on, bg) in [
                ("asset", asset.data.is_some(), p.selection),
                ("asset.meta", asset.meta.is_some(), p.selection),
                ("preview.png", asset.preview.is_some(), p.field),
            ] {
                if on {
                    members = members.child(
                        div()
                            .px(px(7.0))
                            .rounded_full()
                            .bg(bg)
                            .text_size(px(10.0))
                            .child(label),
                    );
                }
            }
            folds = folds.child(
                div()
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(row("Pathname", asset.path.clone()))
                    .child(row("GUID", asset.guid.clone()))
                    .child(row("Stored As", format!("{}/asset", asset.guid)))
                    .child(row("Size", format_size(asset.size())))
                    .child(row("Members", String::new()).child(members)),
            );
        }
        folds = folds.child(
            foldout(
                "settings-fold",
                "Extract Settings",
                self.model.settings_open,
                p,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.settings_open = !this.model.settings_open;
                cx.notify();
            })),
        );
        if self.model.settings_open {
            let o = self.model.extraction.clone().unwrap_or_default();
            let check = |id: &'static str, label: &'static str, on: bool| {
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .child(
                        div()
                            .size(px(13.0))
                            .rounded(px(2.0))
                            .border_1()
                            .border_color(p.field_border)
                            .bg(if on { p.accent } else { p.field })
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(on, |el| {
                                el.child(
                                    Icon::new(IconName::Check)
                                        .size(px(11.0))
                                        .text_color(gpui::white()),
                                )
                            }),
                    )
                    .child(label)
            };
            let toggle = |f: fn(&mut crate::package::ExtractOptions)| {
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let mut o = this.model.extraction.clone().unwrap_or_default();
                    f(&mut o);
                    this.model.include_meta = o.include_meta;
                    this.prefs.extraction = o.clone();
                    let _ = this.prefs.save();
                    this.model.extraction = Some(o);
                    cx.notify();
                })
            };
            let dest = self.destination_label();
            let dest_btn = field_btn(
                ubtn("destination", &format!("{dest} · Browse…"), p)
                    .on_click(cx.listener(|this, _, _, cx| this.pick_path(2, cx))),
            );
            folds = folds.child(
                div()
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(form_row(
                        "Extract As",
                        field_btn(ubtn("ins-as", "Unity project files", p)),
                    ))
                    .child(form_row("Destination", dest_btn))
                    .child(form_row(
                        "Folder Layout",
                        field_btn(
                            ubtn("ins-layout", modals::layout_label(o.layout), p)
                                .on_click(toggle(modals::cycle_layout)),
                        ),
                    ))
                    .child(form_row(
                        "If a File Exists",
                        field_btn(
                            ubtn("ins-conflict", modals::conflict_label(o.conflict), p)
                                .on_click(toggle(modals::cycle_conflict)),
                        ),
                    ))
                    .child(
                        check("c-smart", "Smart folder (package name)", o.smart_folder)
                            .on_click(toggle(|o| o.smart_folder = !o.smart_folder)),
                    )
                    .child(
                        check("c-meta", "Write .meta files next to assets", o.include_meta)
                            .on_click(toggle(|o| o.include_meta = !o.include_meta)),
                    )
                    .child(
                        check(
                            "c-tilde",
                            "Include folders ending in ~ (Samples~)",
                            o.include_tilde_folders,
                        )
                        .on_click(toggle(|o| {
                            o.include_tilde_folders = !o.include_tilde_folders
                        })),
                    )
                    .child(
                        check(
                            "c-prev",
                            "Also extract preview.png thumbnails",
                            o.extract_preview_png,
                        )
                        .on_click(toggle(|o| o.extract_preview_png = !o.extract_preview_png)),
                    )
                    .child(
                        check(
                            "c-reveal",
                            "Reveal folder in Explorer when done",
                            o.reveal_when_done,
                        )
                        .on_click(toggle(|o| o.reveal_when_done = !o.reveal_when_done)),
                    ),
            );
        }
        // preview / metadata foldout (collapsed by default for images)
        let preview_open = self.preview_fold.unwrap_or(self.image.is_none());
        folds = folds.child(
            foldout("preview-fold", "Preview / Metadata", preview_open, p).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.preview_fold = Some(!preview_open);
                    cx.notify();
                },
            )),
        );
        if preview_open {
            folds = folds.child(div().min_h(px(80.0)).h(px(230.0)).flex_shrink_0().child(
                if self.prefs.preview_diff.show_previews {
                    self.inspector_preview(compact, window, cx)
                } else {
                    div()
                        .p_2()
                        .child("Previews disabled in Preferences")
                        .into_any_element()
                },
            ));
        }
        outer
            .child(pane.child(folds))
            .child(self.inspector_footer(cx))
            .into_any_element()
    }

    fn inspector_footer(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let count = self.model.selected.len();
        let size = self.selection_bytes;
        let none = self.model.package.is_none();
        let off = none || self.model.busy.is_some() || self.model.destination_dialog;
        let lrow = |k: &'static str, v: AnyElement| {
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .w(px(84.0))
                        .flex_shrink_0()
                        .text_color(p.muted)
                        .child(k),
                )
                .child(div().flex_1().min_w_0().overflow_hidden().child(v))
        };
        div()
            .flex_shrink_0()
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .bg(p.panel)
            .border_t_1()
            .border_color(p.divider)
            .text_size(px(11.0))
            .child(lrow(
                "Selected",
                div()
                    .child(format!("{count} · {}", format_size(size)))
                    .into_any_element(),
            ))
            .child(lrow(
                "Destination",
                div()
                    .text_ellipsis()
                    .overflow_hidden()
                    .child(self.destination_label())
                    .into_any_element(),
            ))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(disabled_el(
                        ubtn("extract-all", "Extract All…", p).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.model
                                    .extract_paths_picker(std::collections::BTreeSet::from([
                                        String::new(),
                                    ]));
                                cx.notify();
                            },
                        )),
                        off,
                    ))
                    .child(disabled_el(
                        ubtn("extract-here-inspector", "Extract Here", p).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.model.extract_here();
                                cx.notify();
                            },
                        )),
                        off,
                    ))
                    .child(disabled_el(
                        div()
                            .id("extract-sel")
                            .h(px(22.0))
                            .px_2()
                            .flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .gap_1()
                            .rounded(px(3.0))
                            .border_1()
                            .border_color(p.accent)
                            .bg(p.accent)
                            .text_size(px(12.0))
                            .text_color(gpui::white())
                            .cursor_pointer()
                            .hover(|el| el.bg(p.accent_hover))
                            .child(format!(
                                "Extract Selected ({count}) · {}",
                                format_size(size)
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.model.selected.is_empty() {
                                    this.model.extract_picker();
                                    cx.notify();
                                }
                            })),
                        off || count == 0,
                    )),
            )
            .into_any_element()
    }
    fn inspector_preview(
        &mut self,
        compact: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = design::palette_for(self.variant());
        let mut pane = div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_1()
            .p_2();
        let Some(path) = self.model.active.clone() else {
            return pane
                .child(
                    div()
                        .text_color(p.muted)
                        .child("Select a file to preview it."),
                )
                .into_any_element();
        };
        let tab = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .when(compact, |el| {
                el.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_ellipsis()
                        .text_xs()
                        .child(path.rsplit('/').next().unwrap_or("").to_owned()),
                )
            })
            .child(
                Button::new("preview-tab")
                    .ghost()
                    .label("Preview")
                    .selected(!self.model.metadata_tab)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.metadata_tab = false;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("meta-tab")
                    .ghost()
                    .label("Metadata")
                    .selected(self.model.metadata_tab)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.metadata_tab = true;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("copy-preview")
                    .ghost()
                    .icon(IconName::Copy)
                    .tooltip("Copy preview text")
                    .on_click(cx.listener(|this, _, _, cx| {
                        let text = if this.model.metadata_tab {
                            this.metadata.read(cx).value()
                        } else {
                            this.text.read(cx).value()
                        };
                        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                    })),
            );
        pane = pane
            .child(tab)
            .child(div().h(px(1.0)).flex_shrink_0().bg(p.line));
        if self.model.preview_cancel.is_some() {
            return pane.child("Loading preview…").into_any_element();
        }
        if self.model.metadata_tab {
            return pane
                .child(
                    div().flex_1().min_h_0().child(
                        Input::new(&self.metadata)
                            .h_full()
                            .appearance(false)
                            .disabled(true),
                    ),
                )
                .into_any_element();
        }
        if let Some(preview) = &self.model.preview {
            for note in &preview.notes {
                pane = pane.child(div().text_xs().text_color(p.muted).child(note.clone()));
            }
        }
        if let Some(image) = self.image.clone() {
            pane =
                pane.child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("fit")
                                .ghost()
                                .label("Fit")
                                .selected(self.model.zoom.is_none())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.model.zoom = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("full")
                                .ghost()
                                .label("100%")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.model.zoom = Some(1.0);
                                    cx.notify();
                                })),
                        )
                        .child(Button::new("minus").ghost().icon(IconName::Minus).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.model.zoom =
                                    Some((this.model.zoom.unwrap_or(1.0) / 1.5).max(0.05));
                                cx.notify();
                            }),
                        ))
                        .child(Button::new("plus").ghost().icon(IconName::Plus).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.model.zoom =
                                    Some((this.model.zoom.unwrap_or(1.0) * 1.5).min(16.0));
                                cx.notify();
                            }),
                        )),
                );
            let scale = self.model.zoom.unwrap_or_else(|| {
                let width = if compact {
                    f32::from(window.viewport_size().width) - 260.0
                } else {
                    self.wide_panels
                        .read(cx)
                        .sizes()
                        .get(1)
                        .map(|v| f32::from(*v))
                        .unwrap_or(340.0)
                        - 40.0
                };
                let height = if compact {
                    65.0
                } else {
                    f32::from(window.viewport_size().height) - 350.0
                };
                (width / self.image_size[0] as f32)
                    .min(height / self.image_size[1] as f32)
                    .clamp(0.01, 1.0)
            });
            pane = pane.child(
                div()
                    .id("image-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_scroll()
                    .child(
                        img(image)
                            .w(px(self.image_size[0] as f32 * scale))
                            .h(px(self.image_size[1] as f32 * scale))
                            .object_fit(ObjectFit::Contain),
                    ),
            );
        } else {
            pane = pane.child(
                div().flex_1().min_h_0().font_family("Consolas").child(
                    Input::new(&self.text)
                        .h_full()
                        .appearance(false)
                        .disabled(true),
                ),
            );
        }
        pane.into_any_element()
    }
    /// 22px status bar.
    pub(super) fn footer(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let mut bar = div()
            .h(px(22.0))
            .flex_shrink_0()
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .bg(p.tabbar)
            .text_size(px(11.0))
            .text_color(p.muted);
        if let Some(busy) = &self.model.busy {
            return bar
                .child(div().flex_1().text_ellipsis().child(busy.label.clone()))
                .child(
                    div()
                        .id("cancel")
                        .cursor_pointer()
                        .text_color(p.text)
                        .child("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.model.pack.is_some() {
                                this.model.cancel_pack();
                            } else if let Some(busy) = &this.model.busy {
                                busy.cancel.store(true, Ordering::Relaxed);
                            }
                            cx.notify();
                        })),
                )
                .into_any_element();
        }
        if let Some(package) = &self.model.package {
            let packed = package.packed_bytes;
            let unpacked = package.file_bytes;
            let sel_size = self.selection_bytes;
            bar = bar
                .child(format!(
                    "{} entries · {} packed · {} unpacked",
                    package.file_count,
                    format_size(packed),
                    format_size(unpacked)
                ))
                .child(div().w(px(1.0)).h(px(12.0)).bg(p.divider))
                .child(format!(
                    "{} selected · {}",
                    self.model.selected.len(),
                    format_size(sel_size)
                ))
                .child(div().flex_1().text_ellipsis())
                .child(
                    div()
                        .text_ellipsis()
                        .overflow_hidden()
                        .child(package.source.display().to_string()),
                );
        } else {
            bar = bar.child(
                div()
                    .flex_1()
                    .text_ellipsis()
                    .child(self.model.status.clone()),
            );
        }
        bar.into_any_element()
    }
    pub(super) fn overlays(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let mut layer = div().absolute().inset_0();
        if self.options {
            layer = layer.child(
                div()
                    .id("options-menu")
                    .absolute()
                    .right_4()
                    .top(px(150.0))
                    .w(px(240.0))
                    .p_3()
                    .rounded_lg()
                    .bg(p.sidebar)
                    .border_1()
                    .border_color(p.line)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        Button::new("meta-option")
                            .ghost()
                            .label(if self.model.include_meta {
                                "Include .meta files: On"
                            } else {
                                "Include .meta files: Off"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.include_meta = !this.model.include_meta;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("theme-option")
                            .ghost()
                            .label(if self.dark {
                                "Use light theme"
                            } else {
                                "Use dark theme"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.dark = !this.dark;
                                design::theme(this.variant(), Some(window), cx);
                                this.options = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("clear-search")
                            .ghost()
                            .label("Clear search")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.model.query.clear();
                                this.model.rows_dirty = true;
                                this.options = false;
                                this.refresh(window, cx);
                            })),
                    )
                    .child(
                        Button::new("close-package")
                            .ghost()
                            .label("Close package")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.model.close();
                                this.options = false;
                                this.refresh(window, cx);
                            })),
                    )
                    .child(
                        Button::new("close-options")
                            .ghost()
                            .label("Close menu")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.options = false;
                                cx.notify();
                            })),
                    ),
            );
        }
        if let Some(notice) = &self.model.notice {
            let notice = notice.clone();
            layer = layer.child(
                div()
                    .id("notice-banner")
                    .absolute()
                    .right_4()
                    .bottom(px(32.0))
                    .w(px(360.0))
                    .px_4()
                    .py_3()
                    .bg(p.sidebar)
                    .border_1()
                    .border_color(p.line)
                    .rounded_lg()
                    .shadow_lg()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().flex_1().text_ellipsis().child(notice))
                    .child(
                        div()
                            .id("dismiss-notice")
                            .px_2()
                            .cursor_pointer()
                            .text_color(p.text)
                            .child("Dismiss")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.notice = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        if let Some(error) = &self.model.error {
            let error = error.clone();
            layer = layer.child(
                div()
                    .id("result-dialog")
                    .absolute()
                    .left(px(32.0))
                    .top(px(72.0))
                    .w(px(460.0))
                    .max_h(px(400.0))
                    .p_5()
                    .bg(p.sidebar)
                    .border_1()
                    .border_color(p.line)
                    .rounded_lg()
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_lg().child("Operation failed"))
                    .child(
                        div()
                            .id("report-scroll")
                            .overflow_y_scroll()
                            .child(div().mb_2().child(error)),
                    )
                    .child(
                        Button::new("dismiss-result")
                            .ghost()
                            .label("Close")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.error = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        layer.into_any_element()
    }

    pub(super) fn sync_settings(&mut self) {
        self.model.include_meta = self.prefs.extraction.include_meta;
        self.model.extraction = Some(self.prefs.extraction.clone());
        self.model.destination = self.prefs.general.last_directory.clone();
    }
    pub(super) fn update_prefs(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut crate::preferences::AppPreferences),
    ) {
        f(&mut self.prefs);
        self.sync_settings();
        if self.original_prefs.is_none()
            && let Err(err) = self.prefs.save()
        {
            self.model.status = format!("Could not save preferences: {err}");
        }
        cx.notify();
    }

    pub(super) fn modal_overlay(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let column = match self.active_modal.clone().unwrap() {
            modals::ActiveModal::Preferences(tab) => {
                self.original_prefs
                    .get_or_insert_with(|| self.prefs.clone());
                self.preferences_modal(tab, cx)
            }
            modals::ActiveModal::RegenerateGuids => self.regenerate_modal(cx),
            modal => self.setup_modal(modal, cx),
        };
        div()
            .id("modal-scrim")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .bg(gpui::black().opacity(0.55))
            .flex()
            .items_center()
            .justify_center()
            .child(column)
            .into_any_element()
    }

    pub(super) fn extraction_modal_overlay(&mut self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("extraction-modal-scrim")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .bg(gpui::black().opacity(0.55))
            .flex()
            .items_center()
            .justify_center()
            .child(self.extraction_modal(cx))
            .into_any_element()
    }

    pub(super) fn pack_modal_overlay(&mut self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("pack-modal-scrim")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .bg(gpui::black().opacity(0.55))
            .flex()
            .items_center()
            .justify_center()
            .child(self.pack_modal(cx))
            .into_any_element()
    }
}
