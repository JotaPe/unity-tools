use crate::rules::*;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemovalMethod {
    #[default]
    RecycleBin,
    PermanentDelete,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanOptions {
    pub removal_method: RemovalMethod,
}

#[derive(Debug, Default)]
pub struct CleanReport {
    pub removed: Vec<PathBuf>,
    pub errors: Vec<String>,
    pub bytes: u64,
    /// Set when the run abandoned work because its cancel flag was raised.
    /// A cancel arriving after the last target finished leaves this `false`.
    pub cancelled: bool,
}

/// Formats a path for display, stripping Windows verbatim (`\\?\` / `\\?\UNC\`) prefixes.
pub fn display_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        s.into_owned()
    }
}

type CandidateCache = HashMap<PathBuf, Vec<(PathBuf, TargetKind)>>;

fn cached_candidates<'a>(
    root: &Path,
    cache: &'a mut CandidateCache,
) -> &'a [(PathBuf, TargetKind)] {
    cache.entry(root.to_path_buf()).or_insert_with(|| {
        candidates(root)
            .into_iter()
            .map(|(p, k, _)| (fs::canonicalize(&p).unwrap_or(p), k))
            .collect()
    })
}

fn validate_with_cache(t: &CleanupTarget, cache: &mut CandidateCache) -> Result<()> {
    let root = fs::canonicalize(&t.project)?;
    ensure!(looks_like_unity_project(&root), "not a Unity project");
    let actual = fs::canonicalize(&t.path)?;
    ensure!(
        actual.starts_with(&root) && !linked(&fs::symlink_metadata(&t.path)?),
        "unsafe target"
    );
    ensure!(
        !looks_like_unity_project(&actual)
            && !actual.starts_with(root.join("Assets"))
            && !actual.starts_with(root.join("ProjectSettings")),
        "project source files are protected"
    );
    ensure!(
        cached_candidates(&root, cache)
            .iter()
            .any(|(p, k)| *k == t.kind && *p == actual),
        "target no longer matches cleanup rules"
    );
    Ok(())
}

/// Validated, de-duplicated targets plus the errors of the rejected ones.
struct Plan {
    targets: Vec<CleanupTarget>,
    errors: Vec<String>,
}

fn plan(selected: &[CleanupTarget], cache: &mut CandidateCache) -> Plan {
    let mut plan = Plan {
        targets: vec![],
        errors: vec![],
    };
    let mut ordered = selected.to_vec();
    ordered.sort_by_key(|t| t.path.components().count());
    for t in ordered {
        if plan.targets.iter().any(|a| t.path.starts_with(&a.path)) {
            continue;
        }
        match validate_with_cache(&t, cache) {
            Ok(()) => plan.targets.push(t),
            Err(e) => plan
                .errors
                .push(format!("{}: {e:#}", display_path(&t.path))),
        }
    }
    plan
}

/// Outcome of permanently removing one target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Removal {
    /// The target is gone.
    Completed,
    /// Cancellation was seen before anything had been deleted.
    CancelledBeforeAnyDeletion,
    /// Cancellation was seen after part of the target had been deleted.
    CancelledPartiallyDeleted,
}

/// Removes a regular (non-link) file. On Windows `remove_file` fails with
/// `PermissionDenied` for read-only files (`remove_dir_all` clears the
/// attribute itself, our walk has to), so clear it once and retry.
fn remove_regular_file(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let mut permissions = fs::metadata(path)?.permissions();
            #[expect(
                clippy::permissions_set_readonly_false,
                reason = "Windows: clear read-only before delete"
            )]
            permissions.set_readonly(false);
            fs::set_permissions(path, permissions)?;
            fs::remove_file(path)
        }
        r => r,
    }
}

/// Deletes `path` recursively without ever following links: a directory
/// symlink / junction is unlinked with `remove_dir`, a file link with
/// `remove_file`. `cancel` is checked before every child at every depth, so a
/// deep tree can be abandoned as quickly as a shallow one. `deleted` records
/// whether anything was removed. Returns `false` when the walk stopped
/// because of cancellation. IO errors carry the offending child's path.
fn remove_tree(path: &Path, cancel: &AtomicBool, deleted: &mut bool) -> Result<bool> {
    let m = fs::symlink_metadata(path)?;
    if linked(&m) {
        if m.is_dir() {
            fs::remove_dir(path)?
        } else {
            fs::remove_file(path)?
        }
        *deleted = true;
        return Ok(true);
    }
    if !m.is_dir() {
        remove_regular_file(path)?;
        *deleted = true;
        return Ok(true);
    }
    for entry in fs::read_dir(path)? {
        let child = entry?.path();
        if cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        if !remove_tree(&child, cancel, deleted).with_context(|| display_path(&child))? {
            return Ok(false);
        }
    }
    // Entries may have reappeared while we walked (Unity may be running).
    fs::remove_dir(path).with_context(|| format!("{} not emptied", display_path(path)))?;
    *deleted = true;
    Ok(true)
}

/// Permanently removes `path`, stopping as soon as `cancel` is raised.
fn remove_permanently(path: &Path, cancel: &AtomicBool) -> Result<Removal> {
    let mut deleted = false;
    if remove_tree(path, cancel, &mut deleted)? {
        Ok(Removal::Completed)
    } else if deleted {
        Ok(Removal::CancelledPartiallyDeleted)
    } else {
        Ok(Removal::CancelledBeforeAnyDeletion)
    }
}

pub fn clean_selected(selected: &[CleanupTarget], o: &CleanOptions) -> CleanReport {
    clean_selected_with_progress(selected, o, &AtomicBool::new(false), |_, _, _| {})
}

/// Removes `selected` with `o`, reporting progress before each target starts.
///
/// `progress(done, total, path)` is called once per target just before it is
/// removed: `done` is the **1-based index of the target being started** (not
/// the number of finished targets), `total` is the number of validated
/// targets and `path` is that target's path.
///
/// `report.cancelled` is set only where work was actually abandoned; a cancel
/// arriving after the last target finished leaves it `false`.
pub fn clean_selected_with_progress(
    selected: &[CleanupTarget],
    o: &CleanOptions,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, usize, &Path),
) -> CleanReport {
    let mut cache = CandidateCache::new();
    let plan = plan(selected, &mut cache);
    let mut r = CleanReport {
        errors: plan.errors,
        ..Default::default()
    };
    let total = plan.targets.len();
    for (idx, t) in plan.targets.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            r.cancelled = true;
            break;
        }
        progress(idx + 1, total, &t.path);
        let result = (|| -> Result<Removal> {
            validate_with_cache(&t, &mut cache)?;
            match o.removal_method {
                RemovalMethod::RecycleBin => {
                    trash::delete(&t.path)?;
                    Ok(Removal::Completed)
                }
                RemovalMethod::PermanentDelete => remove_permanently(&t.path, cancel),
            }
        })();
        match result {
            Ok(Removal::Completed) => {
                r.bytes = r.bytes.saturating_add(t.bytes);
                r.removed.push(t.path.clone());
            }
            Ok(Removal::CancelledBeforeAnyDeletion) => {
                r.cancelled = true;
                break;
            }
            Ok(Removal::CancelledPartiallyDeleted) => {
                r.errors.push(format!(
                    "{}: cancelled, partially deleted",
                    display_path(&t.path)
                ));
                r.cancelled = true;
                break;
            }
            Err(e) => r.errors.push(format!("{}: {e:#}", display_path(&t.path))),
        }
    }
    r
}
