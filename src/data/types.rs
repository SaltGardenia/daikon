use bytes::{Bytes, BytesMut};
use std::collections::VecDeque;

use crate::data::{
    errors::{StorageError, StorageResult},
    resp_types::RespValue,
};

pub(crate) const LP_MAX_SIZE: usize = 10;

#[derive(Debug, Clone)]
pub(crate) struct ListPack {
    pub(crate) size: usize,
    pub(crate) data: BytesMut,
}

impl ListPack {
    pub(crate) fn new() -> Self {
        ListPack {
            size: 0,
            data: BytesMut::with_capacity(LP_MAX_SIZE),
        }
    }

    pub(crate) fn push(&mut self, value: &Bytes) -> StorageResult<()> {
        if self.size < LP_MAX_SIZE {
            let len_bytes = &(value.len() as u32).to_le_bytes();
            self.data.extend_from_slice(len_bytes);
            self.data.extend_from_slice(value);
            self.data.extend_from_slice(len_bytes);
            self.size += 1;
            Ok(())
        } else {
            Err(StorageError::ListPackFull)
        }
    }

    pub(crate) fn iter(&self) -> PackIter<'_> {
        PackIter {
            remaining: &self.data,
        }
    }
}

pub(crate) struct PackIter<'a> {
    remaining: &'a [u8],
}

impl<'a> Iterator for PackIter<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<Self::Item> {
        let (head_len, remaining) = self.remaining.split_first_chunk::<4>()?;
        let head_len = u32::from_le_bytes(*head_len) as usize;
        let (entry, remaining) = remaining.split_at_checked(head_len)?;
        let (tail_len, remaining) = remaining.split_first_chunk::<4>()?;
        if !(head_len == entry.len() && head_len == u32::from_le_bytes(*tail_len) as usize) {
            return None;
        }
        self.remaining = remaining;
        Some(entry)
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Data {
    String(Bytes),
    List(List),
}

impl Data {
    pub(crate) fn to_resp_value(&self) -> RespValue {
        match self {
            Data::String(bytes) => RespValue::BulkString(bytes.clone()),
            _ => RespValue::Err("".into()),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct List {
    packs: VecDeque<ListPack>,
    length: usize,
}

impl List {
    pub(crate) fn new() -> Self {
        List {
            packs: VecDeque::new(),
            length: 0,
        }
    }

    pub(crate) fn push_back(&mut self, value: Bytes) -> StorageResult<()> {
        if let Some(last_pack) = self.packs.back_mut() {
            if last_pack.push(&value).is_err() {
                self.push_back_new_pack(value)?;
            }
        } else {
            self.push_back_new_pack(value)?;
        }
        self.length += 1;
        Ok(())
    }

    fn push_back_new_pack(&mut self, value: Bytes) -> StorageResult<()> {
        let mut new_pack = ListPack::new();
        new_pack.push(&value)?;
        self.packs.push_back(new_pack);
        Ok(())
    }

    pub(crate) fn len(&self) -> usize {
        self.length
    }

    pub(crate) fn iter(&mut self) -> impl Iterator<Item = &[u8]> {
        self.packs.iter().flat_map(ListPack::iter)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.length == 0
    }
}
pub(crate) struct ListPosition {
    pack: usize,
    item: usize,
}

pub(crate) fn list_index_to_list_pack_index(i: usize, list: &VecDeque<ListPack>) -> ListPosition {
    ListPosition {
        pack: i / list.len(),
        item: i % list.len(),
    }
}

#[cfg(test)]
mod test {
    use bytes::{Bytes, BytesMut};

    use crate::data::types::{List, ListPack};

    #[test]
    fn list_pack_iter_works() {
        let mut pack = ListPack {
            size: 0,
            data: BytesMut::new(),
        };

        pack.push(&Bytes::from_static(b"one"))
            .expect("should be able to push");
        pack.push(&Bytes::from_static(b"two"))
            .expect("should be able to push");
        pack.push(&Bytes::from_static(b"three"))
            .expect("should be able to push");
        pack.push(&Bytes::from_static(b"four"))
            .expect("should be able to push");

        let mut iter = pack.iter();

        assert_eq!(iter.next(), Some("one".as_bytes()));
        assert_eq!(iter.next(), Some("two".as_bytes()));
        assert_eq!(iter.next(), Some("three".as_bytes()));
        assert_eq!(iter.next(), Some("four".as_bytes()));
        assert_eq!(iter.next(), None);
    }

    #[test]
    fn list_pack_iter_handles_corrupted_data() {
        let mut data = BytesMut::new();
        let len = 3_u32.to_le_bytes();
        data.extend_from_slice(&len);
        data.extend_from_slice("one".as_bytes());
        data.extend_from_slice(&len);

        let len = 3_u32.to_le_bytes();
        data.extend_from_slice(&len);
        data.extend_from_slice(&"one".as_bytes()[1..]);
        data.extend_from_slice(&len);

        let len = 3_u32.to_le_bytes();
        data.extend_from_slice(&len);
        data.extend_from_slice("one".as_bytes());
        data.extend_from_slice(&len);

        let pack = ListPack { size: 0, data };

        let mut iter = pack.iter();

        assert_eq!(iter.next(), Some("one".as_bytes()));
        assert_eq!(iter.next(), None);
    }

    #[test]
    fn list_push_back_works_with_empty() {
        let mut list = List::new();
        list.push_back(Bytes::from_static(b"one"))
            .expect("should push the value");

        let mut iter = list.iter();

        assert_eq!(iter.next(), Some("one".as_bytes()));
    }
}
