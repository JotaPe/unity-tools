use super::views::ubtn;
use super::*;
use crate::guid::{GuidScope, RegenerateOptions};
use crate::package::{ConflictPolicy, ExtractActivityStatus, ExtractOptions, FolderLayout};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreferencesTab {
    General,
    Extraction,
    Preview,
    Shortcuts,
    About,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActiveModal {
    Preferences(PreferencesTab),
    PackFolder,
    RecentPackages,
    FirstRunSetup,
    RegenerateGuids,
}

pub(super) fn layout_label(v: FolderLayout) -> &'static str {
    match v {
        FolderLayout::KeepAssets => "Keep Assets/",
        FolderLayout::StripAssets => "Strip Assets/",
        FolderLayout::Flatten => "Flatten",
    }
}
pub(super) fn cycle_layout(o: &mut ExtractOptions) {
    use FolderLayout::*;
    o.layout = match o.layout {
        KeepAssets => StripAssets,
        StripAssets => Flatten,
        Flatten => KeepAssets,
    };
}
pub(super) fn conflict_label(v: ConflictPolicy) -> &'static str {
    match v {
        ConflictPolicy::Skip => "Skip",
        ConflictPolicy::RenameWithSuffix => "Rename",
        ConflictPolicy::Overwrite => "Overwrite",
    }
}
pub(super) fn cycle_conflict(o: &mut ExtractOptions) {
    use ConflictPolicy::*;
    o.conflict = match o.conflict {
        Skip => RenameWithSuffix,
        RenameWithSuffix => Overwrite,
        Overwrite => Skip,
    };
}

