//! Entry point: starts the local web server.

mod web;

use std::error::Error;
use std::net::{Ipv4Addr, SocketAddr};

use tokio::net::TcpListener;

const PORT: u16 = 8420;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // LOCALHOST (127.0.0.1) keeps the server unreachable from other machines.
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
    let listener = TcpListener::bind(address)
        .await
        .map_err(|error| format!("Impossible d'écouter sur {address} : {error}"))?;

    println!("Interface disponible sur http://{address} (Ctrl+C pour arrêter)");
    axum::serve(listener, web::router()).await?;
    Ok(())
}
