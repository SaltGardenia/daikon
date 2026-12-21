use std::time::{Duration, Instant};

use bytes::Bytes;

use crate::data::errors::StorageResult;
use crate::data::resp_types::RespValue::{self, Err, SimpleString};
use crate::data::types::Data;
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

    let expiration = match ttl {
        Some(ttl) => match Instant::now().checked_add(ttl) {
            Some(expiration) => Some(expiration),
            None => return Ok(Err("invalid expire time in 'set' command".into())),
        },
        None => None,
    };

    let redis_data = Data::String(value);

    let Ok(mut storage) = storage_mutex.lock() else {
        return Ok(Err("Internal error occurred".to_string()));
    };
    debug!("Saving value '{:?}' under key '{:?}'.", redis_data, key);
    storage
        .data
        .insert(key.clone(), StoredValue { value: redis_data });
    if let Some(expiration) = expiration {
        debug!("Setting ttl {:?}", ttl);
        storage.expiry.insert(key.clone(), expiration);
    } else {
        storage.expiry.remove(&key);
    }
    Ok(SimpleString("OK".into()))
}

#[cfg(test)]
mod test {
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
        time::Duration,
    };

    use bytes::Bytes;

    use crate::{data::resp_types::RespValue, storage::Storage};

    #[test]
    fn overflow_ttl_is_an_error_and_stores_nothing() {
        let storage = Arc::new(Mutex::new(Storage {
            data: HashMap::new(),
            expiry: HashMap::new(),
        }));
        let key = Bytes::from_static(b"key");

        let result = super::invoke(
            &storage,
            key,
            RespValue::BulkString(Bytes::from_static(b"value")),
            Some(Duration::from_secs(u64::MAX)),
        )
        .expect("no storage error");

        assert_eq!(
            result,
            RespValue::Err("invalid expire time in 'set' command".into())
        );
        assert!(storage.lock().expect("storage lock").data.is_empty());
    }
}
