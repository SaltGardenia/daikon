use bytes::Bytes;

use crate::data::errors::ParsingError;
use crate::data::resp_types::RespValue;
use std::collections::VecDeque;
use std::fmt::Display;
use std::str::FromStr;
use std::time::Duration;

#[derive(Debug)]
pub(crate) enum Command {
    Del(Vec<Bytes>),
    Echo(RespValue),
    Exists(Vec<Bytes>),
    Get(Bytes),
    Lrange {
        key: Bytes,
        start: i64,
        stop: i64,
    },
    Ping,
    Rpush {
        key: Bytes,
        values: VecDeque<Bytes>,
    },
    Set {
        key: Bytes,
        value: RespValue,
        ttl: Option<Duration>,
    },
}

impl Display for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Command::Ping => CommandName::Ping.fmt(f),
            Command::Echo(_) => CommandName::Echo.fmt(f),
            Command::Set {
                key: _,
                value: _,
                ttl: _,
            } => CommandName::Set.fmt(f),
            Command::Get(_) => CommandName::Get.fmt(f),
            Command::Del(_) => CommandName::Del.fmt(f),
            Command::Rpush { key: _, values: _ } => CommandName::Rpush.fmt(f),
            Command::Lrange {
                key: _,
                start: _,
                stop: _,
            } => CommandName::Lrange.fmt(f),
            Command::Exists(_) => CommandName::Exists.fmt(f),
        }
    }
}

#[derive(Debug)]
pub enum CommandName {
    Del,
    Echo,
    Exists,
    Get,
    Lrange,
    Ping,
    Rpush,
    Set,
}
impl FromStr for CommandName {
    type Err = ParsingError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "DEL" => Ok(CommandName::Del),
            "ECHO" => Ok(CommandName::Echo),
            "EXISTS" => Ok(CommandName::Exists),
            "GET" => Ok(CommandName::Get),
            "LRANGE" => Ok(CommandName::Lrange),
            "PING" => Ok(CommandName::Ping),
            "RPUSH" => Ok(CommandName::Rpush),
            "SET" => Ok(CommandName::Set),
            _ => Err(ParsingError::UnknownCommand),
        }
    }
}

impl Display for CommandName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", format!("{self:?}").to_lowercase())
    }
}
