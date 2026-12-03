use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::tempdir;
use unity_project_cleaner::{cleaner::*, rules::*, scanner::*};
fn fixture() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("Game");
    for d in ["Assets", "ProjectSettings", "Library", "Packages/demo"] {
        fs::create_dir_all(root.join(d)).unwrap()
    }
    fs::write(root.join("Library/cache"), b"cache").unwrap();
    fs::write(
        root.join("Packages/manifest.json"),
        r#"{"dependencies":{}}"#,
    )
    .unwrap();
    fs::write(
        root.join("Packages/demo/package.json"),
        r#"{"name":"com.demo"}"#,
    )
    .unwrap();
    (tmp, root)
}
/// Adds a second cache target (`Logs`) holding `files` entries.
fn logs(root: &Path, files: usize) {
    fs::create_dir_all(root.join("Logs")).unwrap();
    for i in 0..files {
        fs::write(root.join("Logs").join(format!("log{i}.txt")), b"log").unwrap();
    }
}
/// Number of entries anywhere below `dir` (0 if it is gone).
fn count_entries(dir: &Path) -> usize {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .fold(0, |n, e| {
            n + 1
                + if e.path().is_dir() {
                    count_entries(&e.path())
                } else {
                    0
                }
        })
}
fn permanent() -> CleanOptions {
    CleanOptions {
        removal_method: RemovalMethod::PermanentDelete,
    }
}
fn scan(p: PathBuf) -> Vec<ProjectScan> {
    scan_projects(&[p], &Default::default(), &AtomicBool::new(false), |_| {}).unwrap()
}
#[test]
fn discovery_stops_at_project_root() {
    let (tmp, project) = fixture();
    for folder in ["Assets/Example", "Packages/demo/Samples~/Example"] {
        for marker in ["Assets", "ProjectSettings"] {
            fs::create_dir_all(project.join(folder).join(marker)).unwrap();
        }
    }
    let projects = scan(tmp.path().into());
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].path, fs::canonicalize(project).unwrap());
}

#[test]
fn detection_and_lock() {
    let (tmp, p) = fixture();
    assert!(!looks_like_unity_project(tmp.path()));
    assert!(looks_like_unity_project(&p));
    assert_eq!(scan(tmp.path().into()).len(), 1);
    assert!(!is_open_in_unity(&p));
    fs::create_dir(p.join("Temp")).unwrap();
    fs::write(p.join("Temp/UnityLockfile"), []).unwrap();
    assert!(is_open_in_unity(&p));
    // An open project is only flagged, never skipped.
    let projects = scan(p.clone());
    assert!(projects[0].open);
    let chosen = caches_only(&projects);
    assert!(chosen.iter().any(|t| t.path.ends_with("Library")));
    let report = clean_selected(&chosen, &permanent());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(!report.cancelled);
    assert!(!p.join("Library").exists());
}
#[test]
fn excludes() {
    let (_t, p) = fixture();
    for (kind, pattern) in [
        (ExcludeKind::Glob, "Lib*".into()),
        (ExcludeKind::Substring, "ibr".into()),
        (ExcludeKind::Regex, "L.brar[y]$".into()),
        (
            ExcludeKind::Path,
            p.join("Library").to_string_lossy().into_owned(),
        ),
    ] {
        assert!(ExcludeRule::new(kind, pattern).matches(&p.join("Library")))
    }
    let opts = ScanOptions {
        exclude_rules: vec![ExcludeRule::new(ExcludeKind::Glob, "cache")],
        ..Default::default()
    };
    let s = scan_projects(&[p], &opts, &AtomicBool::new(false), |_| {}).unwrap();
    assert!(caches_only(&s).is_empty());
    assert!(s[0].targets.iter().all(|t| t.path != s[0].path));
}
#[test]
fn project_sources_are_never_deleted() {
    let (_tmp, root) = fixture();
    fs::write(root.join("Assets/source.cs"), b"source").unwrap();
    fs::write(root.join("ProjectSettings/settings.asset"), b"settings").unwrap();
    let options = permanent();
    for path in [
        root.clone(),
        root.join("Assets"),
        root.join("ProjectSettings"),
        root.join("Assets/source.cs"),
    ] {
        let target = CleanupTarget {
            project: root.clone(),
            path: path.clone(),
            kind: TargetKind::Cache,
            tier: SafetyTier::Safe,
            bytes: 0,
        };
        let report = clean_selected(&[target], &options);
        assert!(report.removed.is_empty(), "{}", path.display());
        assert_eq!(report.errors.len(), 1, "{}", path.display());
        assert!(path.exists());
    }
}

