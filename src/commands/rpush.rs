use std::collections::VecDeque;

use crate::{
    DbMutex,
    data::{
        errors::{StorageError, StorageResult},
        resp_types::{RespValue, StoredValue},
        types::{Data, List},
    },
};
use bytes::Bytes;

pub(crate) fn invoke(
    storage_mut: &DbMutex,
    key: Bytes,
    values: &mut VecDeque<Bytes>,
) -> StorageResult<RespValue> {
    if let Ok(mut storage) = storage_mut.lock() {
        if let Some(stored_value) = storage.get_mut_live(&key) {
            if let Data::List(list) = &mut stored_value.value {
                for value in values.drain(..) {
                    list.push_back(value)?;
                }
                return Ok(RespValue::Integer(list.len() as i64));
            } else {
                return Err(StorageError::WrongType);
            }
        } else {
            let mut list = List::new();
            for value in values.drain(..) {
                list.push_back(value)?;
            }
            let length = list.len();
            storage.data.insert(
                key,
                StoredValue {
                    value: Data::List(list),
                },
            );
            return Ok(RespValue::Integer(length as i64));
        }
    }
    Err(StorageError::InaccessibleStorage)
}

#[cfg(test)]
mod test {
    use std::{
        collections::{HashMap, VecDeque},
        panic,
        sync::{Arc, Mutex},
    };

    use bytes::Bytes;

    use crate::{
        commands::rpush::invoke,
        data::{
            resp_types::{RespValue, StoredValue},
            types::Data,
        },
        storage::Storage,
    };

    #[test]
    fn rpush_adds_items_to_the_list() {
        let storage_mutex = Arc::new(Mutex::new(Storage {
            data: HashMap::new(),
            expiry: HashMap::new(),
        }));
        let key = Bytes::from_static(b"key");

        let size = 33;
        let mut values = VecDeque::with_capacity(size);
        for n in 0..size {
            values.push_back(Bytes::from(n.to_string()));
        }

        let inserted = invoke(&storage_mutex, key.clone(), &mut values)
            .expect("expected number of inserted items");
        let RespValue::Integer(n) = inserted else {
            panic!("expected RespValue::Integer");
        };

        assert_eq!(n as usize, size);
        let add_size = 7;

        for n in 0..add_size {
            values.push_back(Bytes::from(n.to_string()));
        }

        let inserted = invoke(&storage_mutex, key.clone(), &mut values)
            .expect("expected number of inserted items");
        let RespValue::Integer(n) = inserted else {
            panic!("expected RespValue::Integer");
        };
        assert_eq!(n as usize, size + add_size);

        let Ok(mut storage) = storage_mutex.lock() else {
            panic!("couldn't obtain storage lock");
        };

        let Some(StoredValue {
            value: Data::List(list),
        }) = storage.get_live(&key)
        else {
            panic!("expected stored value");
        };
        assert_eq!(list.len(), size + add_size);
    }
}
