//! Entry point: starts the local web server, or runs a scan from the terminal.

mod arrange;
mod faces;
mod ffmpeg;
mod history;
mod import;
mod media;
mod models;
mod originals;
mod phone;
mod photo_analysis;
mod scan;
mod storage;
mod store;
#[cfg(test)]
mod test_support;
mod thumbnails;
mod web;

use std::env;
use std::error::Error;
use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::net::TcpListener;

use crate::ffmpeg::{Ffmpeg, VideoReader};
use crate::scan::{Location, Progress, ScanSummary, Scanner};
use crate::store::Store;
use crate::web::AppState;

const DEFAULT_PORT: u16 = 8420;
const DEFAULT_DATA_DIR: &str = ".local/data";
const DEFAULT_FACES_DIR: &str = ".local/visages";

const USAGE: &str = "commande inconnue. Utilisation :
  photo-app                  démarre l'interface web
  photo-app scan <dossier>   analyse un dossier, sans modifier ses fichiers";

#[tokio::main]
async fn main() -> ExitCode {
    // Returning the error from main would print its technical form instead of
    // its message.
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Erreur : {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    // args_os, because a folder name is not always valid Unicode.
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    match arguments.as_slice() {
        [] => serve().await,
        [command, folder] if command == "scan" => {
            let stop = Arc::new(AtomicBool::new(false));
            stop_on_ctrl_c(Arc::clone(&stop));
            scan_folder(Path::new(folder), &stop)
        }
        _ => Err(USAGE.into()),
    }
}

async fn serve() -> Result<(), Box<dyn Error>> {
    // LOCALHOST (127.0.0.1) keeps the server unreachable from other machines.
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port()?));
    // First, so that a second copy of the application stops before any scan.
    let listener = TcpListener::bind(address)
        .await
        .map_err(|error| format!("impossible d'écouter sur {address} : {error}"))?;

    let data_dir = prepare_data_dir()?;
    let store = Store::open(&data_dir)?;
    let scanner = Arc::new(Scanner::new(&data_dir, find_reader));
    // Takes into account what changed on disk while the application was closed.
    if let Some(root) = store.selected_library()? {
        scanner.start(PathBuf::from(root));
    }

    println!("Interface disponible sur http://{address} (Ctrl+C pour arrêter)");
    let state = AppState::new(
        store,
        Arc::clone(&scanner),
        faces::load_finder,
        &data_dir,
        &faces_dir(&data_dir),
    );
    let (importer, faces) = (state.importer(), state.faces());
    let router = web::router(state);
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            // On error there is no way to be notified: keep serving.
            if tokio::signal::ctrl_c().await.is_err() {
                std::future::pending::<()>().await;
            }
            println!("Arrêt en cours...");
        })
        .await?;
    // First, because it starts a scan when it has copied something.
    importer.shut_down();
    scanner.shut_down();
    faces.shut_down();
    Ok(())
}

/// Another port allows two copies to run side by side, for example to try a new
/// version without disturbing the one in use.
fn port() -> Result<u16, Box<dyn Error>> {
    match env::var("PHOTO_PORT") {
        Ok(text) => text
            .parse()
            .map_err(|_| format!("PHOTO_PORT n'est pas un numéro de port : {text}").into()),
        Err(_) => Ok(DEFAULT_PORT),
    }
}

fn find_reader() -> Option<Box<dyn VideoReader>> {
    Some(Box::new(Ffmpeg::find()?))
}

fn prepare_data_dir() -> io::Result<PathBuf> {
    let data_dir =
        env::var_os("PHOTO_DATA_DIR").map_or_else(|| DEFAULT_DATA_DIR.into(), PathBuf::from);
    std::fs::create_dir_all(&data_dir)?;
    Ok(data_dir)
}

/// Where faces and names are kept: apart from the data that a scan can rebuild,
/// which the user may delete without a second thought. A copy that runs with its
/// own data must not touch the names of the one in use.
fn faces_dir(data_dir: &Path) -> PathBuf {
    match env::var_os("PHOTO_DATA_DIR") {
        Some(_) => data_dir.join("visages"),
        None => DEFAULT_FACES_DIR.into(),
    }
}

/// Turns Ctrl+C into a request to stop cleanly.
fn stop_on_ctrl_c(stop: Arc<AtomicBool>) {
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            stop.store(true, Ordering::Relaxed);
        }
    });
}

/// Scans without the interface, and selects the folder as the library.
fn scan_folder(folder: &Path, stop: &AtomicBool) -> Result<(), Box<dyn Error>> {
    let data_dir = prepare_data_dir()?;
    let location = Location::new(folder, &data_dir)?;
    let mut store = Store::open(&data_dir)?;
    store.select_library(location.root_name())?;

    let reader = find_reader();
    let summary = scan::run(
        &mut store,
        &location,
        reader.as_deref(),
        stop,
        &mut |progress| {
            match progress {
                Progress::Inventory { found } => print!("\rInventaire         : {found}"),
                Progress::Positions { finished: 1, total } => {
                    print!("\nPositions          : 1 / {total}");
                }
                Progress::Positions { finished, total } => {
                    print!("\rPositions          : {finished} / {total}");
                }
                Progress::Reading { finished: 1, total } => {
                    print!("\nLecture            : 1 / {total}");
                }
                Progress::Reading { finished, total } => {
                    print!("\rLecture            : {finished} / {total}");
                }
                Progress::Videos {
                    finished,
                    total,
                    bytes_read,
                    bytes_total,
                } => {
                    // On the line of the photos, wiped by the spaces.
                    let megabytes = |bytes: u64| bytes / (1024 * 1024);
                    print!(
                        "\rVidéos             : {finished} / {total} ({} / {} Mo)   ",
                        megabytes(bytes_read),
                        megabytes(bytes_total)
                    );
                }
                Progress::Details { finished: 1, total } => {
                    print!("\nMiniatures vidéos  : 1 / {total}");
                }
                Progress::Details { finished, total } => {
                    print!("\rMiniatures vidéos  : {finished} / {total}");
                }
            }
            // Shown at once, since the line is not finished. Only cosmetic.
            let _ = io::stdout().flush();
        },
    )?;
    let partial = summary.is_partial();
    let ScanSummary {
        inventory,
        positions_remaining,
        processing,
        videos,
        details_remaining,
        without_ffmpeg,
    } = summary;

    println!();
    println!("Fichiers inchangés : {}", inventory.unchanged);
    println!("Fichiers modifiés  : {}", inventory.modified);
    println!("Fichiers nouveaux  : {}", inventory.new);
    println!("Vidéos traitées    : {}", videos.done);
    if without_ffmpeg > 0 {
        println!("Sans miniature     : {without_ffmpeg} vidéos, car FFmpeg est introuvable");
    }
    println!("Fichiers déplacés  : {}", processing.moved + videos.moved);
    println!(
        "Introuvables       : {}",
        store.missing_count(location.root_name())?
    );
    let counts = store.position_counts(location.root_name())?;
    println!("Avec une position  : {}", counts.located);
    println!("  non affichables  : {}", counts.located_hidden);
    println!("Position à vérifier: {}", counts.unchecked);

    let problems = store.problems(location.root_name())?;
    println!("Problèmes          : {}", problems.len());
    for problem in problems {
        println!("  {} : {}", problem.path, problem.reason);
    }
    if partial {
        println!(
            "Scan interrompu : {} positions restent à chercher, {} photos et {} vidéos à lire, \
             {} miniatures de vidéos à faire. Relancez la commande pour reprendre.",
            positions_remaining, processing.remaining, videos.remaining, details_remaining
        );
    }
    Ok(())
}
