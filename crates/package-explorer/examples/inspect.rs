//! Read a local package and preview supported files without starting the GUI.
use std::{path::PathBuf, sync::atomic::AtomicBool};
use unity_package_explorer::{package::Package, preview};

fn main() -> anyhow::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .expect("Pass a package path.");
    let cancel = AtomicBool::new(false);
    let package = Package::open(&path, &cancel, |_| {})?;
    let mut texts = 0;
    let mut images = 0;
    for asset in &package.assets {
        let preview = preview::load(&package, asset, &cancel)?;
        texts += usize::from(preview.text.is_some());
        images += usize::from(preview.image.is_some());
    }
    println!(
        "{}: {} assets, {} folders, {} text previews, {} image previews",
        path.display(),
        package.assets.len(),
        package.folders.len(),
        texts,
        images
    );
    Ok(())
}
