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

#[cfg(test)]
mod test {
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };

    use bytes::Bytes;

    use crate::{commands::set, data::resp_types::RespValue, storage::Storage};

    fn new_storage() -> Arc<Mutex<Storage>> {
        Arc::new(Mutex::new(Storage {
            data: HashMap::new(),
            expiry: HashMap::new(),
        }))
    }
    #[test]
    fn returns_number_of_existing_keys() {
        let storage_mutex = new_storage();

        let key1 = Bytes::from_static(b"key1");
        set::invoke(
            &storage_mutex,
            key1,
            RespValue::BulkString(Bytes::from_static(b"value")),
            None,
        )
        .expect("set successful");

        let key2 = Bytes::from_static(b"key2");
        set::invoke(
            &storage_mutex,
            key2,
            RespValue::BulkString(Bytes::from_static(b"value")),
            None,
        )
        .expect("set successful");
    }
}
