use crate::data::commands::Command;
use crate::data::errors::{ParsingError, StorageError};
use crate::data::resp_types::{RespType, RespValue};
use crate::parser::commands::parse_command_array;
use crate::storage::Storage;
use bytes::BytesMut;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub static DEBUG: AtomicBool = AtomicBool::new(true);
pub static TRACE: AtomicBool = AtomicBool::new(true);

macro_rules! debug {
    ($($arg:tt)*) => {
        if $crate::DEBUG.load(::std::sync::atomic::Ordering::Relaxed) { eprintln!($($arg)*); }
    };
}

macro_rules! trace {
    ($($arg:tt)*) => {
        if $crate::TRACE.load(::std::sync::atomic::Ordering::Relaxed) { eprintln!($($arg)*); }
    };
}

pub(crate) mod commands;
pub(crate) mod data;
pub(crate) mod parser;
pub mod storage;

type DbMutex = Arc<Mutex<Storage>>;

pub async fn handle_connection(mut stream: TcpStream, db_mutex: DbMutex) {
    let mut buf = BytesMut::with_capacity(1024);
    loop {
        match stream.read_buf(&mut buf).await {
            Ok(size) => {
                if size == 0 {
                    break;
                }
                eprintln!("\n🔵 Incoming request");
                trace!("Buffer: {:?}", buf);

                match parse_command_array(&buf) {
                    Ok(command) => {
                        eprintln!("🔹 Received command: '{}'\n🔄 Executing...", command);
                        trace!("🔸 Command array: {:?}", command);
                        let result = execute_command(command, &db_mutex).unwrap();
                        eprintln!("✅ Done!");
                        respond(&mut stream, result).await;
                        buf.clear();
                    }
                    Err(ParsingError::IncompleteRequest) => {
                        eprintln!("⚠️ Error parsing command: INCOMPLETE REQUEST");
                    }
                    Err(e) => {
                        eprintln!("⚠️ Error parsing command: {:#}", e);
                        stream
                            .write_all("-Unknown command\r\n".as_bytes())
                            .await
                            .expect("Could not send error");
                        buf.clear();
                    }
                }
            }
            Err(e) => {
                eprintln!("Error reading stream: {}", e);
                break;
            }
        }
    }
}

fn execute_command(command: Command, storage: &DbMutex) -> Result<RespValue, StorageError> {
    match command {
        Command::Del(values) => commands::del::invoke(storage, values),
        Command::Echo(value) => commands::echo::invoke(value),
        Command::Exists(keys) => commands::exists::invoke(storage, keys),
        Command::Get(key) => commands::get::invoke(storage, key),
        Command::Lrange { key, start, stop } => commands::lrange::invoke(storage, key, start, stop),
        Command::Ping => Ok(commands::ping::invoke()),
        Command::Rpush { key, mut values } => commands::rpush::invoke(storage, key, &mut values),
        Command::Set { key, value, ttl } => commands::set::invoke(storage, key, value, ttl),
    }
}

async fn respond<V>(stream: &mut TcpStream, mut value: V)
where
    V: RespType,
{
    match stream.write_buf(&mut value.encode()).await {
        Ok(_) => (),
        Err(e) => {
            eprintln!("Error writing to stream: {}", e)
        }
    }
}
