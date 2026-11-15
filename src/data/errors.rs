use std::{num::ParseIntError, str::Utf8Error, string::FromUtf8Error};

use thiserror::Error;

#[derive(Error, Debug)]
pub(crate) enum DaikonError {
    #[error(transparent)]
    Parsing(#[from] ParsingError),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

#[derive(Error, Debug)]
pub enum ParsingError {
    #[error("command array ended unexpectedly")]
    IncompleteRequest,
    #[error("syntax error")]
    MalformedRequest,
    #[error("Non-UTF8 character found")]
    BadEncoding(#[from] Utf8Error),
    #[error("invalid command")]
    InvalidCommand(String),
    #[error("value is not an integer or out of range")]
    NotAnInt(#[from] ParseIntError),
    #[error("unknown command")]
    UnknownCommand,
}

pub(crate) type ParsingResult<T> = Result<T, ParsingError>;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("list pack full")]
    ListPackFull,
    #[error("WRONGTYPE")]
    WrongType,
    #[error("inaccessible storage")]
    InaccessibleStorage,
    #[error("Non-UTF8 character found")]
    BadEncoding(#[from] FromUtf8Error),
}

pub(crate) type StorageResult<T> = Result<T, StorageError>;
