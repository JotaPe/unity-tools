#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use unity_package_explorer::{
    package::{Package, extract_here_destination},
    preferences::AppPreferences,
};

fn run_extract_here(path: &Path, smart_folder: bool) -> anyhow::Result<()> {
    let dest = extract_here_destination(path)
        .ok_or_else(|| anyhow::anyhow!("Cannot determine parent folder for {}", path.display()))?;
    let cancel = AtomicBool::new(false);
    let package = Package::open(path, &cancel, |_| {})?;
    let ids: Vec<usize> = (0..package.assets.len()).collect();
    let mut options = AppPreferences::load().unwrap_or_default().extraction;
    options.smart_folder = smart_folder;
    let report = package.extract_with_options(&ids, &dest, &options, &cancel, |_| {})?;
    if !report.errors.is_empty() {
        anyhow::bail!("{}", report.errors.join("\n"));
    }
    Ok(())
}

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [flag, file] if flag == "--extract-here" || flag == "--extract-here-smart" => {
            let smart = flag == "--extract-here-smart";
            let path = PathBuf::from(file);
            if let Err(err) = run_extract_here(&path, smart) {
                eprintln!("Extract Here failed: {err:#}");
                std::process::exit(1);
            }
        }
        [file, ..] => {
            unity_package_explorer::app::run(Some(PathBuf::from(file)));
        }
        [] => {
            unity_package_explorer::app::run(None);
        }
    }
}
