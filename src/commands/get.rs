use bytes::Bytes;

use crate::{
    DbMutex,
    data::{
        errors::{StorageError, StorageResult},
        resp_types::RespValue,
        types::Data,
    },
};

pub(crate) fn invoke(storage_mutex: &DbMutex, key: Bytes) -> StorageResult<RespValue> {
    if let Ok(mut storage) = storage_mutex.lock() {
        if let Some(entry) = storage.get_live(&key) {
            let Data::String(value) = &entry.value else {
                return Err(StorageError::WrongType);
            };
            return Ok(RespValue::BulkString(value.clone()));
        }
        debug!("No entry found");
        Ok(RespValue::NullBulkString())
    } else {
        Ok(RespValue::Err("Internal error occured".to_string()))
    }
}

#[cfg(test)]
mod test {
    use std::{
        collections::{HashMap, VecDeque},
        sync::{Arc, Mutex},
    };

    use bytes::Bytes;

    use crate::{
        commands::rpush,
        data::{
            errors::StorageError,
            resp_types::{RespValue, StoredValue},
            types::Data,
        },
        storage::Storage,
    };

    fn new_storage() -> Arc<Mutex<Storage>> {
        Arc::new(Mutex::new(Storage {
            data: HashMap::new(),
            expiry: HashMap::new(),
        }))
    }

    #[test]
    fn get_returns_a_stored_string() {
        let storage_mutex = new_storage();
        let key = Bytes::from_static(b"key");
        let mut storage = storage_mutex.lock().expect("storage lock");
        storage.data.insert(
            key.clone(),
            StoredValue {
                value: Data::String(Bytes::from_static(b"value")),
            },
        );
        drop(storage);

        let result = super::invoke(&storage_mutex, key).expect("get successful");
        assert_eq!(result, RespValue::BulkString(Bytes::from_static(b"value")));
    }

    #[test]
    fn get_rejects_a_list() {
        let storage_mutex = new_storage();
        let key = Bytes::from_static(b"key");
        let mut values = VecDeque::from([Bytes::from_static(b"value")]);
        rpush::invoke(&storage_mutex, key.clone(), &mut values).expect("rpush successful");

        let error = super::invoke(&storage_mutex, key).expect_err("a list is the wrong type");
        assert!(matches!(error, StorageError::WrongType));
    }

    #[test]
    fn get_returns_null_for_a_missing_key() {
        let storage_mutex = new_storage();
        let result =
            super::invoke(&storage_mutex, Bytes::from_static(b"missing")).expect("get successful");
        assert_eq!(result, RespValue::NullBulkString());
    }
}