#[test]
fn delete_removes_only_caches() {
    let (_tmp, p) = fixture();
    let c = caches_only(&scan(p.clone()));
    assert!(p.join("Library/cache").exists());
    let r = clean_selected(&c, &permanent());
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.bytes, 5);
    assert!(!p.join("Library").exists());
    assert!(p.join("Assets").is_dir());
}
#[test]
fn vpm_name_and_resolver_protection() {
    let (_tmp, p) = fixture();
    fs::create_dir_all(p.join("Packages/com.vpm-resolver")).unwrap();
    fs::write(
        p.join("Packages/vpm-manifest.json"),
        r#"{"locked":{"com.demo":{},"com.vpm-resolver":{}}}"#,
    )
    .unwrap();
    fs::write(
        p.join("Packages/manifest.json"),
        r#"{"dependencies":{"com.demo":"1","unrelated":"2"}}"#,
    )
    .unwrap();
    let chosen = unused_packages(&scan(p.clone()));
    assert_eq!(chosen.len(), 1);
    assert!(chosen[0].path.ends_with("demo"));
    let r = clean_selected(&chosen, &permanent());
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(!p.join("Packages/demo").exists());
    assert!(p.join("Packages/com.vpm-resolver").is_dir());
}
#[test]
fn referenced_package_and_cancel() {
    let (_tmp, p) = fixture();
    fs::write(
        p.join("Packages/manifest.json"),
        r#"{"dependencies":{"com.demo":"file:demo"}}"#,
    )
    .unwrap();
    assert!(unused_packages(&scan(p.clone())).is_empty());
    assert!(scan_projects(&[p], &Default::default(), &AtomicBool::new(true), |_| {}).is_err());
}

#[test]
fn display_path_strips_windows_verbatim_prefixes() {
    assert_eq!(
        display_path(std::path::Path::new(r"\\?\A:\Unity\MyProj\Library")),
        r"A:\Unity\MyProj\Library"
    );
    assert_eq!(
        display_path(std::path::Path::new(r"\\?\UNC\server\share\Unity")),
        r"\\server\share\Unity"
    );
}

#[test]
fn clean_reports_progress() {
    let (_tmp, p) = fixture();
    let targets = unused_packages(&scan(p.clone()));
    let mut seen = Vec::new();
    let report = clean_selected_with_progress(
        &targets,
        &permanent(),
        &AtomicBool::new(false),
        |done, total, path| seen.push((done, total, path.to_path_buf())),
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.removed.len(), 1);
    assert!(!report.cancelled);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0, 1);
    assert_eq!(seen[0].1, 1);
}

#[test]
fn cancel_before_start_removes_nothing() {
    let (_tmp, p) = fixture();
    let targets = caches_only(&scan(p.clone()));
    assert!(!targets.is_empty());
    let cancel = AtomicBool::new(true);
    let report = clean_selected_with_progress(&targets, &permanent(), &cancel, |_, _, _| {
        panic!("no target should be started")
    });
    assert!(report.removed.is_empty());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(report.cancelled);
    assert!(p.join("Library/cache").exists());
}

#[test]
fn cancel_when_the_second_target_starts_leaves_the_rest() {
    let (_tmp, p) = fixture();
    logs(&p, 1);
    let targets = caches_only(&scan(p.clone()));
    assert!(targets.len() >= 2);
    let cancel = AtomicBool::new(false);
    // Raised when the second target is announced: it never starts.
    let report = clean_selected_with_progress(&targets, &permanent(), &cancel, |done, _, _| {
        if done == 2 {
            cancel.store(true, Ordering::Relaxed)
        }
    });
    assert_eq!(report.removed.len(), 1, "{:?}", report.removed);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(report.cancelled);
    assert!(!report.removed[0].exists());
    for t in &targets {
        assert!(
            t.path.exists() || report.removed.iter().any(|r| r == &t.path),
            "{}",
            t.path.display()
        );
    }
}

