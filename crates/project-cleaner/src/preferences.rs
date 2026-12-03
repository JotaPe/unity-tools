use crate::{cleaner::CleanOptions, scanner::ScanOptions};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    UnityDarkClassic,
    AppUiDark,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub roots: Vec<PathBuf>,
    pub theme: ThemeMode,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanerPreferences {
    pub general: General,
    pub scanning: ScanOptions,
    #[serde(alias = "safety_and_backups")]
    pub safety: CleanOptions,
    pub shortcuts: BTreeMap<String, String>,
}
pub fn preferences_path() -> PathBuf {
    let base = if cfg!(windows) {
        env::var_os("APPDATA").map(PathBuf::from)
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
    };
    base.unwrap_or_else(|| PathBuf::from("."))
        .join("UnityExplorer/project-cleaner.json")
}
impl CleanerPreferences {
    pub fn load() -> io::Result<Self> {
        match fs::read(preferences_path()) {
            Ok(b) => Ok(serde_json::from_slice(&b)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self) -> io::Result<()> {
        let p = preferences_path();
        fs::create_dir_all(p.parent().unwrap_or(Path::new(".")))?;
        let tmp = p.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, p)
    }
}