impl Explorer {
    /// Opens the Regenerate GUIDs dialog for the open package.
    pub(super) fn open_regenerate_guids(&mut self, cx: &mut Context<Self>) {
        let Some(output) = self
            .model
            .package
            .as_ref()
            .map(|pk| crate::guid::default_output_path(&pk.source))
        else {
            return;
        };
        self.regen_scope = if self.model.selected.is_empty() {
            GuidScope::All
        } else {
            GuidScope::Selected
        };
        self.regen_rewrite_refs = true;
        self.regen_sync_folders = true;
        self.regen_output = Some(output);
        self.refresh_regen_plan();
        self.active_modal = Some(ActiveModal::RegenerateGuids);
        cx.notify();
    }
    /// Recomputes the GUID mapping preview from the current dialog options.
    pub(super) fn refresh_regen_plan(&mut self) {
        let scope = self.regen_scope_value();
        let Some(package) = self.model.package.clone() else {
            self.regen_plan = None;
            return;
        };
        match crate::guid::plan_regeneration(
            &package,
            &self.model.selected,
            scope,
            self.regen_rewrite_refs,
            self.regen_sync_folders,
        ) {
            Ok(plan) => self.regen_plan = Some(plan),
            Err(err) => {
                self.regen_plan = None;
                self.model.error = Some(format!("{err:#}"));
            }
        }
    }
    fn regen_scope_value(&self) -> GuidScope {
        if matches!(self.regen_scope, GuidScope::Selected) {
            GuidScope::Selected
        } else {
            GuidScope::All
        }
    }
    pub(super) fn pick_regen_output(&self, cx: &mut Context<Self>) {
        let name = self
            .regen_output
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Regenerated.unitypackage".into());
        let modal = self.active_modal.clone();
        cx.spawn(async move |this, cx| {
            let file = rfd::AsyncFileDialog::new()
                .add_filter("Unity Package", &["unitypackage"])
                .set_file_name(name)
                .save_file()
                .await;
            if let Some(file) = file {
                let path = file.path().to_owned();
                let _ = this.update(cx, |this, cx| {
                    if this.active_modal != modal {
                        return;
                    }
                    this.regen_output = Some(path);
                    cx.notify();
                });
            }
        })
        .detach();
    }
    pub(super) fn destination_label(&self) -> String {
        self.prefs
            .general
            .last_directory
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Ask each time".into())
    }
    pub(super) fn pick_path(&self, kind: u8, cx: &mut Context<Self>) {
        let modal = self.active_modal.clone();
        cx.spawn(async move |this, cx| {
            let dialog = rfd::AsyncFileDialog::new();
            let file = if kind == 1 {
                dialog
                    .add_filter("Unity package", &["unitypackage"])
                    .save_file()
                    .await
            } else {
                dialog.pick_folder().await
            };
            if let Some(file) = file {
                let path = file.path().to_owned();
                let _ = this.update(cx, |this, cx| {
                    if this.active_modal != modal {
                        return;
                    }
                    match kind {
                        0 => {
                            this.pack_output = path.file_name().map(|n| {
                                path.with_file_name(format!("{}.unitypackage", n.to_string_lossy()))
                            });
                            this.pack_source = Some(path);
                        }
                        1 => this.pack_output = Some(path),
                        _ => this.update_prefs(cx, |p| p.general.last_directory = Some(path)),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
    pub(super) fn destination_field(&self, cx: &Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        ubtn(
            "destination",
            &format!("{} · Browse…", self.destination_label()),
            p,
        )
        .w_full()
        .overflow_hidden()
        .on_click(cx.listener(|this, _, _, cx| this.pick_path(2, cx)))
        .into_any_element()
    }

    /// Shared modal chrome: 34px header with icon, title and `×`.
    fn modal_shell(
        &self,
        title: &'static str,
        icon: IconName,
        w: f32,
        h: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = design::palette_for(self.variant());
        div()
            .w(px(w))
            .h(px(h))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .bg(p.panel)
            .text_color(p.ink)
            .text_size(px(12.0))
            .border_1()
            .border_color(p.divider)
            .rounded_md()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .h(px(34.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .bg(p.tabbar)
                    .text_size(px(14.0))
                    .text_color(p.ink_strong)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Icon::new(icon).size(px(14.0)))
                    .child(div().flex_1().child(title))
                    .child(
                        div()
                            .id("modal-close")
                            .px_2()
                            .cursor_pointer()
                            .child("×")
                            .on_click(cx.listener(|this, _, w, cx| this.close_modal(w, cx))),
                    ),
            )
    }

    pub(super) fn preferences_modal(
        &mut self,
        tab: PreferencesTab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::preferences::ThemeMode;
        use PreferencesTab as T;
        let p = design::palette_for(self.variant());
        let e = self.prefs.extraction.clone();
        let mut nav = div()
            .w(px(190.0))
            .flex_shrink_0()
            .h_full()
            .bg(p.pane_nav)
            .border_r_1()
            .border_color(p.divider)
            .py(px(6.0))
            .flex()
            .flex_col();
        for (i, (item, name)) in [
            (T::General, "General"),
            (T::Extraction, "Extraction"),
            (T::Preview, "Preview"),
            (T::Shortcuts, "Shortcuts"),
            (T::About, "About"),
        ]
        .into_iter()
        .enumerate()
        {
            let on = tab == item;
            nav = nav.child(
                div()
                    .id(("pref-tab", i))
                    .px_3()
                    .h(px(28.0))
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .bg(if on { p.selection } else { p.pane_nav })
                    .text_color(if on { p.ink_strong } else { p.ink })
                    .when(!on, |el| el.hover(|el| el.bg(p.hover)))
                    .child(name)
                    .when(item == T::Shortcuts, |el| {
                        el.child(
                            div()
                                .text_color(p.ink_muted)
                                .child(SHORTCUTS.len().to_string()),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_modal = Some(ActiveModal::Preferences(item));
                        cx.notify();
                    })),
            );
        }
        let mut pane = div()
            .id("pref-content")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .bg(p.window)
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink_strong)
                    .child(match tab {
                        T::General => "General",
                        T::Extraction => "Extraction",
                        T::Preview => "Preview",
                        T::Shortcuts => "Shortcuts",
                        T::About => "About",
                    }),
            );
        let pref_check =
            |id: &'static str, label: &'static str, on: bool| checkbox(id, label, on, p);
        pane = match tab {
            T::General => {
                let mut modes = div().flex().gap_2();
                for (i, (mode, name)) in [
                    (ThemeMode::UnityDarkClassic, "Unity Dark Classic"),
                    (ThemeMode::AppUiDark, "App UI Dark"),
                ]
                .into_iter()
                .enumerate()
                {
                    let on = self.prefs.general.theme == mode;
                    modes = modes.child(
                        ubtn(SharedString::from(format!("theme-{i}")), name, p)
                            .when(on, |el| el.bg(p.selection).border_color(p.accent))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.dark = true;
                                this.update_prefs(cx, |p| p.general.theme = mode);
                                design::theme(this.variant(), Some(window), cx);
                            })),
                    );
                }
                pane.child(section("Appearance & window", p))
                    .child(form_row("Theme", modes.into_any_element(), p))
                    .child(section("Default destination", p))
                    .child(form_row("Folder", self.destination_field(cx), p))
            }
            T::Extraction => pane
                .child(section("Destination & layout", p))
                .child(form_row("Destination", self.destination_field(cx), p))
                .child(form_row(
                    "Folder Layout",
                    ubtn("pref-layout", layout_label(e.layout), p)
                        .w_full()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_prefs(cx, |p| cycle_layout(&mut p.extraction))
                        }))
                        .into_any_element(),
                    p,
                ))
                .child(form_row(
                    "If a File Exists",
                    ubtn("pref-conflict", conflict_label(e.conflict), p)
                        .w_full()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_prefs(cx, |p| cycle_conflict(&mut p.extraction))
                        }))
                        .into_any_element(),
                    p,
                ))
                .child(
                    pref_check("p-smart", "Smart folder (package name)", e.smart_folder).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.update_prefs(cx, |p| {
                                p.extraction.smart_folder = !p.extraction.smart_folder
                            })
                        }),
                    ),
                )
                .child(section("Archive entries", p))
                .child(
                    pref_check("p-meta", "Write .meta files next to assets", e.include_meta)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_prefs(cx, |p| {
                                p.extraction.include_meta = !p.extraction.include_meta
                            })
                        })),
                )
                .child(
                    pref_check(
                        "p-tilde",
                        "Include folders ending in ~ (Samples~)",
                        e.include_tilde_folders,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_prefs(cx, |p| {
                            p.extraction.include_tilde_folders =
                                !p.extraction.include_tilde_folders
                        })
                    })),
                )
                .child(
                    pref_check(
                        "p-prev",
                        "Also extract preview.png thumbnails",
                        e.extract_preview_png,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_prefs(cx, |p| {
                            p.extraction.extract_preview_png = !p.extraction.extract_preview_png
                        })
                    })),
                )
                .child(
                    pref_check(
                        "p-reveal",
                        "Reveal folder in Explorer when done",
                        e.reveal_when_done,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_prefs(cx, |p| {
                            p.extraction.reveal_when_done = !p.extraction.reveal_when_done
                        })
                    })),
                ),
            T::Preview => pane
                .child(section("Asset previews", p))
                .child(
                    pref_check(
                        "p-show",
                        "Show previews",
                        self.prefs.preview_diff.show_previews,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_prefs(cx, |p| {
                            p.preview_diff.show_previews = !p.preview_diff.show_previews
                        })
                    })),
                )
                .child(note(
                    "Text, images and metadata are decoded from the archive in memory; nothing is written to disk.",
                    p,
                )),
            T::Shortcuts => {
                let mut table = div().border_1().border_color(p.divider).flex().flex_col().child(
                    div()
                        .h(px(24.0))
                        .px_3()
                        .flex()
                        .items_center()
                        .bg(p.tabbar)
                        .border_b_1()
                        .border_color(p.divider)
                        .text_size(px(11.0))
                        .text_color(p.ink_muted)
                        .child(div().flex_1().child("COMMAND"))
                        .child(div().w(px(90.0)).child("SCOPE"))
                        .child(div().w(px(170.0)).child("BINDING")),
                );
                for (command, scope, binding) in SHORTCUTS {
                    let mut keys = div().w(px(170.0)).flex().gap_1();
                    for key in binding.split('+') {
                        keys = keys.child(
                            div()
                                .px(px(5.0))
                                .bg(p.field)
                                .border_1()
                                .border_color(p.divider)
                                .rounded(px(3.0))
                                .text_size(px(11.0))
                                .child(key.to_owned()),
                        );
                    }
                    table = table.child(
                        div()
                            .h(px(26.0))
                            .px_3()
                            .flex()
                            .items_center()
                            .border_b_1()
                            .border_color(p.divider)
                            .child(div().flex_1().child(command))
                            .child(div().w(px(90.0)).text_color(p.ink_muted).child(scope))
                            .child(keys),
                    );
                }
                pane.child(table)
                    .child(note("Shortcuts apply when the main window has focus.", p))
            }
            T::About => {
                let version = env!("CARGO_PKG_VERSION");
                let settings = crate::preferences::AppPreferences::config_path()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let btn = |label: &'static str| ubtn(label, label, p).opacity(0.65);
                pane.child(
                    div()
                        .bg(p.hover)
                        .border_1()
                        .border_color(p.divider)
                        .rounded(px(4.0))
                        .p_3()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .size(px(44.0))
                                        .bg(p.selection)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(Icon::new(IconName::Inbox).size(px(22.0))),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(18.0))
                                        .child("Package Explorer"),
                                )
                                .child(pill(format!("v{version}"), p.accent))
                                .child(pill("Up to date".into(), p.success)),
                        )
                        .child("Inspect and extract .unitypackage files outside Unity.")
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(btn("Check for Updates"))
                                .child(btn("Release Notes"))
                                .child(btn("Open Log Folder")),
                        ),
                )
                .child(
                    div()
                        .border_1()
                        .border_color(p.divider)
                        .px_3()
                        .child(section("Build & runtime", p))
                        .child(kv_row("Version", version.to_owned(), p))
                        .child(kv_row("Shared Core", "unity-ui".into(), p))
                        .child(kv_row("Archive Format", ".unitypackage (tar.gz)".into(), p))
                        .child(kv_row("Settings File", settings, p)),
                )
                .child(note("Package contents are never modified by browsing.", p))
            }
        };
        self.modal_shell(
            "Preferences — Package Explorer",
            IconName::Settings,
            760.0,
            540.0,
            cx,
        )
        .child(div().flex().flex_1().min_h_0().child(nav).child(pane))
        .child(
            footer(p)
                .child(ghost("reset", "Reset to Defaults", p).on_click(cx.listener(
                    |this, _, window, cx| {
                        let recent = std::mem::take(&mut this.prefs.recent_packages);
                        this.update_prefs(cx, |prefs| {
                            *prefs = crate::preferences::AppPreferences {
                                recent_packages: recent,
                                ..Default::default()
                            }
                        });
                        design::theme(this.variant(), Some(window), cx);
                    },
                )))
                .child(div().flex_1())
                .child(
                    ubtn("pref-cancel", "Cancel", p)
                        .on_click(cx.listener(|this, _, window, cx| this.close_modal(window, cx))),
                )
                .child(primary("pref-apply", "Apply", p).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.original_prefs = None;
                        this.update_prefs(cx, |_| {});
                        this.close_modal(window, cx);
                    },
                ))),
        )
        .into_any_element()
    }

    pub(super) fn setup_modal(&mut self, modal: ActiveModal, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let mut body = div()
            .id("dialog-body")
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_h_0()
            .bg(p.window)
            .overflow_y_scroll();
        let mut foot = footer(p);
        let cancel = |text: &'static str| {
            ubtn("dialog-close", text, p)
                .on_click(cx.listener(|this, _, w, cx| this.close_modal(w, cx)))
        };
        let (title, icon, w, h) = match modal {
            ActiveModal::PackFolder => {
                let mut io = bordered(p).child(section("Source & output", p));
                for (i, label, path) in [
                    (0usize, "Source Folder", &self.pack_source),
                    (1, "Output Package", &self.pack_output),
                ] {
                    io = io.child(form_row(
                        label,
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(22.0))
                                    .px_2()
                                    .flex()
                                    .items_center()
                                    .bg(p.field)
                                    .border_1()
                                    .border_color(p.divider)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(
                                        path.as_ref()
                                            .map(|p| p.display().to_string())
                                            .unwrap_or_else(|| "Not selected".into()),
                                    ),
                            )
                            .child(ubtn(("browse", i), "Browse…", p).on_click(
                                cx.listener(move |this, _, _, cx| this.pick_path(i as u8, cx)),
                            ))
                            .into_any_element(),
                        p,
                    ));
                }
                let mut opts = bordered(p).child(section("Packaging options", p));
                for (i, label, on) in [
                    (0usize, "Include .meta files", self.pack_meta),
                    (1, "Include folders ending in ~ (Samples~)", self.pack_tilde),
                ] {
                    opts = opts.child(checkbox(("pack-option", i), label, on, p).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if i == 0 {
                                this.pack_meta = !this.pack_meta
                            } else {
                                this.pack_tilde = !this.pack_tilde
                            }
                            cx.notify();
                        }),
                    ));
                }
                body = body.child(io).child(opts).child(note(
                    "Source files are read-only — packing writes a new .unitypackage without modifying files in the source folder.",
                    p,
                ));
                let ready = self.pack_source.is_some() && self.pack_output.is_some();
                foot = foot.child(div().flex_1()).child(cancel("Cancel")).child(
                    primary("pack-now", "Pack Folder", p)
                        .when(!ready, |el| el.opacity(0.45).cursor_default())
                        .on_click(cx.listener(|this, _, w, cx| {
                            if let (Some(source), Some(output)) =
                                (this.pack_source.clone(), this.pack_output.clone())
                            {
                                let meta = this.pack_meta;
                                let tilde = this.pack_tilde;
                                this.model.start_pack(source, output, meta, tilde);
                                this.close_modal(w, cx);
                            }
                        })),
                );
                (
                    "Pack Folder into .unitypackage",
                    IconName::Folder,
                    640.,
                    520.,
                )
            }
            ActiveModal::RecentPackages => {
                let mut list = div()
                    .id("recent-list")
                    .max_h(px(250.0))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(p.divider)
                    .bg(p.field);
                if self.prefs.recent_packages.is_empty() {
                    list = list.child(
                        div()
                            .p_3()
                            .text_color(p.ink_muted)
                            .child("No recent packages."),
                    );
                }
                let mut open_target = None;
                for (i, e) in self.prefs.recent_packages.iter().enumerate() {
                    let path = e.path.clone();
                    let missing = !path.exists();
                    let on = self.recent_selected == Some(i);
                    if on && !missing {
                        open_target = Some(path.clone());
                    }
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    list = list.child(
                        div()
                            .id(("recent", i))
                            .px_3()
                            .py_1()
                            .flex()
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .border_b_1()
                            .border_color(p.divider)
                            .bg(if on { p.selection } else { p.field })
                            .when(!on, |el| el.hover(|el| el.bg(p.hover)))
                            .child(Icon::new(IconName::Inbox).size(px(16.0)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.ink_strong)
                                            .text_ellipsis()
                                            .child(name),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(p.ink_muted)
                                            .text_ellipsis()
                                            .child(path.display().to_string()),
                                    ),
                            )
                            .when(missing, |el| {
                                el.child(
                                    div()
                                        .px_2()
                                        .rounded_full()
                                        .bg(p.warning)
                                        .text_color(gpui::black())
                                        .text_size(px(10.0))
                                        .child("Missing"),
                                )
                            })
                            .on_click(cx.listener(move |this, ev: &ClickEvent, w, cx| {
                                this.recent_selected = Some(i);
                                if ev.click_count() == 2 && !missing {
                                    this.model.open(path.clone());
                                    this.close_modal(w, cx);
                                    this.refresh(w, cx);
                                }
                                cx.notify();
                            })),
                    );
                }
                body = body
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_color(p.ink_muted)
                                    .child("Select a package to reopen it."),
                            )
                            .child(ubtn("browse-package", "Browse…", p).on_click(cx.listener(
                                |this, _, w, cx| {
                                    this.close_modal(w, cx);
                                    this.model.open_picker();
                                },
                            ))),
                    )
                    .child(list)
                    .child(note(
                        "Packages that moved or were deleted are flagged Missing and cannot be opened.",
                        p,
                    ));
                foot = foot
                    .child(ghost("clear", "Clear History", p).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.recent_selected = None;
                            this.update_prefs(cx, |p| p.recent_packages.clear())
                        },
                    )))
                    .child(div().flex_1())
                    .child(cancel("Cancel"))
                    .child(
                        primary("open-selected", "Open Selected", p)
                            .when(open_target.is_none(), |el| {
                                el.opacity(0.45).cursor_default()
                            })
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if let Some(path) = open_target.clone() {
                                    this.model.open(path);
                                    this.close_modal(w, cx);
                                    this.refresh(w, cx);
                                }
                            })),
                    );
                ("Recent Packages", IconName::Inbox, 640., 420.)
            }
            ActiveModal::FirstRunSetup => {
                let e = self.prefs.extraction.clone();
                let feature = |icon: IconName, title: &'static str, text: &'static str| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .p_3()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .bg(p.panel)
                        .border_1()
                        .border_color(p.divider)
                        .rounded(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink_strong)
                                .child(Icon::new(icon).size(px(14.0)))
                                .child(title),
                        )
                        .child(div().text_color(p.ink_muted).child(text))
                };
                let mut card = bordered(p).child(section("Extraction & file defaults", p));
                card = card
                    .child(form_row(
                        "Default Extract Folder",
                        self.destination_field(cx),
                        p,
                    ))
                    .child(form_row(
                        "If a File Exists",
                        ubtn("setup-conflict", conflict_label(e.conflict), p)
                            .w_full()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.update_prefs(cx, |p| cycle_conflict(&mut p.extraction))
                            }))
                            .into_any_element(),
                        p,
                    ));
                for (i, (name, on)) in [
                    ("Smart folder (package name)", e.smart_folder),
                    ("Write .meta files next to assets", e.include_meta),
                    (
                        "Include folders ending in ~ (Samples~)",
                        e.include_tilde_folders,
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    card = card.child(checkbox(("setup-option", i), name, on, p).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.update_prefs(cx, |p| {
                                let e = &mut p.extraction;
                                let value = match i {
                                    0 => &mut e.smart_folder,
                                    1 => &mut e.include_meta,
                                    _ => &mut e.include_tilde_folders,
                                };
                                *value = !*value;
                            })
                        }),
                    ));
                }
                body = body
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(p.accent)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("FIRST RUN · STANDALONE DESKTOP UTILITY"),
                    )
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.ink_strong)
                            .child("Inspect and extract .unitypackage files — outside Unity"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(feature(
                                IconName::Eye,
                                "Preview before extracting",
                                "Browse folders and preview text, images and metadata.",
                            ))
                            .child(feature(
                                IconName::Folder,
                                "Extract & repack",
                                "Extract chosen assets, or pack a folder into a package.",
                            )),
                    )
                    .child(card)
                    .child(note(
                        "You can change these defaults any time in Preferences.",
                        p,
                    ));
                let loaded = self.model.package.is_some();
                foot = foot
                    .child(
                        ghost("setup-skip", "Skip for now", p)
                            .on_click(cx.listener(|this, _, w, cx| this.close_modal(w, cx))),
                    )
                    .child(div().flex_1())
                    .child(ubtn("setup-pack", "Pack Folder…", p).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.active_modal = Some(ActiveModal::PackFolder);
                            cx.notify();
                        },
                    )))
                    .child(
                        primary(
                            "setup-start",
                            if loaded {
                                "Start Exploring"
                            } else {
                                "Open Package…"
                            },
                            p,
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.close_modal(w, cx);
                            if !loaded {
                                this.model.open_picker();
                            }
                        })),
                    );
                ("Set up Package Explorer", IconName::Settings, 620., 510.)
            }
            ActiveModal::Preferences(_) | ActiveModal::RegenerateGuids => unreachable!(),
        };
        self.modal_shell(title, icon, w, h, cx)
            .child(body)
            .child(foot)
            .into_any_element()
    }

    /// Regenerate GUIDs dialog: scope and options, mapping preview, progress and result.
    pub(super) fn regenerate_modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let pkg_name = self
            .model
            .package
            .as_ref()
            .and_then(|pk| pk.source.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "this package".into());
        let file_count = self
            .model
            .package
            .as_ref()
            .map_or(0, |pk| pk.assets.iter().filter(|a| !a.is_folder()).count());
        let selected_count = self.model.selected.len();
        let has_selection = selected_count > 0;
        let selected_on = has_selection && matches!(self.regen_scope, GuidScope::Selected);
        let rewrite = self.regen_rewrite_refs;
        let sync = self.regen_sync_folders;
        let output = self.regen_output.clone();
        let busy = self.model.regen_busy;
        let progress = self.model.regen_progress.clone();
        let report = self.model.regen_report.as_ref().map(|r| {
            (
                r.output.clone(),
                r.regenerated,
                r.refs_updated,
                r.total_files,
            )
        });
        let (remapped, total, refs) = self
            .regen_plan
            .as_ref()
            .map_or((0, 0, 0), |pl| (pl.remapped_count, pl.total_files, pl.refs_updated));
        let rows: Vec<(String, String, String, usize)> = self
            .regen_plan
            .as_ref()
            .map(|pl| {
                pl.entries
                    .iter()
                    .map(|e| (e.path.clone(), e.old_guid.clone(), e.new_guid.clone(), e.ref_count))
                    .collect()
            })
            .unwrap_or_default();
        let stat_tile = move |label: &'static str, value: String| {
            div()
                .flex_1()
                .min_w_0()
                .px(px(9.0))
                .py(px(7.0))
                .bg(p.field)
                .border_1()
                .border_color(p.field_border)
                .rounded(px(3.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(div().text_size(px(10.0)).text_color(p.ink_dim).child(label))
                .child(
                    div()
                        .font_family("Consolas")
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink_strong)
                        .child(value),
                )
        };
        let card = move || {
            div()
                .flex_shrink_0()
                .px_3()
                .py(px(10.0))
                .bg(p.panel)
                .border_1()
                .border_color(p.divider)
                .rounded(px(4.0))
                .flex()
                .flex_col()
                .gap_2()
        };
        let mut body = div()
            .id("regen-body")
            .flex_1()
            .min_h_0()
            .px_4()
            .py(px(14.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .bg(p.window)
            .overflow_y_scroll();
        let foot: Div;
        if let Some((out, regenerated, refs_updated, total_files)) = report {
            let open_target = out.clone();
            let reveal_target = out.clone();
            body = body
                .child(
                    card()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.success)
                                .child(Icon::new(IconName::Check).size(px(14.0)))
                                .child("GUIDs Regenerated"),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(stat_tile("REGENERATED", regenerated.to_string()))
                                .child(stat_tile("REFS UPDATED", refs_updated.to_string()))
                                .child(stat_tile("FILES", total_files.to_string())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_size(px(11.0))
                                .child(
                                    div()
                                        .w(px(82.0))
                                        .flex_shrink_0()
                                        .text_color(p.ink_muted)
                                        .child("Output"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family("Consolas")
                                        .text_color(p.ink)
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(out.display().to_string()),
                                ),
                        ),
                )
                .child(note(
                    "The source package was not modified — only the new .unitypackage was written.",
                    p,
                ));
            foot = footer(p)
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.success)
                        .child("Done"),
                )
                .child(div().flex_1())
                .child(ubtn("regen-reveal", "Show in Explorer", p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Err(err) = crate::package::reveal_in_file_manager(&reveal_target) {
                            this.model.error = Some(format!("{err:#}"));
                        }
                        cx.notify();
                    },
                )))
                .child(ubtn("regen-open", "Open Package", p).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.close_modal(window, cx);
                        this.model.open(open_target.clone());
                        this.refresh(window, cx);
                    },
                )))
                .child(primary("regen-close", "Close", p).on_click(cx.listener(
                    |this, _, window, cx| this.close_modal(window, cx),
                )));
        } else if busy {
            let (done, steps, current) = progress.unwrap_or((0, 0, String::new()));
            let ratio = if steps > 0 {
                done as f32 / steps as f32
            } else {
                0.0
            };
            let current = if current.is_empty() {
                "Preparing…".to_owned()
            } else {
                current
            };
            body = body.child(
                card()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.ink_strong)
                            .child(format!("Regenerating GUIDs… ({done}/{steps})")),
                    )
                    .child(
                        div()
                            .h(px(6.0))
                            .w_full()
                            .rounded_full()
                            .bg(p.field)
                            .border_1()
                            .border_color(p.field_border)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(ratio)).bg(p.accent)),
                    )
                    .child(
                        div()
                            .font_family("Consolas")
                            .text_size(px(11.0))
                            .text_color(p.ink_dim)
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(current),
                    ),
            );
            foot = footer(p)
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(p.ink_muted)
                        .child("Writing the new package…"),
                )
                .child(div().flex_1())
                .child(ubtn("regen-cancel", "Cancel", p).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.model.cancel_regenerate_guids();
                        this.refresh_regen_plan();
                        cx.notify();
                    },
                )));
        } else {
            let can_start = remapped > 0 && output.is_some();
            let scope_card = bordered(p)
                .child(section("Scope", p))
                .child(
                    radio_card(
                        "regen-scope-selected",
                        format!("Selected group ({selected_count} files)"),
                        "Regenerate GUIDs only for checked files & folders.".to_owned(),
                        selected_on,
                        has_selection,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.model.selected.is_empty() {
                            this.regen_scope = GuidScope::Selected;
                            this.refresh_regen_plan();
                            cx.notify();
                        }
                    })),
                )
                .child(
                    radio_card(
                        "regen-scope-all",
                        format!("All files in package ({file_count} files)"),
                        format!("Regenerate every GUID in {pkg_name} as a fresh copy."),
                        !selected_on,
                        true,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.regen_scope = GuidScope::All;
                        this.refresh_regen_plan();
                        cx.notify();
                    })),
                );
            let options_card = bordered(p)
                .child(section("Reference & output options", p))
                .child(
                    checkbox(
                        "regen-rewrite-refs",
                        "Rewrite internal references in text assets (.prefab, .mat, .unity, .asset, .controller, .meta)",
                        rewrite,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.regen_rewrite_refs = !this.regen_rewrite_refs;
                        this.refresh_regen_plan();
                        cx.notify();
                    })),
                )
                .child(
                    checkbox(
                        "regen-sync-folders",
                        "Keep folder GUIDs in sync with their .meta files",
                        sync,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.regen_sync_folders = !this.regen_sync_folders;
                        this.refresh_regen_plan();
                        cx.notify();
                    })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(110.0))
                                .flex_shrink_0()
                                .text_color(p.ink_muted)
                                .child("Output Package"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h(px(22.0))
                                .px_2()
                                .flex()
                                .items_center()
                                .bg(p.field)
                                .border_1()
                                .border_color(p.divider)
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .font_family("Consolas")
                                .text_size(px(11.0))
                                .child(
                                    output
                                        .as_ref()
                                        .map(|o| o.display().to_string())
                                        .unwrap_or_else(|| "Not selected".into()),
                                ),
                        )
                        .child(ubtn("regen-output-browse", "…", p).on_click(cx.listener(
                            |this, _, _, cx| this.pick_regen_output(cx),
                        ))),
                );
            let mut list = div()
                .id("regen-preview-list")
                .max_h(px(96.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .bg(p.field)
                .border_1()
                .border_color(p.divider);
            if rows.is_empty() {
                list = list.child(
                    div()
                        .px_2()
                        .py_1()
                        .text_color(p.ink_muted)
                        .child("No GUIDs to regenerate in this selection."),
                );
            }
            for (i, (path, old, new, refs_in)) in rows.into_iter().enumerate() {
                let (tag, tag_bg) = if refs_in > 0 {
                    (format!("{refs_in} refs"), p.accent)
                } else {
                    ("updated".to_owned(), p.muted)
                };
                let old_short: String = old.chars().take(8).collect();
                let new_short: String = new.chars().take(8).collect();
                list = list.child(
                    div()
                        .id(("regen-row", i))
                        .h(px(24.0))
                        .flex_shrink_0()
                        .px_2()
                        .flex()
                        .items_center()
                        .gap_2()
                        .border_b_1()
                        .border_color(p.divider)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .font_family("Consolas")
                                .text_size(px(11.0))
                                .child(path),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_family("Consolas")
                                .text_size(px(11.0))
                                .text_color(p.ink_muted)
                                .whitespace_nowrap()
                                .child(format!("{old_short}… → {new_short}…")),
                        )
                        .child(pill(tag, tag_bg)),
                );
            }
            let preview_card = bordered(p)
                .child(
                    div()
                        .mt_2()
                        .pb_1()
                        .border_b_1()
                        .border_color(p.divider)
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(11.0))
                                .text_color(p.ink_muted)
                                .child("GUID MAPPING PREVIEW"),
                        )
                        .child(pill(format!("{remapped} new GUIDs"), p.accent))
                        .child(pill(format!("{refs} refs updated"), p.success)),
                )
                .child(list);
            body = body
                .child(scope_card)
                .child(options_card)
                .child(preview_card)
                .child(note(
                    "Non-destructive — the original .unitypackage is never modified. A new archive is written with remapped GUIDs and updated YAML references.",
                    p,
                ));
            foot = footer(p)
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(p.ink_muted)
                        .child(format!("{remapped} of {total} files · {refs} internal refs")),
                )
                .child(div().flex_1())
                .child(ubtn("regen-cancel", "Cancel", p).on_click(cx.listener(
                    |this, _, window, cx| this.close_modal(window, cx),
                )))
                .child(
                    primary("regen-start", &format!("Regenerate {remapped} GUIDs"), p)
                        .when(!can_start, |el| el.opacity(0.45).cursor_default())
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.model.regen_busy {
                                return;
                            }
                            let Some(output) = this.regen_output.clone() else {
                                return;
                            };
                            if this
                                .regen_plan
                                .as_ref()
                                .is_none_or(|pl| pl.remapped_count == 0)
                            {
                                return;
                            }
                            let Some(plan) = this.regen_plan.take() else {
                                return;
                            };
                            let options = RegenerateOptions {
                                scope: this.regen_scope_value(),
                                rewrite_refs: this.regen_rewrite_refs,
                                sync_folder_metas: this.regen_sync_folders,
                                output,
                            };
                            this.model.start_regenerate_guids(plan, options);
                            cx.notify();
                        })),
                );
        }
        self.modal_shell("Regenerate GUIDs", IconName::Redo, 660.0, 580.0, cx)
            .child(body)
            .child(foot)
            .into_any_element()
    }

    /// Progress dialog while packing, or the result dialog once a pack succeeded.
    pub(super) fn pack_modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = design::palette_for(self.variant());
        let shell = |child: AnyElement, h: f32| {
            div()
                .w(px(560.0))
                .h(px(h))
                .max_w_full()
                .max_h_full()
                .flex()
                .flex_col()
                .bg(p.panel)
                .text_color(p.ink)
                .text_size(px(12.0))
                .border_1()
                .border_color(p.divider)
                .rounded(px(4.0))
                .overflow_hidden()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(child)
        };
        let header = |icon: IconName, icon_color: Hsla, title: &'static str| {
            div()
                .h(px(34.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_2()
                .px_4()
                .bg(p.tabbar)
                .border_b_1()
                .border_color(p.divider)
                .text_size(px(14.0))
                .text_color(p.ink_strong)
                .font_weight(FontWeight::SEMIBOLD)
                .child(Icon::new(icon).size(px(14.0)).text_color(icon_color))
                .child(div().flex_1().child(title))
        };
        let stat_tile = move |label: &'static str, value: String, color: Hsla| {
            div()
                .flex_1()
                .min_w_0()
                .px(px(9.0))
                .py(px(7.0))
                .bg(p.field)
                .border_1()
                .border_color(p.field_border)
                .rounded(px(3.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(div().text_size(px(10.0)).text_color(p.ink_dim).child(label))
                .child(
                    div()
                        .font_family("Consolas")
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color)
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(value),
                )
        };
        let kv = move |label: &'static str, value: String| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(11.0))
                .child(
                    div()
                        .w(px(82.0))
                        .flex_shrink_0()
                        .text_color(p.ink_muted)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family("Consolas")
                        .text_color(p.ink)
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(value),
                )
        };
        let card = move || {
            div()
                .flex_shrink_0()
                .px_3()
                .py(px(10.0))
                .bg(p.panel)
                .border_1()
                .border_color(p.divider)
                .rounded(px(4.0))
                .flex()
                .flex_col()
                .gap_2()
        };
        let caption = move |text: &'static str| {
            div()
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink_dim)
                .child(text)
        };

        if let Some(session) = self.model.pack.as_ref() {
            let canceling = session.canceling();
            let indeterminate = session.indeterminate();
            let stage = session.stage_label();
            let percent = session.percent();
            let ratio = session.progress_ratio();
            let progress = session.progress.clone();
            let source = session.source.display().to_string();
            let output = session.output.display().to_string();
            let elapsed = session.elapsed().as_secs_f64();
            let current = if progress.current_path.is_empty() {
                "Collecting files...".to_owned()
            } else {
                progress.current_path.clone()
            };
            let bar_color = if canceling { p.warning } else { p.accent };
            let source_card = card()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_1().child(caption("PACKING"))),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(kv("Source", source))
                        .child(kv("Output", output)),
                );
            let progress_card = card()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .text_size(px(12.0))
                                        .text_color(p.ink)
                                        .child(stage),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .font_family("Consolas")
                                        .text_size(px(11.0))
                                        .text_color(p.ink_muted)
                                        .child(if indeterminate {
                                            "—".to_owned()
                                        } else {
                                            format!("{percent}%")
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .h(px(6.0))
                                .w_full()
                                .bg(p.field)
                                .border_1()
                                .border_color(p.field_border)
                                .rounded(px(2.0))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(if indeterminate { 0.25 } else { ratio }))
                                        .bg(if indeterminate { p.ink_dim } else { bar_color }),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_family("Consolas")
                                .text_color(p.ink_dim)
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(current),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(stat_tile(
                            "FILES",
                            format!("{} / {}", progress.files_done, progress.files_total),
                            p.ink_strong,
                        ))
                        .child(stat_tile(
                            "WRITTEN",
                            format!(
                                "{} / {}",
                                format_size(progress.bytes_done),
                                format_size(progress.bytes_total)
                            ),
                            p.ink_strong,
                        ))
                        .child(stat_tile("ELAPSED", format!("{elapsed:.1}s"), p.ink_strong)),
                );
            let body = div()
                .flex_1()
                .min_h_0()
                .px_4()
                .py(px(14.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .bg(p.window)
                .overflow_hidden()
                .child(source_card)
                .child(progress_card)
                .child(note(
                    "The .unitypackage is written to a temporary file first — canceling leaves no output behind.",
                    p,
                ));
            let foot = footer(p).child(div().flex_1()).child(
                ubtn(
                    "pack-cancel",
                    if canceling { "Canceling…" } else { "Cancel" },
                    p,
                )
                .when(canceling, |el| el.opacity(0.45).cursor_default())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.cancel_pack();
                    cx.notify();
                })),
            );
            return shell(
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .child(header(IconName::Folder, p.ink_strong, "Packing Folder"))
                    .child(body)
                    .child(foot)
                    .into_any_element(),
                420.0,
            )
            .into_any_element();
        }

        let Some(summary) = self.model.pack_result.as_ref() else {
            return div().into_any_element();
        };
        let files = summary.files.to_string();
        let folders = summary.folders.to_string();
        let size = format_size(summary.bytes);
        let output_label = summary.output.display().to_string();
        let output = summary.output.clone();
        let open_target = output.clone();
        let body = div()
            .flex_1()
            .min_h_0()
            .px_4()
            .py(px(14.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .bg(p.window)
            .overflow_hidden()
            .child(
                card()
                    .child(div().flex().child(caption("PACKAGE")))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(stat_tile("FILES", files, p.ink_strong))
                            .child(stat_tile("FOLDERS", folders, p.ink_strong))
                            .child(stat_tile("SIZE", size, p.ink_strong)),
                    )
                    .child(kv("Output", output_label)),
            )
            .child(note(
                "The source folder was not modified — only the new .unitypackage was written.",
                p,
            ));
        let foot = footer(p)
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.success)
                    .child("Done"),
            )
            .child(div().flex_1())
            .child(
                ubtn("pack-reveal", "Show in Explorer", p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Err(err) = crate::package::reveal_in_file_manager(&output) {
                            this.model.error = Some(format!("{err:#}"));
                        }
                        cx.notify();
                    },
                )),
            )
            .child(ubtn("pack-open", "Open Package", p).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.model.dismiss_pack_result();
                    this.model.open(open_target.clone());
                    this.refresh(window, cx);
                },
            )))
            .child(primary("pack-close", "Close", p).on_click(cx.listener(
                |this, _, window, cx| {
                    this.model.dismiss_pack_result();
                    this.focus.focus(window);
                    cx.notify();
                },
            )));
        shell(
            div()
                .flex()
                .flex_col()
                .size_full()
                .child(header(IconName::Check, p.success, "Package Created"))
                .child(body)
                .child(foot)
                .into_any_element(),
            330.0,
        )
        .into_any_element()
    }

    pub(super) fn extraction_modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(session) = self.model.extraction_session.as_ref() else {
            return div().into_any_element();
        };
        let p = design::palette_for(self.variant());

        #[derive(Clone, Copy, PartialEq, Eq)]
        enum ExtractState {
            Running,
            Complete,
            Canceled,
            Failed,
        }
        let state = match &session.finished {
            None => ExtractState::Running,
            Some(Err(_)) => ExtractState::Failed,
            Some(Ok(r)) if !r.errors.is_empty() => ExtractState::Failed,
            Some(Ok(r)) if r.canceled => ExtractState::Canceled,
            Some(Ok(_)) => ExtractState::Complete,
        };
        let is_running = session.is_running();
        let canceling = session.cancel.load(Ordering::Relaxed);
        let reveal_on = session.reveal_when_done.load(Ordering::Relaxed);
        let archive_name = session.archive_name.clone();
        let destination = session.destination.clone();
        let destination_str = destination.display().to_string();
        let include_meta = session.include_meta;
        let conflict_text = match session.conflict {
            ConflictPolicy::Skip => "Skip existing",
            ConflictPolicy::RenameWithSuffix => "Rename existing",
            ConflictPolicy::Overwrite => "Overwrite existing",
        };
        let stage = session.stage.clone();
        let percent = session.percent();
        let ratio = session.progress_ratio().clamp(0.0, 1.0);
        let files_done = session.files_done;
        let files_total = session.files_total;
        let bytes_written = session.bytes_written;
        let bytes_total = session.bytes_total;
        let skipped = session.skipped;
        let error_count = match &session.finished {
            Some(Ok(r)) if !r.errors.is_empty() => Some(r.errors.len()),
            Some(Err(_)) => Some(1),
            _ => None,
        };
        let detail_line = match &session.finished {
            None => session
                .current_path
                .clone()
                .unwrap_or_else(|| "Scanning selection...".into()),
            Some(Ok(r)) => {
                if let Some(first_err) = r.errors.first() {
                    first_err.clone()
                } else if r.canceled {
                    "Canceled — completed files remain in destination.".into()
                } else {
                    "All selected files extracted cleanly.".into()
                }
            }
            Some(Err(err)) => err.clone(),
        };
        let elapsed_secs = session.elapsed_duration().as_secs_f64();
        let bps = session.throughput_bytes_per_sec();
        let timing = if bps > 0 {
            format!("{elapsed_secs:.1}s elapsed · {}/s", format_size(bps))
        } else {
            format!("{elapsed_secs:.1}s elapsed")
        };
        let recent_rows: Vec<_> = session
            .recent
            .iter()
            .map(|entry| {
                let (icon, icon_color, path_color, meta, meta_color) = match &entry.status {
                    ExtractActivityStatus::Extracting => (
                        IconName::Loader,
                        p.accent,
                        p.ink_strong,
                        format_size(entry.size),
                        p.ink_dim,
                    ),
                    ExtractActivityStatus::Extracted => (
                        IconName::Check,
                        p.success,
                        p.ink,
                        format_size(entry.size),
                        p.ink_dim,
                    ),
                    ExtractActivityStatus::Skipped => (
                        IconName::ChevronRight,
                        p.warning,
                        p.ink_muted,
                        "skipped".into(),
                        p.warning,
                    ),
                    ExtractActivityStatus::Error => (
                        IconName::CircleX,
                        p.danger,
                        p.danger,
                        "error".into(),
                        p.danger,
                    ),
                };
                (
                    entry.path.clone(),
                    icon,
                    icon_color,
                    path_color,
                    meta,
                    meta_color,
                )
            })
            .collect();

        let (header_icon, header_icon_color, title, bar_color) = match state {
            ExtractState::Running => (
                IconName::FolderOpen,
                p.ink_strong,
                "Extracting Archive",
                p.accent,
            ),
            ExtractState::Complete => {
                (IconName::Check, p.success, "Extraction Complete", p.success)
            }
            ExtractState::Canceled => (
                IconName::TriangleAlert,
                p.warning,
                "Extraction Canceled",
                p.warning,
            ),
            ExtractState::Failed => (
                IconName::TriangleAlert,
                p.danger,
                "Extraction Failed",
                p.danger,
            ),
        };

        let header = div()
            .h(px(34.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .bg(p.tabbar)
            .border_b_1()
            .border_color(p.divider)
            .text_size(px(14.0))
            .text_color(p.ink_strong)
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                Icon::new(header_icon)
                    .size(px(14.0))
                    .text_color(header_icon_color),
            )
            .child(div().flex_1().child(title))
            .child(
                div()
                    .id("extract-modal-close")
                    .px_2()
                    .rounded(px(3.0))
                    .cursor_pointer()
                    .hover(|el| el.bg(p.hover))
                    .child("×")
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this
                            .model
                            .extraction_session
                            .as_ref()
                            .is_some_and(|s| s.is_running())
                        {
                            this.model.cancel_extraction();
                        } else {
                            this.model.dismiss_extraction();
                            this.focus.focus(window);
                        }
                        cx.notify();
                    })),
            );

        let meta_pill = if include_meta {
            div()
                .h(px(16.0))
                .px(px(6.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(p.accent)
                .text_color(gpui::white())
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .child(".meta included")
        } else {
            div()
                .h(px(16.0))
                .px(px(6.0))
                .flex()
                .items_center()
                .rounded_full()
                .bg(p.field)
                .border_1()
                .border_color(p.divider)
                .text_color(p.ink_muted)
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .child(".meta excluded")
        };

        let conflict_pill = div()
            .h(px(16.0))
            .px(px(6.0))
            .flex()
            .items_center()
            .rounded_full()
            .bg(p.field)
            .border_1()
            .border_color(p.divider)
            .text_color(p.ink_muted)
            .text_size(px(10.0))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .child(conflict_text);

        let transfer_kv = |label: &'static str, value: String| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(11.0))
                .child(
                    div()
                        .w(px(82.0))
                        .flex_shrink_0()
                        .text_color(p.ink_muted)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family("Consolas")
                        .text_color(p.ink)
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(value),
                )
        };

        let transfer_card = div()
            .flex_shrink_0()
            .px_3()
            .py(px(10.0))
            .bg(p.panel)
            .border_1()
            .border_color(p.divider)
            .rounded(px(4.0))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink_dim)
                            .child("TRANSFER"),
                    )
                    .child(meta_pill)
                    .child(conflict_pill),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(transfer_kv("Archive", archive_name))
                    .child(transfer_kv("Destination", destination_str)),
            );

        let stat_tile = |label: &'static str, value: String, color: Hsla| {
            div()
                .flex_1()
                .min_w_0()
                .px(px(9.0))
                .py(px(7.0))
                .bg(p.field)
                .border_1()
                .border_color(p.field_border)
                .rounded(px(3.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(div().text_size(px(10.0)).text_color(p.ink_dim).child(label))
                .child(
                    div()
                        .font_family("Consolas")
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color)
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(value),
                )
        };

        let third_tile = if let Some(errs) = error_count {
            stat_tile("ERRORS", format!("{errs} failed"), p.danger)
        } else {
            stat_tile("SKIPPED", format!("{skipped} existing"), p.ink_strong)
        };

        let progress_card = div()
            .flex_shrink_0()
            .px_3()
            .py(px(10.0))
            .bg(p.panel)
            .border_1()
            .border_color(p.divider)
            .rounded(px(4.0))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .text_size(px(12.0))
                                    .text_color(p.ink)
                                    .child(stage),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .font_family("Consolas")
                                    .text_size(px(11.0))
                                    .text_color(p.ink_muted)
                                    .child(format!("{percent}%")),
                            ),
                    )
                    .child(
                        div()
                            .h(px(6.0))
                            .w_full()
                            .bg(p.field)
                            .border_1()
                            .border_color(p.field_border)
                            .rounded(px(2.0))
                            .overflow_hidden()
                            .child(div().h_full().w(relative(ratio)).bg(bar_color)),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_family("Consolas")
                            .text_color(p.ink_dim)
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(detail_line),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(stat_tile(
                        "FILES",
                        format!("{files_done} / {files_total}"),
                        p.ink_strong,
                    ))
                    .child(stat_tile(
                        "WRITTEN",
                        format!(
                            "{} / {}",
                            format_size(bytes_written),
                            format_size(bytes_total)
                        ),
                        p.ink_strong,
                    ))
                    .child(third_tile),
            );

        let mut activity_list = div()
            .id("extract-activity-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col();
        if recent_rows.is_empty() {
            activity_list = activity_list.child(
                div()
                    .py_1()
                    .text_size(px(11.0))
                    .text_color(p.ink_muted)
                    .child("Preparing files..."),
            );
        } else {
            let count = recent_rows.len();
            for (idx, (path, icon, icon_color, path_color, meta, meta_color)) in
                recent_rows.into_iter().enumerate()
            {
                let last = idx + 1 == count;
                activity_list = activity_list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .py(px(4.0))
                        .when(!last, |el| el.border_b_1().border_color(p.divider))
                        .child(
                            Icon::new(icon)
                                .size(px(13.0))
                                .flex_shrink_0()
                                .text_color(icon_color),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family("Consolas")
                                .text_size(px(11.0))
                                .text_color(path_color)
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(path),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_family("Consolas")
                                .text_size(px(10.0))
                                .text_color(meta_color)
                                .child(meta),
                        ),
                );
            }
        }

        let activity_card = div()
            .flex_1()
            .min_h_0()
            .px_3()
            .py(px(10.0))
            .bg(p.panel)
            .border_1()
            .border_color(p.divider)
            .rounded(px(4.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .pb(px(4.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink_dim)
                            .child("RECENT ACTIVITY"),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_family("Consolas")
                            .text_size(px(10.0))
                            .text_color(p.ink_dim)
                            .child(timing),
                    ),
            )
            .child(activity_list);

        let body = div()
            .flex_1()
            .min_h_0()
            .px_4()
            .py(px(14.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .bg(p.window)
            .overflow_hidden()
            .child(transfer_card)
            .child(progress_card)
            .child(activity_card);

        let foot = if is_running {
            footer(p)
                .child(
                    checkbox("extract-reveal", "Reveal folder when done", reveal_on, p).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.model.toggle_reveal_when_done();
                            cx.notify();
                        }),
                    ),
                )
                .child(div().flex_1())
                .child(
                    ubtn(
                        "extract-cancel",
                        if canceling { "Canceling…" } else { "Cancel" },
                        p,
                    )
                    .when(canceling, |el| el.opacity(0.45).cursor_default())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.cancel_extraction();
                        cx.notify();
                    })),
                )
        } else {
            let (status_text, status_color) = match state {
                ExtractState::Complete | ExtractState::Running => ("Done", p.success),
                ExtractState::Canceled => ("Canceled", p.warning),
                ExtractState::Failed => ("Failed", p.danger),
            };
            footer(p)
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(status_color)
                        .child(status_text),
                )
                .child(div().flex_1())
                .child(
                    ubtn("extract-open-folder", "Open Folder", p).on_click(cx.listener(
                        move |_, _, _, _| {
                            let _ = crate::package::reveal_in_file_manager(&destination);
                        },
                    )),
                )
                .child(primary("extract-done", "Done", p).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.model.dismiss_extraction();
                        this.focus.focus(window);
                        cx.notify();
                    },
                )))
        };

        div()
            .w(px(560.0))
            .h(px(464.0))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .bg(p.panel)
            .text_color(p.ink)
            .text_size(px(12.0))
            .border_1()
            .border_color(p.divider)
            .rounded(px(4.0))
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(body)
            .child(foot)
            .into_any_element()
    }
}

