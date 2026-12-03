//! Interactive modal views: Preferences, Review Clean, Clean Result,
//! First Run Setup.

use super::*;
use crate::rules::{ExcludeKind, ExcludeRule};

type Setter = fn(&mut ProjectCleaner, bool);

const SHORTCUTS: [(&str, &str); 10] = [
    ("Rescan", "Ctrl+R"),
    ("Confirm clean", "Enter (in review)"),
    ("Open Preferences", "Ctrl+,"),
    ("Focus filter", "Ctrl+F"),
    ("Close dialog / menu · cancel clean", "Esc"),
    ("Clear filter text", "Esc (in filter)"),
    ("Toggle row selection", "Click checkbox"),
    ("Inspect target", "Click row"),
    ("Expand or collapse project", "Click project"),
    ("Select project targets", "Click project checkbox"),
];

fn section(title: &'static str, pal: &Palette) -> Div {
    div()
        .mt_2()
        .border_b_1()
        .border_color(pal.divider)
        .text_size(px(11.0))
        .text_color(pal.ink_muted)
        .child(title.to_uppercase())
}

fn kv_row(label: &'static str, value: impl Into<SharedString>, pal: &Palette) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .py_1()
        .text_size(px(12.0))
        .child(div().text_color(pal.ink).child(label))
        .child(div().text_color(pal.ink_muted).child(value.into()))
}

fn note(message: &'static str, pal: &Palette) -> Div {
    div()
        .flex()
        .gap_2()
        .items_center()
        .p_2()
        .bg(pal.field)
        .border_1()
        .border_color(pal.divider)
        .text_color(pal.ink_muted)
        .child(Icon::new(IconName::Info).size(px(14.)))
        .child(message)
}

fn shell(
    title: impl Into<SharedString>,
    icon: IconName,
    w: f32,
    h: f32,
    pal: &Palette,
    cx: &mut Context<ProjectCleaner>,
) -> Div {
    let title: SharedString = title.into();
    div()
        .w(px(w))
        .h(px(h))
        .flex()
        .flex_col()
        .bg(pal.panel)
        .text_color(pal.ink)
        .text_size(px(12.0))
        .border_1()
        .border_color(pal.divider)
        .rounded_md()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .h(px(34.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .px_4()
                .bg(pal.tabbar)
                .text_size(px(14.0))
                .text_color(pal.ink_strong)
                .gap_2()
                .font_weight(FontWeight::SEMIBOLD)
                .child(Icon::new(icon).size(px(14.)))
                .child(div().flex_1().child(title))
                .child(
                    div()
                        .id("modal-close")
                        .px_2()
                        .cursor_pointer()
                        .child("×")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = None;
                            cx.notify();
                        })),
                ),
        )
}

