use clap::Parser;
use daikon::{handle_connection, storage::Storage};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::net::TcpListener;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// port to bind to
    #[arg(short, long, default_value_t = 6379)]
    port: u16,
}
#[tokio::main]
async fn main() {
    let args = Args::parse();
    let port = args.port;

    let listener = TcpListener::bind(format!("127.0.0.1:{port}"))
        .await
        .expect("Failed to bind");

    let storage_mutex = Arc::new(Mutex::new(Storage {
        data: HashMap::new(),
        expiry: HashMap::new(),
    }));

    loop {
        match listener.accept().await {
            Ok((stream, _socket_addr)) => {
                tokio::spawn(handle_connection(stream, Arc::clone(&storage_mutex)));
            }
            Err(error) => {
                // accept can fail transiently, for example when file descriptors run out.
                // Keep serving instead of taking the whole server down.
                eprintln!("Failed to accept connection: {error}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}
