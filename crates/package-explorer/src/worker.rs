use crate::{
    package::{
        ExtractOptions, ExtractProgress, ExtractReport, PackProgress, PackSummary, Package,
        Progress,
    },
    preview::{self, Preview},
};
use anyhow::Result;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool, mpsc},
    thread,
};

pub enum Work {
    Open {
        generation: u64,
        path: PathBuf,
        cancel: Arc<AtomicBool>,
    },
    Preview {
        generation: u64,
        request: u64,
        package: Arc<Package>,
        asset: usize,
        cancel: Arc<AtomicBool>,
    },
    Extract {
        generation: u64,
        package: Arc<Package>,
        assets: Vec<usize>,
        destination: PathBuf,
        include_meta: bool,
        cancel: Arc<AtomicBool>,
        reveal_when_done: Arc<AtomicBool>,
    },
    ExtractWithOptions {
        generation: u64,
        package: Arc<Package>,
        assets: Vec<usize>,
        destination: PathBuf,
        options: ExtractOptions,
        cancel: Arc<AtomicBool>,
        reveal_when_done: Arc<AtomicBool>,
    },
    Pack {
        generation: u64,
        source: PathBuf,
        output: PathBuf,
        include_meta: bool,
        include_tilde_folders: bool,
        cancel: Arc<AtomicBool>,
    },
    RegenerateGuids {
        generation: u64,
        package: Arc<Package>,
        plan: crate::guid::GuidPlan,
        options: crate::guid::RegenerateOptions,
        cancel: Arc<AtomicBool>,
    },
}

pub enum Event {
    OpenDialog(Option<PathBuf>),
    Destination {
        generation: u64,
        assets: Vec<usize>,
        path: Option<PathBuf>,
    },
    Progress {
        generation: u64,
        progress: Progress,
    },
    ExtractProgress {
        generation: u64,
        progress: ExtractProgress,
    },
    Opened {
        generation: u64,
        result: Result<Arc<Package>, String>,
    },
    Previewed {
        generation: u64,
        request: u64,
        result: Result<Preview, String>,
    },
    Extracted {
        generation: u64,
        result: Result<ExtractReport, String>,
    },
    PackProgress {
        generation: u64,
        progress: PackProgress,
    },
    Packed {
        generation: u64,
        result: Result<PackSummary, String>,
    },
    RegenerateProgress {
        generation: u64,
        done: usize,
        total: usize,
        current: String,
    },
    Regenerated {
        generation: u64,
        result: Result<crate::guid::RegenerateReport, String>,
    },
}

/// Extracts with full options. `ExtractOptions::reveal_when_done` is honoured by
/// `Package::extract_with_options` itself (it calls `package::reveal_in_file_manager`
/// on success), so it is not repeated here to avoid opening the folder twice.
pub fn extract_with_options(
    package: &Package,
    assets: &[usize],
    destination: &std::path::Path,
    options: &ExtractOptions,
    cancel: &AtomicBool,
    progress: impl FnMut(Progress),
) -> Result<ExtractReport> {
    package.extract_with_options(assets, destination, options, cancel, progress)
}

/// Packs a folder into a `.unitypackage` (blocking; call off the UI thread).
pub fn pack_folder(
    source: &std::path::Path,
    output: &std::path::Path,
    include_meta: bool,
    include_tilde_folders: bool,
    cancel: &AtomicBool,
    progress: impl FnMut(&PackProgress),
) -> Result<PackSummary> {
    crate::package::pack_folder_with_progress(
        source,
        output,
        include_meta,
        include_tilde_folders,
        cancel,
        progress,
    )
}

pub fn start(wake: async_channel::Sender<()>, events: mpsc::Sender<Event>) -> mpsc::Sender<Work> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let send = |event| {
            let _ = events.send(event);
            let _ = wake.try_send(());
        };
        while let Ok(work) = receiver.recv() {
            match work {
                Work::Open {
                    generation,
                    path,
                    cancel,
                } => {
                    let result = Package::open(&path, &cancel, |progress| {
                        send(Event::Progress {
                            generation,
                            progress,
                        })
                    });
                    send(Event::Opened {
                        generation,
                        result: result.map(Arc::new).map_err(|error| format!("{error:#}")),
                    });
                }
                Work::Preview {
                    generation,
                    request,
                    package,
                    asset,
                    cancel,
                } => {
                    let result = preview::load(&package, &package.assets[asset], &cancel);
                    send(Event::Previewed {
                        generation,
                        request,
                        result: result.map_err(|error| format!("{error:#}")),
                    });
                }
                Work::ExtractWithOptions {
                    generation,
                    package,
                    assets,
                    destination,
                    options,
                    cancel,
                    reveal_when_done,
                } => {
                    let result = package.extract_with_progress(
                        &assets,
                        &destination,
                        &options,
                        &cancel,
                        Some(&reveal_when_done),
                        |progress| {
                            send(Event::ExtractProgress {
                                generation,
                                progress,
                            })
                        },
                    );
                    send(Event::Extracted {
                        generation,
                        result: result.map_err(|error| format!("{error:#}")),
                    });
                }
                Work::Pack {
                    generation,
                    source,
                    output,
                    include_meta,
                    include_tilde_folders,
                    cancel,
                } => {
                    let result = pack_folder(
                        &source,
                        &output,
                        include_meta,
                        include_tilde_folders,
                        &cancel,
                        |progress| {
                            send(Event::PackProgress {
                                generation,
                                progress: progress.clone(),
                            })
                        },
                    );
                    send(Event::Packed {
                        generation,
                        result: result.map_err(|error| format!("{error:#}")),
                    });
                }
                Work::RegenerateGuids {
                    generation,
                    package,
                    plan,
                    options,
                    cancel,
                } => {
                    let result = crate::guid::regenerate_package(
                        &package,
                        &plan,
                        &options,
                        &cancel,
                        |done, total, current| {
                            send(Event::RegenerateProgress {
                                generation,
                                done,
                                total,
                                current: current.to_owned(),
                            })
                        },
                    );
                    send(Event::Regenerated {
                        generation,
                        result: result.map_err(|error| format!("{error:#}")),
                    });
                }
                Work::Extract {
                    generation,
                    package,
                    assets,
                    destination,
                    include_meta,
                    cancel,
                    reveal_when_done,
                } => {
                    let options = ExtractOptions {
                        include_meta,
                        smart_folder: false,
                        ..Default::default()
                    };
                    let result = package.extract_with_progress(
                        &assets,
                        &destination,
                        &options,
                        &cancel,
                        Some(&reveal_when_done),
                        |progress| {
                            send(Event::ExtractProgress {
                                generation,
                                progress,
                            })
                        },
                    );
                    send(Event::Extracted {
                        generation,
                        result: result.map_err(|error| format!("{error:#}")),
                    });
                }
            }
        }
    });
    sender
}
