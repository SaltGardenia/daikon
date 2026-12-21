use crate::data::commands::Command;
use crate::data::commands::CommandName::{self};
use crate::data::errors::ParsingError::{self, InvalidCommand, MalformedRequest};
use crate::data::errors::ParsingResult;
use crate::data::resp_types::RespValue;
use crate::parser::input::parse_data_bytes;
use bytes::{Bytes, BytesMut};
use std::collections::VecDeque;
use std::str::FromStr;
use std::time::Duration;

pub(crate) fn parse_command_array(input: &BytesMut) -> ParsingResult<Command> {
    match parse_data_bytes(input.iter().as_slice())? {
        Some((RespValue::Array(mut command_array), _)) => {
            trace!("Parsed array: {:?}", command_array);

            if let Some(RespValue::BulkString(command_bulk_str)) = command_array.pop_front() {
                let command_name = CommandName::from_str(
                    str::from_utf8(&command_bulk_str)?.to_uppercase().as_str(),
                )?;
                match command_name {
                    CommandName::Ping => {
                        require_empty(command_array, command_name)?;
                        Ok(Command::Ping)
                    }
                    CommandName::Echo => {
                        let value = parse_value(command_array.pop_back())?;
                        require_empty(command_array, command_name)?;
                        Ok(Command::Echo(value))
                    }
                    CommandName::Exists => {
                        let keys = parse_keys(&mut command_array)?;
                        require_empty(command_array, command_name)?;
                        Ok(Command::Exists(keys))
                    }
                    CommandName::Set => {
                        let ttl = parse_ttl(&mut command_array)?;
                        let key = parse_key(command_array.pop_front())?;
                        let value = parse_value(command_array.pop_back())?;
                        require_empty(command_array, command_name)?;
                        Ok(Command::Set { key, value, ttl })
                    }
                    CommandName::Get => {
                        let key = parse_key(command_array.pop_front())?;
                        require_empty(command_array, command_name)?;
                        Ok(Command::Get(key))
                    }
                    CommandName::Del => {
                        let keys = parse_keys(&mut command_array)?;
                        require_empty(command_array, command_name)?;
                        Ok(Command::Del(keys))
                    }
                    CommandName::Rpush => {
                        let key = parse_key(command_array.pop_front())?;
                        if command_array.is_empty() {
                            return Err(ParsingError::MalformedRequest);
                        }
                        let values: Result<VecDeque<Bytes>, ParsingError> = command_array
                            .into_iter()
                            .map(|value| {
                                let RespValue::BulkString(val) = value else {
                                    return Err(ParsingError::MalformedRequest);
                                };
                                Ok(val)
                            })
                            .collect();
                        Ok(Command::Rpush {
                            key,
                            values: values?,
                        })
                    }
                    CommandName::Lrange => {
                        let key = parse_key(command_array.pop_front())?;
                        let start = parse_index(command_array.pop_front())?;
                        let stop = parse_index(command_array.pop_front())?;
                        Ok(Command::Lrange { key, start, stop })
                    }
                }
            } else {
                Err(MalformedRequest)
            }
        }
        _ => Err(MalformedRequest),
    }
}

fn parse_value(value: Option<RespValue>) -> ParsingResult<RespValue> {
    if let Some(value) = value {
        Ok(value)
    } else {
        Err(ParsingError::MalformedRequest)
    }
}

fn parse_index(value: Option<RespValue>) -> ParsingResult<i64> {
    if let Some(RespValue::BulkString(value)) = value {
        Ok(std::str::from_utf8(&value)?.parse()?)
    } else {
        Err(MalformedRequest)
    }
}

fn parse_key(key: Option<RespValue>) -> ParsingResult<Bytes> {
    if let Some(RespValue::BulkString(key)) = key {
        Ok(key)
    } else {
        Err(MalformedRequest)
    }
}

fn parse_keys(command_array: &mut VecDeque<RespValue>) -> ParsingResult<Vec<Bytes>> {
    let mut keys = Vec::with_capacity(command_array.len());
    while let Some(v) = command_array.pop_front() {
        let RespValue::BulkString(key) = v else {
            return Err(MalformedRequest);
        };
        keys.push(key);
    }
    Ok(keys)
}

fn parse_ttl(array: &mut VecDeque<RespValue>) -> ParsingResult<Option<Duration>> {
    let rem_len = array.len();
    if rem_len < 2 {
        return Ok(None);
    }
    match array[rem_len - 2] {
        RespValue::BulkString(ref _units) => {
            if let Some(multiplier) = ttl_units(_units) {
                let ttl = array.pop_back().unwrap();
                let RespValue::BulkString(ttl) = ttl else {
                    return Err(InvalidCommand(
                        "value is not an integer or out of range".to_string(),
                    ));
                };

                let ttl = str::from_utf8(&ttl)?.parse::<u64>()?;
                let millis = ttl.checked_mul(multiplier).ok_or_else(|| {
                    InvalidCommand("invalid expire time in 'set' command".to_string())
                })?;

                array.remove(array.len() - 1);
                Ok(Some(Duration::from_millis(millis)))
            } else {
                Ok(None)
            }
        }
        _ => Ok(None),
    }
}

fn ttl_units(val: &[u8]) -> Option<u64> {
    if val.eq_ignore_ascii_case(b"ex") {
        Some(1000)
    } else if val.eq_ignore_ascii_case(b"px") {
        Some(1)
    } else {
        None
    }
}

fn require_empty(array: VecDeque<RespValue>, command_name: CommandName) -> ParsingResult<()> {
    if !array.is_empty() {
        return Err(ParsingError::InvalidCommand(format!(
            "wrong number of arguments for '{}' command",
            command_name
        )));
    }
    Ok(())
}

#[cfg(test)]
mod test {
    use std::{collections::VecDeque, time::Duration};

    use bytes::Bytes;

    use crate::{data::resp_types::RespValue, parser::commands::parse_ttl};

    #[test]
    fn parse_ttl_works() {
        let mut array: VecDeque<RespValue> = ["SET", "key", "value", "ex", "10"]
            .iter()
            .map(|str| RespValue::BulkString(Bytes::from(*str)))
            .collect::<VecDeque<RespValue>>();

        let ttl = parse_ttl(&mut array).expect("Non-error result");

        assert_eq!(ttl, Some(Duration::from_secs(10)));

        array = ["SET", "key", "value", "px", "100"]
            .iter()
            .map(|str| RespValue::BulkString(Bytes::from(*str)))
            .collect::<VecDeque<RespValue>>();

        let ttl = parse_ttl(&mut array).expect("Non-error result");

        assert_eq!(ttl, Some(Duration::from_millis(100)));

        array = ["SET", "key", "value", "ex", "18446744073709551615"]
            .iter()
            .map(|str| RespValue::BulkString(Bytes::from(*str)))
            .collect::<VecDeque<RespValue>>();

        let error = parse_ttl(&mut array).expect_err("ttl * 1000 overflows");
        assert!(matches!(
            error,
            crate::data::errors::ParsingError::InvalidCommand(_)
        ));
    }
}
