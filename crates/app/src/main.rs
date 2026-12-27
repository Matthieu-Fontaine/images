//! Entry point: starts the local web server, or runs a scan from the terminal.

mod media;
mod originals;
mod scan;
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

use crate::scan::Location;
use crate::store::Store;

const PORT: u16 = 8420;
const DEFAULT_DATA_DIR: &str = ".local/data";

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
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
    let listener = TcpListener::bind(address)
        .await
        .map_err(|error| format!("impossible d'écouter sur {address} : {error}"))?;

    println!("Interface disponible sur http://{address} (Ctrl+C pour arrêter)");
    axum::serve(listener, web::router()).await?;
    Ok(())
}

/// Turns Ctrl+C into a request to stop cleanly.
fn stop_on_ctrl_c(stop: Arc<AtomicBool>) {
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            stop.store(true, Ordering::Relaxed);
        }
    });
}

/// Temporary way to try a scan until the interface can start a scan.
fn scan_folder(folder: &Path, stop: &AtomicBool) -> Result<(), Box<dyn Error>> {
    let data_dir =
        env::var_os("PHOTO_DATA_DIR").map_or_else(|| DEFAULT_DATA_DIR.into(), PathBuf::from);
    std::fs::create_dir_all(&data_dir)?;
    let mut store = Store::open(&data_dir)?;
    let location = Location::new(folder, &data_dir)?;

    let inventory = scan::take_inventory(&mut store, &location, stop)?;
    println!("Photos inchangées  : {}", inventory.unchanged);
    println!("Photos modifiées   : {}", inventory.modified);
    println!("Fichiers nouveaux  : {}", inventory.new);
    println!("Vidéos (ignorées)  : {}", inventory.videos);
    println!("Photos à lire      : {}", inventory.pending);

    let processing = scan::process_pending(&store, &location, stop, &mut |finished, total| {
        print!("\rLecture            : {finished} / {total}");
        // Shown at once, since the line is not finished. Only cosmetic.
        let _ = io::stdout().flush();
    })?;
    if inventory.pending > 0 {
        println!();
    }
    println!("Photos déplacées   : {}", processing.moved);
    println!(
        "Photos introuvables: {}",
        store.missing_count(location.root_name())?
    );

    let problems = store.problems(location.root_name())?;
    println!("Problèmes          : {}", problems.len());
    for problem in problems {
        println!("  {} : {}", problem.path, problem.reason);
    }
    if processing.remaining > 0 {
        println!(
            "Scan interrompu : {} photos restent à lire. Relancez la commande pour reprendre.",
            processing.remaining
        );
    }
    Ok(())
}
