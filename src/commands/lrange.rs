use std::{cmp, collections::VecDeque};

use bytes::Bytes;

use crate::{
    DbMutex,
    data::{
        errors::{StorageError, StorageResult},
        resp_types::RespValue,
        types::Data,
    },
};

pub(crate) fn invoke(
    storage_mutex: &DbMutex,
    key: Bytes,
    start: i64,
    stop: i64,
) -> StorageResult<RespValue> {
    if let Ok(mut storage) = storage_mutex.lock() {
        let result = VecDeque::new();
        if let Some(stored_value) = storage.get_mut_live(&key) {
            let Data::List(list) = &mut stored_value.value else {
                return Err(StorageError::WrongType);
            };

            if list.is_empty() {
                return Ok(RespValue::Array(result));
            };

            let len: i64 = list.len() as i64;
            let from = if start < 0 {
                cmp::max::<i64>(0, len + start)
            } else {
                start
            };

            let to = if stop < 0 {
                stop + len
            } else if stop >= len {
                len - 1
            } else {
                stop
            };

            if from > to || from >= len {
                return Ok(RespValue::Array(result));
            }
            let n = to - from + 1;

            let result = list
                .iter()
                .skip(from as usize)
                .take(n as usize)
                .map(|bytes| RespValue::BulkString(Bytes::copy_from_slice(bytes)))
                .collect::<VecDeque<_>>();

            Ok(RespValue::Array(result))
        } else {
            Ok(RespValue::Array(result))
        }
    } else {
        Err(StorageError::InaccessibleStorage)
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
        commands::{lrange, rpush},
        data::resp_types::RespValue,
        storage::Storage,
    };

    fn new_list(key: Bytes, size: usize) -> Arc<Mutex<Storage>> {
        let storage_mutex = Arc::new(Mutex::new(Storage {
            data: HashMap::new(),
            expiry: HashMap::new(),
        }));

        let mut values = VecDeque::with_capacity(size);
        for n in 0..size {
            values.push_back(Bytes::from(n.to_string()));
        }

        rpush::invoke(&storage_mutex, key.clone(), &mut values)
            .expect("expected number of inserted items");
        storage_mutex
    }

    #[test]
    fn lrange_works_with_positive_indeces() {
        let key = Bytes::from_static(b"key");
        let storage_mutex = new_list(key.clone(), 11);
        let value = lrange::invoke(&storage_mutex, key.clone(), 3, 10).expect("value expected");

        let RespValue::Array(vec) = value else {
            panic!("expected resp array")
        };

        assert_eq!(vec.len(), 8);

        let mut array_iter = vec.iter();
        assert_eq!(
            array_iter.next(),
            Some(&RespValue::BulkString(Bytes::from_static(b"3")))
        );
        assert_eq!(
            array_iter.next(),
            Some(&RespValue::BulkString(Bytes::from_static(b"4")))
        );
        assert_eq!(
            array_iter.next(),
            Some(&RespValue::BulkString(Bytes::from_static(b"5")))
        );
        assert_eq!(
            array_iter.next(),
            Some(&RespValue::BulkString(Bytes::from_static(b"6")))
        );
        assert_eq!(
            array_iter.next(),
            Some(&RespValue::BulkString(Bytes::from_static(b"7")))
        );
        assert_eq!(
            array_iter.next(),
            Some(&RespValue::BulkString(Bytes::from_static(b"8")))
        );
        assert_eq!(
            array_iter.next(),
            Some(&RespValue::BulkString(Bytes::from_static(b"9")))
        );
        assert_eq!(
            array_iter.next(),
            Some(&RespValue::BulkString(Bytes::from_static(b"10")))
        );
        assert_eq!(array_iter.next(), None);
    }

    #[test]
    fn lrange_full_list_works() {
        let key = Bytes::from_static(b"key");
        let size = 10;
        let storage_mutex = new_list(key.clone(), size);
        let value = lrange::invoke(&storage_mutex, key, 0, -1).expect("expected value");
        let RespValue::Array(vec) = value else {
            panic!("expected resp array");
        };

        assert_eq!(vec.len(), size);
    }

    #[test]
    fn lrange_one_item_works() {
        let key = Bytes::from_static(b"key");
        let size = 10;
        let storage_mutex = new_list(key.clone(), size);
        let value = lrange::invoke(&storage_mutex, key, -4, -4).expect("expected value");
        let RespValue::Array(vec) = value else {
            panic!("expected resp array");
        };

        assert_eq!(vec.len(), 1);

        let mut iter = vec.iter();

        assert_eq!(
            iter.next(),
            Some(&RespValue::BulkString(Bytes::from_static(b"6")))
        );
    }

    #[test]
    fn invalid_indices_return_empty_array() {
        let key = Bytes::from_static(b"key");
        let size = 5;
        let storage_mutex = new_list(key.clone(), size);
        let value = lrange::invoke(&storage_mutex, key.clone(), 4, 3).expect("expected value");
        let RespValue::Array(vec) = value else {
            panic!("expected resp array");
        };

        assert_eq!(vec.len(), 0);

        let value = lrange::invoke(&storage_mutex, key.clone(), -3, -4).expect("expected value");
        let RespValue::Array(vec) = value else {
            panic!("expected resp array");
        };

        assert_eq!(vec.len(), 0);

        let value = lrange::invoke(&storage_mutex, key.clone(), 5, 5).expect("expected value");
        let RespValue::Array(vec) = value else {
            panic!("expected resp array");
        };

        assert_eq!(vec.len(), 0);
    }

    #[test]
    fn start_is_capped_at_0() {
        let key = Bytes::from_static(b"key");
        let size = 5;
        let storage_mutex = new_list(key.clone(), size);
        let value = lrange::invoke(&storage_mutex, key.clone(), -6, 3).expect("expected value");
        let RespValue::Array(vec) = value else {
            panic!("expected resp array");
        };

        assert_eq!(vec.len(), 4);
    }

    #[test]
    fn stop_is_capped_at_len_minus_1() {
        let key = Bytes::from_static(b"key");
        let size = 5;
        let storage_mutex = new_list(key.clone(), size);
        let value = lrange::invoke(&storage_mutex, key.clone(), 0, 8).expect("expected value");
        let RespValue::Array(vec) = value else {
            panic!("expected resp array");
        };

        assert_eq!(vec.len(), 5);
    }

    #[test]
    fn bad_negative_indices_give_empty() {
        let key = Bytes::from_static(b"key");
        let size = 5;
        let storage_mutex = new_list(key.clone(), size);
        let value = lrange::invoke(&storage_mutex, key.clone(), -6, -8).expect("expected value");
        let RespValue::Array(vec) = value else {
            panic!("expected resp array");
        };

        assert!(vec.is_empty());
    }

    #[test]
    fn to_is_clamped_at_len_minus_1() {
        let key = Bytes::from_static(b"key");
        let size = 5;
        let storage_mutex = new_list(key.clone(), size);
        let value =
            lrange::invoke(&storage_mutex, key.clone(), 0, i64::MAX).expect("expected value");
        let RespValue::Array(vec) = value else {
            panic!("expected resp array");
        };

        assert_eq!(vec.len(), 5)
    }
}
