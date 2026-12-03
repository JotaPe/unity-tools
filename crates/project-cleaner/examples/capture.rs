use std::path::PathBuf;

const MODES: &str = "demo prefs-general prefs-scanning prefs-safety prefs-shortcuts prefs-about review-clean first-run clean-result clean-cancelled";

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (mode, output) = match args.as_slice() {
        [folder, output] => (folder, output),
        [flag, folder, output] if flag == "--demo" && folder == "-" => (flag, output),
        _ => {
            eprintln!(
                "Usage: capture MODE|FOLDER OUTPUT.png | capture --demo - OUTPUT.png\nModes: {MODES}"
            );
            std::process::exit(2);
        }
    };
    unity_project_cleaner::app::run_qa(mode.clone(), PathBuf::from(output));
}