#[test]
fn cancel_during_permanent_delete_reports_partial_deletion() {
    let (_tmp, p) = fixture();
    let sub = p.join("Logs/sub");
    fs::create_dir_all(&sub).unwrap();
    for name in ["a.txt", "b.txt"] {
        fs::write(sub.join(name), b"log").unwrap();
    }
    fs::write(p.join("Logs/c.txt"), b"log").unwrap();
    // Filler keeps the deletion running long enough for the watcher below to
    // raise the flag between two children.
    for i in 0..2000 {
        fs::write(sub.join(format!("fill{i}.txt")), b"log").unwrap();
    }
    let targets: Vec<_> = caches_only(&scan(p.clone()))
        .into_iter()
        .filter(|t| t.path.ends_with("Logs"))
        .collect();
    assert_eq!(targets.len(), 1);
    let total = count_entries(&p.join("Logs"));
    let cancel = AtomicBool::new(false);
    let logs_dir = p.join("Logs");
    let done = AtomicBool::new(false);
    let report = std::thread::scope(|s| {
        s.spawn(|| {
            // Cancel as soon as the walk has deleted anything.
            while !done.load(Ordering::Relaxed) {
                if count_entries(&logs_dir) < total {
                    cancel.store(true, Ordering::Relaxed);
                    return;
                }
            }
        });
        let report = clean_selected_with_progress(&targets, &permanent(), &cancel, |_, _, _| {});
        done.store(true, Ordering::Relaxed);
        report
    });
    assert!(report.removed.is_empty());
    assert_eq!(report.bytes, 0);
    assert_eq!(report.errors.len(), 1, "{:?}", report.errors);
    assert!(
        report.errors[0].contains("cancelled, partially deleted"),
        "{:?}",
        report.errors
    );
    assert!(report.cancelled);
    assert!(p.join("Logs").is_dir());
    assert!(count_entries(&p.join("Logs")) < total);
}

#[test]
fn cancel_after_the_last_target_is_not_reported() {
    let (_tmp, p) = fixture();
    logs(&p, 2);
    let targets = caches_only(&scan(p.clone()));
    let cancel = AtomicBool::new(false);
    let report = clean_selected_with_progress(&targets, &permanent(), &cancel, |_, _, _| {});
    // Nothing was abandoned, so a cancel arriving now changes nothing.
    cancel.store(true, Ordering::Relaxed);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.removed.len(), targets.len());
    assert!(!report.cancelled);
}

#[test]
fn permanent_delete_removes_read_only_files() {
    let (_tmp, p) = fixture();
    logs(&p, 1);
    let read_only = p.join("Logs/readonly.txt");
    fs::write(&read_only, b"log").unwrap();
    let mut perms = fs::metadata(&read_only).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&read_only, perms).unwrap();
    let targets: Vec<_> = caches_only(&scan(p.clone()))
        .into_iter()
        .filter(|t| t.path.ends_with("Logs"))
        .collect();
    assert_eq!(targets.len(), 1);
    let report = clean_selected(&targets, &permanent());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(!p.join("Logs").exists());
}

#[test]
fn worker_runs_clean_while_a_scan_is_queued() {
    use std::{sync::Arc, time::Duration};
    use unity_project_cleaner::worker::{Event, Work, Worker};
    let (tmp, p) = fixture();
    let targets = caches_only(&scan(p.clone()));
    let (worker, events) = Worker::spawn();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(event) = events.recv_blocking() {
            if tx.send(event).is_err() {
                break;
            }
        }
    });
    let recv = || {
        rx.recv_timeout(Duration::from_secs(20))
            .expect("worker event")
    };
    worker.send(Work::Scan {
        generation: 1,
        roots: vec![tmp.path().into()],
        options: Default::default(),
        cancel: Arc::new(AtomicBool::new(false)),
    });
    worker.send(Work::Clean {
        generation: 3,
        targets,
        options: permanent(),
        cancel: Arc::new(AtomicBool::new(false)),
    });
    let (mut progress, mut cleaned, mut scanned) = (0, None, false);
    while cleaned.is_none() || !scanned {
        match recv() {
            Event::CleanProgress { generation, .. } => {
                assert_eq!(generation, 3);
                progress += 1;
            }
            Event::Cleaned { generation, report } => {
                assert_eq!(generation, 3);
                cleaned = Some(report);
            }
            Event::Scanned { generation, result } => {
                assert_eq!(generation, 1);
                assert_eq!(result.unwrap().len(), 1);
                scanned = true;
            }
            Event::ScanProgress { .. } => {}
        }
    }
    let cleaned = cleaned.unwrap();
    assert!(cleaned.errors.is_empty(), "{:?}", cleaned.errors);
    assert_eq!(cleaned.removed.len(), 1);
    assert!(!cleaned.cancelled);
    assert_eq!(progress, 1);
    assert!(!p.join("Library").exists());
    assert!(p.join("Assets").is_dir());
}
