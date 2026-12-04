use gpui::{px, size};
use std::path::PathBuf;

const MODES: &str = "overview list grid search selection metadata image empty error light dark \
keyboard context context-folder context-multi extract extracting packing pack-done \
prefs-general prefs-extraction prefs-shortcuts prefs-about pack-folder recent first-run regen-guids";

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    assert_eq!(
        args.len(),
        3,
        "Usage: capture STATE PACKAGE_OR_DASH OUTPUT.png\nStates: {MODES}"
    );
    let source = (args[1] != "-").then(|| PathBuf::from(&args[1]));
    let dimensions = if args[0].starts_with("small") {
        size(px(720.), px(480.))
    } else {
        size(px(1200.), px(780.))
    };
    unity_package_explorer::app::launch(
        source,
        dimensions,
        Some((args[0].clone(), PathBuf::from(&args[2]))),
    );
}
