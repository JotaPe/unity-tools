use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafetyTier {
    Safe,
    Review,
    Destructive,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    Cache,
    BuildOutput,
    IdeFiles,
    UnusedPackage,
}
#[derive(Clone, Debug)]
pub struct CleanupTarget {
    pub project: PathBuf,
    pub path: PathBuf,
    pub kind: TargetKind,
    pub tier: SafetyTier,
    pub bytes: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExcludeKind {
    Glob,
    Path,
    Regex,
    Substring,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExcludeRule {
    pub kind: ExcludeKind,
    pub pattern: String,
    #[serde(default = "enabled_default")]
    pub enabled: bool,
}
fn enabled_default() -> bool {
    true
}
impl ExcludeRule {
    pub fn new(kind: ExcludeKind, pattern: impl Into<String>) -> Self {
        Self {
            kind,
            pattern: pattern.into(),
            enabled: true,
        }
    }
    pub fn matches(&self, path: &Path) -> bool {
        if !self.enabled {
            return false;
        }
        let s = path.to_string_lossy().replace('\\', "/");
        match self.kind {
            ExcludeKind::Path => path.starts_with(&self.pattern),
            ExcludeKind::Substring => s.to_lowercase().contains(&self.pattern.to_lowercase()),
            ExcludeKind::Glob => glob::Pattern::new(&self.pattern).is_ok_and(|p| {
                p.matches(&s)
                    || path
                        .file_name()
                        .is_some_and(|n| p.matches(&n.to_string_lossy()))
            }),
            ExcludeKind::Regex => regex::Regex::new(&self.pattern).is_ok_and(|r| r.is_match(&s)),
        }
    }
}
pub fn looks_like_unity_project(p: &Path) -> bool {
    p.join("Assets").is_dir() && p.join("ProjectSettings").is_dir()
}
pub fn is_open_in_unity(p: &Path) -> bool {
    !matches!(fs::symlink_metadata(p.join("Temp/UnityLockfile")),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}
pub(crate) fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.is_symlink()
}
fn json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}
fn keys(v: &Value, out: &mut HashSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                out.insert(k.to_lowercase());
                keys(v, out)
            }
        }
        Value::Array(a) => {
            for v in a {
                keys(v, out)
            }
        }
        _ => {}
    }
}
pub(crate) fn candidates(root: &Path) -> Vec<(PathBuf, TargetKind, SafetyTier)> {
    use SafetyTier::*;
    use TargetKind::*;
    let mut out = vec![];
    for e in fs::read_dir(root).into_iter().flatten().flatten() {
        let p = e.path();
        let Ok(m) = fs::symlink_metadata(&p) else {
            continue;
        };
        if linked(&m) {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        let pair = match (name.as_str(), m.is_dir()) {
            ("library" | "temp" | "logs" | "obj", true) => Some((Cache, Safe)),
            (".vs", true) => Some((IdeFiles, Safe)),
            ("build" | "builds", true) => Some((BuildOutput, Review)),
            (_, false) if m.is_file() && (name.ends_with(".csproj") || name.ends_with(".sln")) => {
                Some((IdeFiles, Safe))
            }
            _ => None,
        };
        if let Some((k, t)) = pair {
            out.push((p, k, t))
        }
    }
    let dir = root.join("Packages");
    if fs::symlink_metadata(&dir).is_ok_and(|m| !linked(&m)) {
        let manifest = json(&dir.join("manifest.json"));
        let deps = manifest
            .as_ref()
            .and_then(|v| v["dependencies"].as_object());
        let mut vpm = HashSet::new();
        let vp = dir.join("vpm-manifest.json");
        let vjson = json(&vp);
        let valid_vpm = !vp.exists() || vjson.is_some();
        if let Some(v) = vjson {
            keys(&v, &mut vpm)
        }
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if !fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir() && !linked(&m)) {
                continue;
            }
            let folder = e.file_name().to_string_lossy().to_lowercase();
            let pkg = json(&p.join("package.json"));
            let id = pkg
                .as_ref()
                .and_then(|v| v["name"].as_str())
                .unwrap_or("")
                .to_lowercase();
            if folder.contains("vpm-resolver") || id.contains("vpm-resolver") {
                continue;
            }
            let referenced = deps.is_some_and(|d| {
                d.iter().any(|(k, v)| {
                    k.eq_ignore_ascii_case(&id)
                        || k.eq_ignore_ascii_case(&folder)
                        || v.as_str()
                            .and_then(|s| s.strip_prefix("file:"))
                            .and_then(|s| fs::canonicalize(dir.join(s)).ok())
                            .is_some_and(|v| Some(v) == fs::canonicalize(&p).ok())
                })
            });
            if vpm.contains(&folder)
                || vpm.contains(&id)
                || (!referenced && valid_vpm && deps.is_some() && !id.is_empty())
            {
                out.push((p, UnusedPackage, Review))
            }
        }
    }
    out
}
