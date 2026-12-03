//! Modal identifiers. Rendering lives in `app::modal_views` because the
//! modals are interactive and mutate the cleaner state.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanerPreferencesTab {
    General,
    Scanning,
    Safety,
    Shortcuts,
    About,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CleanerModal {
    Preferences(CleanerPreferencesTab),
    ReviewClean,
    CleanResult,
    FirstRunSetup,
}