const SHORTCUTS: [(&str, &str, &str); 14] = [
    ("Open Package…", "Global", "Ctrl+O"),
    ("Pack Folder…", "Global", "Ctrl+Shift+P"),
    ("Preferences", "Global", "Ctrl+,"),
    ("Close dialog / menu", "Global", "Esc"),
    ("Focus Search", "Browser", "Ctrl+F"),
    ("Select All", "Browser", "Ctrl+A"),
    ("Extract Selected", "Browser", "Ctrl+E"),
    ("Extract Here", "Global", "Ctrl+Shift+H"),
    ("Regenerate GUIDs…", "Global", "Ctrl+Shift+G"),
    ("Toggle Inspector", "Browser", "Alt+P"),
    ("Go to Parent Folder", "Browser", "Backspace"),
    ("Open Folder / Inspect", "Browser", "Enter"),
    ("Move Selection", "Browser", "Arrows"),
    ("Extend Selection", "Browser", "Shift+Arrows"),
];

/// Selectable scope card: radio dot, bold title and muted detail line.
fn radio_card(
    id: &'static str,
    title: String,
    detail: String,
    on: bool,
    enabled: bool,
    p: design::Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .p_2()
        .flex()
        .items_start()
        .gap_2()
        .rounded(px(3.0))
        .border_1()
        .border_color(if on { p.accent } else { p.divider })
        .bg(if on { p.selection } else { p.field })
        .when(enabled, |el| el.cursor_pointer())
        .when(!enabled, |el| el.opacity(0.45).cursor_default())
        .child(
            div()
                .mt(px(2.0))
                .size(px(14.0))
                .flex_shrink_0()
                .rounded_full()
                .border_1()
                .border_color(if on { p.accent } else { p.field_border })
                .flex()
                .items_center()
                .justify_center()
                .when(on, |el| {
                    el.child(div().size(px(6.0)).rounded_full().bg(p.accent))
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink_strong)
                        .child(title),
                )
                .child(div().text_size(px(11.0)).text_color(p.ink_muted).child(detail)),
        )
}

