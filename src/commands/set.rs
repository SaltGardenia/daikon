use std::time::{Duration, Instant};

use bytes::Bytes;

use crate::data::errors::StorageResult;
use crate::data::redis_data::RedisData;
use crate::data::resp_types::RespValue::{self, Err, SimpleString};
use crate::{DbMutex, data::resp_types::StoredValue};

pub(crate) fn invoke(
    storage_mutex: &DbMutex,
    key: Bytes,
    value: RespValue,
    ttl: Option<Duration>,
) -> StorageResult<RespValue> {
    let RespValue::BulkString(value) = value else {
        return Ok(Err("Value cannot be stored".into()));
    };

    let redis_data = RedisData::String(value);

    let Ok(mut storage) = storage_mutex.lock() else {
        return Ok(Err("Internal error occurred".to_string()));
    };
    debug!("Saving value '{:?}' under key '{:?}'.", redis_data, key);
    storage
        .data
        .insert(key.clone(), StoredValue { value: redis_data });
    if let Some(expiration) = ttl.map(|ttl| Instant::now() + ttl) {
        debug!("Setting ttl {:?}", ttl);
        storage.expiry.insert(key.clone(), expiration);
    } else {
        storage.expiry.remove(&key);
    }
    Ok(SimpleString("OK".into()))
}
