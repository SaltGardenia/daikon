use std::ops::Add;

use bytes::Bytes;

use crate::{
    DbMutex,
    data::{errors::StorageResult, resp_types::RespValue},
};

pub(crate) fn invoke(storage_mutex: &DbMutex, keys: Vec<Bytes>) -> StorageResult<RespValue> {
    if let Ok(mut storage) = storage_mutex.lock() {
        let removed = keys.iter().fold(0i64, |acc, k| {
            if storage.get_live(k).is_some() {
                storage.data.remove(k);
                storage.expiry.remove(k);
                debug!("Removed {:?}", k);
                acc.add(1)
            } else {
                acc.add(0)
            }
        });
        Ok(RespValue::Integer(removed))
    } else {
        Ok(RespValue::Err("Internal error occured".to_string()))
    }
}