fn section(title: &str, p: design::Palette) -> Div {
    div()
        .mt_2()
        .pb_1()
        .border_b_1()
        .border_color(p.divider)
        .text_size(px(11.0))
        .text_color(p.ink_muted)
        .child(title.to_uppercase())
}

fn bordered(p: design::Palette) -> Div {
    div()
        .px_3()
        .pb_3()
        .flex()
        .flex_col()
        .gap_2()
        .bg(p.panel)
        .border_1()
        .border_color(p.divider)
        .rounded(px(4.0))
}

fn note(message: &'static str, p: design::Palette) -> Div {
    div()
        .flex()
        .gap_2()
        .items_start()
        .p_2()
        .bg(p.field)
        .border_1()
        .border_color(p.divider)
        .text_color(p.ink_muted)
        .child(Icon::new(IconName::Info).size(px(14.0)).flex_shrink_0())
        .child(div().flex_1().min_w_0().child(message))
}

fn kv_row(label: &'static str, value: String, p: design::Palette) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .py_1()
        .border_b_1()
        .border_color(p.divider)
        .child(div().text_color(p.ink).child(label))
        .child(
            div()
                .min_w_0()
                .text_ellipsis()
                .text_color(p.ink_muted)
                .child(value),
        )
}

fn form_row(label: &'static str, field: AnyElement, p: design::Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .w(px(120.0))
                .flex_shrink_0()
                .text_color(p.ink_muted)
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(field))
}

fn pill(label: String, bg: Hsla) -> Div {
    div()
        .px_2()
        .rounded_full()
        .bg(bg)
        .text_color(gpui::white())
        .text_size(px(11.0))
        .child(label)
}

fn footer(p: design::Palette) -> Div {
    div()
        .h(px(44.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_2()
        .px_4()
        .bg(p.tabbar)
        .border_t_1()
        .border_color(p.divider)
}

fn primary(id: &'static str, label: &str, p: design::Palette) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(22.0))
        .px_2()
        .flex()
        .flex_shrink_0()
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
        .child(label.to_owned())
}

fn ghost(id: &'static str, label: &str, p: design::Palette) -> Stateful<Div> {
    ubtn(id, label, p)
        .bg(gpui::transparent_black())
        .border_color(gpui::transparent_black())
}

fn checkbox(
    id: impl Into<ElementId>,
    label: &'static str,
    on: bool,
    p: design::Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .py_1()
        .cursor_pointer()
        .text_color(p.ink)
        .child(
            div()
                .size(px(14.0))
                .flex_shrink_0()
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
}
