use crate::rules::*;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanOptions {
    pub max_depth: usize,
    pub include_hidden: bool,
    pub follow_symlinks: bool,
    pub stale_months: u32,
    pub exclude_rules: Vec<ExcludeRule>,
}
impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            max_depth: 12,
            include_hidden: false,
            follow_symlinks: false,
            stale_months: 6,
            exclude_rules: vec![],
        }
    }
}
#[derive(Clone, Debug)]
pub struct ProjectScan {
    pub path: PathBuf,
    pub open: bool,
    pub stale: bool,
    pub targets: Vec<CleanupTarget>,
}
fn check(c: &AtomicBool) -> io::Result<()> {
    if c.load(Ordering::Relaxed) {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}
type Size = (u64, SystemTime);
type Measured = io::Result<Option<Size>>;

fn combine(left: Option<Size>, right: Option<Size>) -> Option<Size> {
    left.zip(right)
        .map(|((a, x), (b, y))| (a.saturating_add(b), x.max(y)))
}

fn measure(
    path: &Path,
    meta: fs::Metadata,
    depth: usize,
    links: &[PathBuf],
    cached: &HashMap<PathBuf, Size>,
    c: &AtomicBool,
    opt: &ScanOptions,
) -> Measured {
    check(c)?;
    if let Some(size) = cached.get(path) {
        return Ok(Some(*size));
    }
    if opt.exclude_rules.iter().any(|r| r.matches(path)) {
        return Ok(None);
    }
    if linked(&meta) {
        if !opt.follow_symlinks {
            return Ok(Some((0, SystemTime::UNIX_EPOCH)));
        }
        let dest = fs::canonicalize(path)?;
        if path.starts_with(&dest) || links.contains(&dest) {
            return Ok(Some((0, SystemTime::UNIX_EPOCH)));
        }
        let mut chain = links.to_vec();
        chain.push(dest.clone());
        return measure(&dest, fs::metadata(&dest)?, depth, &chain, cached, c, opt);
    }
    let stamp = meta.modified()?;
    if !meta.is_dir() {
        return Ok(Some((meta.len(), stamp)));
    }
    let visit =
        |e: fs::DirEntry| measure(&e.path(), e.metadata()?, depth + 1, links, cached, c, opt);
    let entries = fs::read_dir(path)?;
    let mut total = Some((0, stamp));
    if depth == 0 {
        let children = entries
            .map(|e| {
                check(c)?;
                e
            })
            .collect::<io::Result<Vec<_>>>()?;
        return children
            .into_par_iter()
            .map(visit)
            .try_reduce(|| total, |a, b| Ok(combine(a, b)));
    }
    for entry in entries {
        total = combine(total, visit(entry?)?);
        if total.is_none() {
            break;
        }
    }
    Ok(total)
}

fn scan(root: &PathBuf, opt: &ScanOptions, cancel: &AtomicBool) -> io::Result<ProjectScan> {
    let mut targets = vec![];
    let stale = fs::metadata(root.join("ProjectSettings/ProjectVersion.txt"))
        .or_else(|_| fs::metadata(root))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age.as_secs() >= u64::from(opt.stale_months) * 30 * 86400);
    let mut cached = HashMap::new();
    for (path, kind, tier) in candidates(root) {
        check(cancel)?;
        let measured = fs::symlink_metadata(&path)
            .and_then(|m| measure(&path, m, 0, &[], &cached, cancel, opt));
        if let Ok(Some((bytes, time))) = measured {
            if !opt.follow_symlinks {
                cached.insert(path.clone(), (bytes, time));
            }
            targets.push(CleanupTarget {
                project: root.clone(),
                path,
                kind,
                tier,
                bytes,
            });
        }
    }
    check(cancel)?;
    targets.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ProjectScan {
        open: is_open_in_unity(root),
        path: root.clone(),
        stale,
        targets,
    })
}

pub fn scan_projects(
    roots: &[PathBuf],
    opt: &ScanOptions,
    cancel: &AtomicBool,
    mut progress: impl FnMut(&Path),
) -> io::Result<Vec<ProjectScan>> {
    use std::collections::HashSet;
    let mut work = vec![];
    let mut seen = HashSet::new();
    let mut projects = vec![];
    for p in roots {
        check(cancel)?;
        if opt.exclude_rules.iter().any(|r| r.matches(p)) {
            continue;
        }
        if !opt.follow_symlinks && fs::symlink_metadata(p).is_ok_and(|m| linked(&m)) {
            continue;
        }
        if let Ok(p) = fs::canonicalize(p) {
            work.push(p);
        }
    }
    for depth in 0..=opt.max_depth {
        work.retain(|p| seen.insert(p.clone()));
        if work.is_empty() {
            break;
        }
        for p in &work {
            check(cancel)?;
            progress(p);
        }
        let wave = work
            .par_iter()
            .map(|p| -> io::Result<_> {
                check(cancel)?;
                if looks_like_unity_project(p) {
                    return Ok((Some(p.clone()), vec![]));
                }
                let mut children = vec![];
                if depth < opt.max_depth {
                    for e in fs::read_dir(p).into_iter().flatten().flatten() {
                        check(cancel)?;
                        if !opt.include_hidden && e.file_name().to_string_lossy().starts_with('.') {
                            continue;
                        }
                        let path = e.path();
                        if opt.exclude_rules.iter().any(|r| r.matches(&path)) {
                            continue;
                        }
                        let Ok(m) = e.metadata() else {
                            continue;
                        };
                        if linked(&m) {
                            if opt.follow_symlinks
                                && path.is_dir()
                                && let Ok(dest) = fs::canonicalize(path)
                            {
                                children.push(dest);
                            }
                        } else if m.is_dir() {
                            children.push(path);
                        }
                    }
                }
                Ok((None, children))
            })
            .collect::<io::Result<Vec<_>>>()?;
        work.clear();
        for (project, children) in wave {
            projects.extend(project);
            work.extend(children);
        }
    }
    projects.sort();
    check(cancel)?;
    projects.par_iter().map(|p| scan(p, opt, cancel)).collect()
}
fn select(projects: &[ProjectScan], kind: TargetKind) -> Vec<CleanupTarget> {
    projects
        .iter()
        .flat_map(|p| p.targets.iter())
        .filter(|t| t.kind == kind)
        .cloned()
        .collect()
}
pub fn caches_only(p: &[ProjectScan]) -> Vec<CleanupTarget> {
    select(p, TargetKind::Cache)
}
pub fn unused_packages(p: &[ProjectScan]) -> Vec<CleanupTarget> {
    select(p, TargetKind::UnusedPackage)
}
pub fn build_outputs(p: &[ProjectScan]) -> Vec<CleanupTarget> {
    select(p, TargetKind::BuildOutput)
}
