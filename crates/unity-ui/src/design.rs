use gpui::{Hsla, rgb};
use gpui_component::{Theme, ThemeMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Variant {
    #[default]
    UnityDarkClassic,
    AppUiDark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Accent,
    Success,
    Warning,
    Danger,
    Neutral,
}

#[derive(Clone, Copy)]
pub struct Palette {
    // Legacy fields (kept for existing views).
    pub surface: Hsla,
    pub sidebar: Hsla,
    pub content: Hsla,
    pub raised: Hsla,
    pub line: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub selected: Hsla,
    // Unity Dark-Skin fields.
    pub window: Hsla,
    pub panel: Hsla,
    pub tabbar: Hsla,
    pub field: Hsla,
    pub field_border: Hsla,
    pub divider: Hsla,
    pub button: Hsla,
    pub button_hover: Hsla,
    pub hover: Hsla,
    pub ink: Hsla,
    pub ink_strong: Hsla,
    pub ink_muted: Hsla,
    pub ink_dim: Hsla,
    pub accent_hover: Hsla,
    pub selection: Hsla,
    pub selection_muted: Hsla,
    pub pane_nav: Hsla,
    pub pane_content: Hsla,
    pub pane_header: Hsla,
    pub toolbar: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
}

impl Palette {
    /// Foreground (text/dot) colour for a badge/tag tone.
    pub fn tone(&self, tone: Tone) -> Hsla {
        match tone {
            Tone::Accent => self.accent,
            Tone::Success => self.success,
            Tone::Warning => self.warning,
            Tone::Danger => self.danger,
            Tone::Neutral => self.ink_muted,
        }
    }
    /// Badge background: the tone colour at low alpha.
    pub fn tone_bg(&self, tone: Tone) -> Hsla {
        let mut c = self.tone(tone);
        c.a = 0.18;
        c
    }
    /// Badge border: the tone colour at medium alpha.
    pub fn tone_border(&self, tone: Tone) -> Hsla {
        let mut c = self.tone(tone);
        c.a = 0.45;
        c
    }
    pub fn is_dark(&self) -> bool {
        self.window.l < 0.5
    }
}

#[allow(clippy::too_many_arguments)]
fn build(v: [u32; 24]) -> Palette {
    let c = |x: u32| Hsla::from(rgb(x));
    let [
        window,
        panel,
        _surface,
        tabbar,
        field,
        field_border,
        divider,
        button,
        button_hover,
        hover,
        ink,
        ink_strong,
        ink_muted,
        ink_dim,
        accent,
        accent_hover,
        selection,
        selection_muted,
        pane_nav,
        pane_content,
        pane_header,
        toolbar,
        success,
        warning,
    ] = v;
    Palette {
        surface: c(window),
        sidebar: c(pane_nav),
        content: c(pane_content),
        raised: c(button),
        line: c(divider),
        text: c(ink),
        muted: c(ink_muted),
        accent: c(accent),
        selected: c(selection),
        window: c(window),
        panel: c(panel),
        tabbar: c(tabbar),
        field: c(field),
        field_border: c(field_border),
        divider: c(divider),
        button: c(button),
        button_hover: c(button_hover),
        hover: c(hover),
        ink: c(ink),
        ink_strong: c(ink_strong),
        ink_muted: c(ink_muted),
        ink_dim: c(ink_dim),
        accent_hover: c(accent_hover),
        selection: c(selection),
        selection_muted: c(selection_muted),
        pane_nav: c(pane_nav),
        pane_content: c(pane_content),
        pane_header: c(pane_header),
        toolbar: c(toolbar),
        success: c(success),
        warning: c(warning),
        danger: c(0),
    }
}

pub fn palette_for(variant: Variant) -> Palette {
    let c = |x: u32| Hsla::from(rgb(x));
    let (arr, danger) = match variant {
        Variant::UnityDarkClassic => (
            [
                0x383838, 0x3C3C3C, 0x464646, 0x282828, 0x2A2A2A, 0x212121, 0x232323, 0x585858,
                0x676767, 0x454545, 0xD2D2D2, 0xEEEEEE, 0xA8A8A8, 0x7A7A7A, 0x3A79BB, 0x4A8AD0,
                0x2C5D87, 0x33475A, 0x2E2E2E, 0x333333, 0x414141, 0x3A3A3A, 0x7DBB4F, 0xE8B32A,
            ],
            0xE0574C,
        ),
        Variant::AppUiDark => (
            [
                0x1F1F1F, 0x262626, 0x2E2E2E, 0x181818, 0x161616, 0x3A3A3A, 0x333333, 0x3A3A3A,
                0x474747, 0x2C2C2C, 0xEDEDED, 0xF5F5F5, 0xA3A3A3, 0x6E6E6E, 0x2F7CF6, 0x4A8FFF,
                0x1E3A66, 0x1B2E4B, 0x1A1A1A, 0x222222, 0x2A2A2A, 0x242424, 0x4CC38A, 0xF2B33D,
            ],
            0xF0645A,
        ),
        Variant::Light => (
            [
                0xF5F9FC, 0xEEF4F8, 0xFFFFFF, 0xE3EFF7, 0xFFFFFF, 0xDCE5EC, 0xDCE5EC, 0xD2E6F3,
                0xC4DCEC, 0xE6F0F7, 0x203342, 0x0F1D29, 0x718391, 0x9AA9B4, 0x0078D4, 0x1A8AE6,
                0xDCEEFD, 0xE8F2FB, 0xE3EFF7, 0xFFFFFF, 0xEAF2F8, 0xF0F6FA, 0x2E8B57, 0xB7791F,
            ],
            0xD13438,
        ),
    };
    let mut p = build(arr);
    p.danger = c(danger);
    p
}

/// Cleanup-action safety level shown in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Safety {
    Safe,
    Review,
    Mixed,
    Destructive,
}

/// Maps a safety level to its badge tone.
pub fn safety_tone(safety: Safety) -> Tone {
    match safety {
        Safety::Safe => Tone::Success,
        Safety::Review | Safety::Mixed => Tone::Warning,
        Safety::Destructive => Tone::Danger,
    }
}

/// Picks the variant from the dark flag and the preferred dark variant.
pub fn variant(dark: bool, preferred_dark: Variant) -> Variant {
    if dark && preferred_dark != Variant::Light {
        preferred_dark
    } else if dark {
        Variant::UnityDarkClassic
    } else {
        Variant::Light
    }
}

pub fn theme(variant: Variant, window: Option<&mut gpui::Window>, cx: &mut gpui::App) {
    Theme::change(
        if variant != Variant::Light {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        window,
        cx,
    );
    let p = palette_for(variant);
    let theme = Theme::global_mut(cx);
    theme.font_family = "Segoe UI".into();
    theme.font_size = gpui::px(13.0);
    theme.radius = gpui::px(5.0);
    theme.colors.background = p.sidebar;
    theme.colors.foreground = p.text;
    theme.colors.primary = p.accent;
    theme.colors.primary_foreground = gpui::rgb(0xffffff).into();
    theme.colors.accent = p.selected;
    theme.colors.accent_foreground = p.text;
    theme.colors.border = p.line;
    theme.colors.input = p.line;
    theme.colors.selection = p.selected;
    theme.colors.popover = p.content;
    theme.colors.popover_foreground = p.text;
}
