use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
pub type ExtractionPrefs = crate::package::ExtractOptions;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    UnityDarkClassic,
    AppUiDark,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralPrefs {
    pub theme: ThemeMode,
    pub last_directory: Option<PathBuf>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PreviewDiffPrefs {
    pub show_previews: bool,
    pub show_identical: bool,
}
impl Default for PreviewDiffPrefs {
    fn default() -> Self {
        Self {
            show_previews: true,
            show_identical: true,
        }
    }
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutBinding {
    pub action: String,
    pub keystroke: String,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct RecentPackageEntry {
    pub path: PathBuf,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppPreferences {
    pub general: GeneralPrefs,
    pub extraction: ExtractionPrefs,
    pub preview_diff: PreviewDiffPrefs,
    pub shortcuts: Vec<ShortcutBinding>,
    pub recent_packages: Vec<RecentPackageEntry>,
}
impl AppPreferences {
    pub fn config_path() -> Result<PathBuf> {
        #[cfg(windows)]
        let base = PathBuf::from(env::var_os("APPDATA").context("APPDATA unset")?);
        #[cfg(not(windows))]
        let base = PathBuf::from(env::var_os("HOME").context("HOME unset")?).join(".config");
        Ok(base.join("UnityExplorer/package-explorer.json"))
    }
    pub fn load() -> Result<Self> {
        Self::load_from(&Self::config_path()?)
    }
    pub fn save(&self) -> Result<()> {
        self.save_to(&Self::config_path()?)
    }
    pub fn load_from(path: &Path) -> Result<Self> {
        match fs::File::open(path) {
            Ok(f) => Ok(serde_json::from_reader(f)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    pub fn save_to(&self, path: &Path) -> Result<()> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut tmp, self)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
}