fn footer(pal: &Palette) -> Div {
    div()
        .h(px(44.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_end()
        .gap_2()
        .px_4()
        .bg(pal.tabbar)
        .border_t_1()
        .border_color(pal.divider)
}

impl ProjectCleaner {
    pub(super) fn modal_view(
        &self,
        modal: &CleanerModal,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        match modal {
            CleanerModal::Preferences(tab) => self.preferences_modal(*tab, pal, cx),
            CleanerModal::ReviewClean => self.review_clean_modal(pal, cx),
            CleanerModal::CleanResult => self.clean_result_modal(pal, cx),
            CleanerModal::FirstRunSetup => self.first_run_modal(pal, cx),
        }
    }

    fn toggle(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        set: Setter,
        cx: &mut Context<Self>,
    ) -> Checkbox {
        Checkbox::new(id)
            .label(label)
            .checked(on)
            .on_click(cx.listener(move |this, c: &bool, _, cx| {
                set(this, *c);
                this.save();
                cx.notify();
            }))
    }

    fn roots_list(
        &self,
        id: &'static str,
        max_h: f32,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hv = pal.hover;
        let mut list = div()
            .id(id)
            .max_h(px(max_h))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .bg(pal.field)
            .border_1()
            .border_color(pal.field_border)
            .rounded(px(3.0));
        if self.prefs.general.roots.is_empty() {
            list = list.child(
                div()
                    .p_3()
                    .text_color(pal.ink_muted)
                    .child("No scan folders configured."),
            );
        }
        for (i, root) in self.prefs.general.roots.iter().enumerate() {
            list = list.child(
                div()
                    .id(SharedString::from(format!("{id}-{i}")))
                    .h(px(26.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .hover(move |s| s.bg(hv))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(root.display().to_string()),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-rm-{i}")))
                            .px_1()
                            .cursor_pointer()
                            .text_color(pal.ink_muted)
                            .child("×")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if i < this.prefs.general.roots.len() {
                                    this.prefs.general.roots.remove(i);
                                    this.save();
                                    if this.modal != Some(CleanerModal::FirstRunSetup) {
                                        this.rescan(cx);
                                    }
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }
        list
    }

    fn radio_card(
        id: &'static str,
        title: &'static str,
        desc: &'static str,
        on: bool,
        pal: &Palette,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .w_full()
            .p_3()
            .flex()
            .flex_col()
            .gap_1()
            .rounded(px(3.0))
            .cursor_pointer()
            .bg(if on { pal.hover } else { pal.field })
            .border_1()
            .border_color(if on { pal.accent } else { pal.field_border })
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.ink_strong)
                    .child(format!("{} {title}", if on { "◉" } else { "○" })),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(pal.ink_muted)
                    .child(desc),
            )
    }

    fn preferences_modal(
        &self,
        tab: CleanerPreferencesTab,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut nav = div()
            .w(px(190.0))
            .flex_shrink_0()
            .h_full()
            .bg(pal.pane_nav)
            .border_r_1()
            .border_color(pal.divider)
            .py(px(6.))
            .flex()
            .flex_col();
        let hv = pal.hover;
        for (i, (t, label)) in [
            (CleanerPreferencesTab::General, "General"),
            (CleanerPreferencesTab::Scanning, "Scanning"),
            (CleanerPreferencesTab::Safety, "Safety"),
            (CleanerPreferencesTab::Shortcuts, "Shortcuts"),
            (CleanerPreferencesTab::About, "About"),
        ]
        .into_iter()
        .enumerate()
        {
            let on = tab == t;
            nav = nav.child(
                div()
                    .id(SharedString::from(format!("ptab-{i}")))
                    .px_3()
                    .h(px(28.))
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .bg(if on { pal.selection } else { pal.pane_nav })
                    .text_color(if on { pal.ink_strong } else { pal.ink })
                    .when(!on, |d| d.hover(move |s| s.bg(hv)))
                    .child(label)
                    .when(t == CleanerPreferencesTab::Shortcuts, |d| {
                        d.child(
                            div()
                                .text_color(pal.ink_muted)
                                .child(SHORTCUTS.len().to_string()),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.modal = Some(CleanerModal::Preferences(t));
                        cx.notify();
                    })),
            );
        }
        let mut pane = div()
            .id("prefs-pane")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .bg(pal.window)
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(match tab {
                        CleanerPreferencesTab::General => "General",
                        CleanerPreferencesTab::Scanning => "Scanning",
                        CleanerPreferencesTab::Safety => "Safety",
                        CleanerPreferencesTab::Shortcuts => "Shortcuts",
                        CleanerPreferencesTab::About => "About",
                    }),
            );
        pane = match tab {
            CleanerPreferencesTab::General => self.prefs_general(pane, pal, cx),
            CleanerPreferencesTab::Scanning => self.prefs_scanning(pane, pal, cx),
            CleanerPreferencesTab::Safety => self.prefs_safety(pane, pal, cx),
            CleanerPreferencesTab::Shortcuts => {
                let mut p = pane.child(section("Keyboard shortcuts", pal));
                for (action, keys) in SHORTCUTS {
                    p = p.child(
                        kv_row(action, keys, pal)
                            .border_b_1()
                            .border_color(pal.divider),
                    );
                }
                for (action, keys) in &self.prefs.shortcuts {
                    p = p.child(
                        kv_row("Custom", format!("{action}: {keys}"), pal)
                            .border_b_1()
                            .border_color(pal.divider),
                    );
                }
                p
            }
            CleanerPreferencesTab::About => {
                let version = if self.demo {
                    "1.4.2"
                } else {
                    env!("CARGO_PKG_VERSION")
                };
                let pill =
                    |label: String, color| div().px_2().rounded_full().bg(color).child(label);
                pane.child(div().bg(pal.hover).border_1().border_color(pal.divider).rounded(px(4.)).p_3().flex().flex_col().gap_2()
                    .child(div().flex().items_center().gap_2()
                        .child(div().size(px(44.)).bg(pal.selection).flex().items_center().justify_center().child(Icon::new(IconName::Inbox)))
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(18.)).child("Project Cleaner"))
                        .child(pill(format!("v{version}"), pal.accent))
                        .when(self.demo, |d| d.child(pill("Up to date".into(), pal.success))))
                    .child("Reclaim disk space from Unity caches, build outputs and unused packages.")
                    .child(div().flex().gap_2().children(["Check for Updates", "Release Notes", "Open Audit Log"].map(|label| Self::btn(label, label, pal).opacity(0.65)))))
                    .child(div().border_1().border_color(pal.divider).px_3()
                        .child(section("BUILD & RUNTIME", pal))
                        .child(kv_row("Version", version, pal)).child(kv_row("Shared Core", "unity-ui", pal))
                        .child(kv_row("Unity Support", "Unity projects", pal))
                        .child(kv_row("Settings File", crate::preferences::preferences_path().display().to_string(), pal))
                        .child(kv_row("Scan Roots", self.prefs.general.roots.len().to_string(), pal)))
                    .child(note("Project sources in Assets/ and ProjectSettings/ are protected.", pal))
            }
        };
        shell(
            "Preferences — Project Cleaner",
            IconName::Settings,
            760.0,
            540.0,
            pal,
            cx,
        )
        .child(div().flex().flex_1().min_h_0().child(nav).child(pane))
        .child(
            footer(pal)
                .child(
                    Self::btn("prefs-reset", "Reset All", pal)
                        .bg(gpui::transparent_black())
                        .border_color(gpui::transparent_black())
                        .on_click(cx.listener(|this, _, window, cx| {
                            let roots = std::mem::take(&mut this.prefs.general.roots);
                            this.prefs = CleanerPreferences::default();
                            this.prefs.general.roots = roots;
                            design::theme(variant_of(this.prefs.general.theme), Some(window), cx);
                            this.save();
                            cx.notify();
                        })),
                )
                .child(div().flex_1())
                .child(
                    Self::btn("prefs-cancel", "Cancel", pal)
                        .bg(pal.button)
                        .border_color(pal.field_border)
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(snap) = this.prefs_snapshot.take() {
                                this.prefs = snap;
                                design::theme(
                                    variant_of(this.prefs.general.theme),
                                    Some(window),
                                    cx,
                                );
                                this.save();
                                this.rescan(cx);
                            }
                            this.modal = None;
                            cx.notify();
                        })),
                )
                .child(
                    Self::btn("prefs-apply", "Apply", pal)
                        .bg(pal.accent)
                        .border_color(pal.field_border)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.prefs_snapshot = None;
                            this.save();
                            this.modal = None;
                            this.rescan(cx);
                        })),
                ),
        )
    }

    fn prefs_general(
        &self,
        pane: Stateful<Div>,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut themes = div().flex().gap_2();
        for (id, mode, label) in [
            (
                "theme-unity",
                ThemeMode::UnityDarkClassic,
                "Unity Dark Classic",
            ),
            ("theme-app", ThemeMode::AppUiDark, "App UI Dark"),
        ] {
            themes = themes.child(
                Self::btn(id, label, pal)
                    .bg(if self.prefs.general.theme == mode {
                        pal.accent
                    } else {
                        pal.button
                    })
                    .border_color(pal.field_border)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_theme(mode, window, cx);
                        cx.notify();
                    })),
            );
        }
        pane.child(section("Theme", pal))
            .child(themes)
            .child(section("Project roots", pal))
            .child(self.roots_list("pref-roots", 220.0, pal, cx))
            .child(
                div().flex().child(
                    Self::btn("pref-add-root", "+ Add Root…", pal)
                        .bg(pal.button)
                        .border_color(pal.field_border)
                        .on_click(cx.listener(|this, _, _, cx| this.add_folder(cx))),
                ),
            )
    }

    fn prefs_scanning(
        &self,
        pane: Stateful<Div>,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let scan = &self.prefs.scanning;
        let depth = if scan.max_depth >= 32 {
            "Unlimited".to_string()
        } else {
            scan.max_depth.to_string()
        };
        let hv = pal.hover;
        let mut rules = div()
            .id("exclude-rules")
            .max_h(px(160.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .bg(pal.field)
            .border_1()
            .border_color(pal.field_border)
            .rounded(px(3.0));
        if scan.exclude_rules.is_empty() {
            rules = rules.child(
                div()
                    .p_3()
                    .text_color(pal.ink_muted)
                    .child("No exclude rules configured."),
            );
        }
        for (i, rule) in scan.exclude_rules.iter().enumerate() {
            rules = rules.child(
                div()
                    .id(SharedString::from(format!("rule-{i}")))
                    .h(px(26.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .hover(move |s| s.bg(hv))
                    .child(
                        Checkbox::new(SharedString::from(format!("rule-cb-{i}")))
                            .checked(rule.enabled)
                            .on_click(cx.listener(move |this, c: &bool, _, cx| {
                                if let Some(r) = this.prefs.scanning.exclude_rules.get_mut(i) {
                                    r.enabled = *c;
                                    this.save();
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_color(if rule.enabled { pal.ink } else { pal.ink_dim })
                            .child(format!("{:?}: {}", rule.kind, rule.pattern)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("rule-rm-{i}")))
                            .px_1()
                            .cursor_pointer()
                            .text_color(pal.ink_muted)
                            .child("×")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if i < this.prefs.scanning.exclude_rules.len() {
                                    this.prefs.scanning.exclude_rules.remove(i);
                                    this.save();
                                    cx.notify();
                                }
                            })),
                    ),
            );
        }
        pane.child(section("Scan", pal))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child("Max Depth")
                    .child(
                        Self::btn("max-depth", depth, pal)
                            .bg(pal.button)
                            .border_color(pal.field_border)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let d = &mut this.prefs.scanning.max_depth;
                                *d = match *d {
                                    0..=2 => 4,
                                    3..=4 => 8,
                                    5..=8 => 32,
                                    _ => 2,
                                };
                                this.save();
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child("Stale Threshold")
                    .child(
                        Self::btn("stale-months", format!("{} mo", scan.stale_months), pal)
                            .bg(pal.button)
                            .border_color(pal.field_border)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let m = &mut this.prefs.scanning.stale_months;
                                *m = match *m {
                                    0..=3 => 6,
                                    4..=6 => 12,
                                    _ => 3,
                                };
                                this.save();
                                cx.notify();
                            })),
                    ),
            )
            .child(self.toggle(
                "include-hidden",
                "Include hidden folders",
                scan.include_hidden,
                |t, v| t.prefs.scanning.include_hidden = v,
                cx,
            ))
            .child(self.toggle(
                "follow-symlinks",
                "Follow symlinks",
                scan.follow_symlinks,
                |t, v| t.prefs.scanning.follow_symlinks = v,
                cx,
            ))
            .child(section("Exclude rules", pal))
            .child(rules)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.exclude_input).small()),
                    )
                    .child(
                        Self::btn("rule-add", "+ Add", pal)
                            .bg(pal.button)
                            .border_color(pal.field_border)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let text = this.exclude_input.read(cx).value().trim().to_string();
                                if !text.is_empty() {
                                    let kind = if text.contains(['*', '?']) {
                                        ExcludeKind::Glob
                                    } else {
                                        ExcludeKind::Substring
                                    };
                                    this.prefs
                                        .scanning
                                        .exclude_rules
                                        .push(ExcludeRule::new(kind, text));
                                    this.exclude_input
                                        .update(cx, |s, cx| s.set_value("", window, cx));
                                    this.save();
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Self::btn("rule-preset", "+ Add Common Preset", pal)
                            .bg(pal.button)
                            .border_color(pal.field_border)
                            .on_click(cx.listener(|this, _, _, cx| {
                                for (kind, pat) in [
                                    (ExcludeKind::Substring, "node_modules"),
                                    (ExcludeKind::Substring, "/backup"),
                                    (ExcludeKind::Glob, "*/Archive/*"),
                                ] {
                                    let rules = &mut this.prefs.scanning.exclude_rules;
                                    if !rules.iter().any(|r| r.pattern == pat) {
                                        rules.push(ExcludeRule::new(kind, pat));
                                    }
                                }
                                this.save();
                                cx.notify();
                            })),
                    ),
            )
    }

    fn prefs_safety(
        &self,
        pane: Stateful<Div>,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let s = &self.prefs.safety;
        let perm = s.removal_method == RemovalMethod::PermanentDelete;
        pane.child(section("Removal method", pal))
            .child(
                div()
                    .flex().flex_col()
                    .gap_2()
                    .child(
                        Self::radio_card("rm-recycle", "Move to Recycle Bin", "Recoverable. Recommended.", !perm, pal)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.prefs.safety.removal_method = RemovalMethod::RecycleBin;
                                this.save();
                                cx.notify();
                            })),
                    )
                    .child(
                        Self::radio_card("rm-perm", "Delete permanently", "Frees space immediately. Cannot be undone.", perm, pal)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.prefs.safety.removal_method = RemovalMethod::PermanentDelete;
                                this.save();
                                cx.notify();
                            })),
                    ),
            )
            .child(note("Projects that are open in Unity are cleaned too; Unity rebuilds the caches on next open.", pal))
    }

    fn clean_result_modal(&self, pal: &Palette, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex_1().min_h_0().flex().flex_col().p_4().gap_2();
        match &self.clean_report {
            None => {
                body = body.child(
                    div()
                        .text_color(pal.ink_muted)
                        .child("No clean report available."),
                )
            }
            Some(report) => {
                let card = |label: &'static str, value: String, color: Hsla| {
                    div()
                        .flex_1()
                        .p_2()
                        .rounded(px(3.0))
                        .bg(pal.field)
                        .border_1()
                        .border_color(pal.field_border)
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(pal.ink_muted)
                                .child(label),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(color)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(value),
                        )
                };
                if report.cancelled {
                    body = body.child(note(
                        "Clean cancelled. Items that had not been started yet were left untouched.",
                        pal,
                    ));
                }
                body = body.child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .gap_2()
                        .child(card("FREED", format_size(report.bytes), pal.ink_strong))
                        .child(card(
                            "REMOVED",
                            report.removed.len().to_string(),
                            pal.success,
                        ))
                        .child(card(
                            "ERRORS",
                            report.errors.len().to_string(),
                            if report.errors.is_empty() {
                                pal.ink_strong
                            } else {
                                pal.danger
                            },
                        )),
                );
                let list = |id: &'static str, title: String, rows: Vec<String>, color: Hsla| {
                    let mut items = div()
                        .id(id)
                        .flex_1()
                        .min_h(px(48.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .bg(pal.field)
                        .border_1()
                        .border_color(pal.field_border)
                        .rounded(px(3.0))
                        .text_color(color);
                    for row in rows {
                        items = items.child(row);
                    }
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().flex_shrink_0().text_color(pal.ink_muted).child(title))
                        .child(items)
                };
                if !report.errors.is_empty() {
                    body = body.child(list(
                        "clean-errors",
                        format!("Errors ({})", report.errors.len()),
                        report.errors.clone(),
                        pal.danger,
                    ));
                }
                if !report.removed.is_empty() {
                    body = body.child(list(
                        "clean-removed",
                        format!("Removed ({})", report.removed.len()),
                        report.removed.iter().map(|p| display_path(p)).collect(),
                        pal.ink,
                    ));
                }
            }
        }
        let destination = if self.prefs.safety.removal_method == RemovalMethod::RecycleBin {
            "Removed items were moved to the Recycle Bin"
        } else {
            "Removed items were permanently deleted"
        };
        let cancelled = self.clean_report.as_ref().is_some_and(|r| r.cancelled);
        let title = if cancelled {
            "Clean Cancelled"
        } else {
            "Clean Complete"
        };
        shell(title, IconName::Folder, 640.0, 480.0, pal, cx)
            .child(body)
            .child(
                footer(pal)
                    .child(div().flex_1().text_color(pal.ink_muted).child(destination))
                    .child(
                        Self::btn("clean-result-close", "Close", pal)
                            .bg(pal.button)
                            .border_color(pal.field_border)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.modal = None;
                                cx.notify();
                            })),
                    ),
            )
    }

    /// The selected targets in review order: grouped by project, then by path.
    fn review_targets(&self) -> Vec<CleanupTarget> {
        let mut targets = self.selected_targets();
        targets.sort_by(|a, b| a.project.cmp(&b.project).then_with(|| a.path.cmp(&b.path)));
        targets
    }

    fn review_row(&self, t: &CleanupTarget, pal: &Palette) -> AnyElement {
        div()
            .h(px(38.0))
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .border_b_1()
            .border_color(pal.divider)
            .text_size(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(div().text_color(pal.ink).child(format!(
                        "{} / {}",
                        file_name(&t.project),
                        target_name(t)
                    )))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(pal.ink_muted)
                            .child(display_path(&t.path)),
                    ),
            )
            .child(
                div()
                    .w(px(92.0))
                    .flex()
                    .items_center()
                    .child(badge(safety_of(t), pal)),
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

    fn review_clean_modal(&self, pal: &Palette, cx: &mut Context<Self>) -> Div {
        let sel = self.review_targets();
        let count = sel.len();
        let total: u64 = sel.iter().map(|t| t.bytes).sum();
        let perm = self.prefs.safety.removal_method == RemovalMethod::PermanentDelete;
        let projects: std::collections::BTreeSet<&PathBuf> =
            sel.iter().map(|t| &t.project).collect();
        let open_projects = self
            .projects
            .iter()
            .filter(|p| p.open && projects.contains(&p.path))
            .count();
        let card = |label: &'static str, value: String, hint: String, color: Hsla| {
            div()
                .flex_1()
                .p_2()
                .rounded(px(3.0))
                .bg(pal.field)
                .border_1()
                .border_color(pal.field_border)
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(pal.ink_muted)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(color)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(pal.ink_muted)
                        .child(hint),
                )
        };
        let confirm_label = if perm {
            format!("Delete Permanently · {}", format_size(total))
        } else {
            format!("Move to Recycle Bin · {}", format_size(total))
        };
        let list = uniform_list(
            "review-items",
            count,
            cx.processor(|this, range: std::ops::Range<usize>, _, _| {
                let pal = this.pal();
                let targets = this.review_targets();
                range
                    .filter_map(|i| targets.get(i))
                    .map(|t| this.review_row(t, &pal))
                    .collect::<Vec<_>>()
            }),
        )
        .h_full();
        shell("Review Clean", IconName::Folder, 700.0, 560.0, pal, cx)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .gap_2()
                            .child(card(
                                "TOTAL TO FREE",
                                format_size(total),
                                format!("{count} items"),
                                pal.ink_strong,
                            ))
                            .child(card(
                                "DESTINATION",
                                if perm {
                                    "Permanent Delete".into()
                                } else {
                                    "Recycle Bin".into()
                                },
                                if perm {
                                    "Cannot be undone".into()
                                } else {
                                    "Recoverable".into()
                                },
                                if perm { pal.danger } else { pal.ink_strong },
                            ))
                            .child(card(
                                "PROJECTS",
                                projects.len().to_string(),
                                if open_projects > 0 {
                                    format!("{open_projects} open in Unity")
                                } else {
                                    "None open in Unity".into()
                                },
                                pal.ink_strong,
                            )),
                    )
                    .when(perm, |d| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .p_3()
                                .rounded(px(3.0))
                                .bg(pal.hover)
                                .border_l_2()
                                .border_color(pal.warning)
                                .text_color(pal.warning)
                                .child(
                                    "This action cannot be undone — files are deleted immediately.",
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .text_color(pal.ink_muted)
                            .child(format!("ITEMS TO DELETE ({count})")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .bg(pal.field)
                            .border_1()
                            .border_color(pal.field_border)
                            .rounded(px(3.0))
                            .overflow_hidden()
                            .child(list),
                    ),
            )
            .child(
                footer(pal)
                    .child(
                        div()
                            .flex_1()
                            .text_color(pal.ink_muted)
                            .child("You can cancel while cleaning"),
                    )
                    .child(
                        Self::btn("review-cancel", "Cancel", pal)
                            .bg(pal.button)
                            .border_color(pal.field_border)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.modal = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Self::btn("review-confirm", confirm_label, pal)
                            .bg(pal.danger)
                            .border_color(pal.field_border)
                            .on_click(cx.listener(|this, _, _, cx| this.start_clean(cx))),
                    ),
            )
    }

    fn first_run_modal(&self, pal: &Palette, cx: &mut Context<Self>) -> Div {
        let perm = self.prefs.safety.removal_method == RemovalMethod::PermanentDelete;
        shell(
            "Set up Project Cleaner",
            IconName::Folder,
            620.0,
            470.0,
            pal,
            cx,
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .p_4()
                .flex()
                .flex_col()
                .gap_2()
                .child(section("FIRST RUN · STANDALONE DESKTOP UTILITY", pal))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(16.0))
                        .text_color(pal.ink_strong)
                        .font_weight(FontWeight::BOLD)
                        .child("Reclaim disk space across your Unity projects"),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(pal.ink_muted)
                        .child("Choose the folders to scan for Unity projects."),
                )
                .child(div().flex().gap_2().children(
                    ["Safe caches first", "Guarded package removal"].map(|title| {
                        div()
                            .flex_1()
                            .p_3()
                            .bg(pal.hover)
                            .border_1()
                            .border_color(pal.divider)
                            .child(title)
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .border_1()
                        .border_color(pal.divider)
                        .p_2()
                        .child(section("SCAN ROOT & SAFETY DEFAULTS", pal))
                        .child(
                            div().flex_shrink_0().flex().child(
                                Self::btn("first-add", "+ Add Scan Folder…", pal)
                                    .bg(pal.button)
                                    .border_color(pal.field_border)
                                    .on_click(cx.listener(|this, _, _, cx| this.add_folder(cx))),
                            ),
                        )
                        .child(self.roots_list("first-roots", 65.0, pal, cx))
                        .child(section("Remove To", pal))
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .gap_2()
                                .child(
                                    Self::btn("first-recycle", "Recycle Bin", pal)
                                        .bg(if !perm { pal.accent } else { pal.button })
                                        .border_color(pal.field_border)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.prefs.safety.removal_method =
                                                RemovalMethod::RecycleBin;
                                            this.save();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Self::btn("first-perm", "Permanent", pal)
                                        .bg(if perm { pal.accent } else { pal.button })
                                        .border_color(pal.field_border)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.prefs.safety.removal_method =
                                                RemovalMethod::PermanentDelete;
                                            this.save();
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(note("Project source files are never deleted.", pal)),
        )
        .child(
            footer(pal)
                .child(
                    Self::btn("first-skip", "Skip for now", pal)
                        .bg(gpui::transparent_black())
                        .border_color(gpui::transparent_black())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = None;
                            cx.notify();
                        })),
                )
                .child(div().flex_1())
                .child(
                    Self::btn("first-start", "Start Scanning", pal)
                        .bg(pal.accent)
                        .border_color(pal.field_border)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = None;
                            this.save();
                            this.rescan(cx);
                        })),
                ),
        )
    }
}
