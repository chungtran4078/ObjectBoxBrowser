//! Walks the records of one entity in ID order.
use crate::lmdb::Cursor;
use crate::{Error, Result};

/// The two low bits of the key prefix give the ID width: 0 = 4 bytes, 1 = 8 bytes.
const WIDE: u32 = 1;

fn prefix(entity: u32) -> u32 {
    0x1800_0000 | entity << 2
}

fn key(entity: u32, id: i64) -> Vec<u8> {
    let id = id.max(0) as u64;
    match u32::try_from(id) {
        Ok(id) => [prefix(entity).to_be_bytes(), id.to_be_bytes()].concat(),
        Err(_) => {
            let mut key = (prefix(entity) | WIDE).to_be_bytes().to_vec();
            key.extend(id.to_be_bytes());
            key
        }
    }
}

pub struct Records<'a> {
    cursor: Cursor<'a>,
    entity: u32,
}

impl<'a> Records<'a> {
    pub(crate) fn new(cursor: Cursor<'a>, entity: u32) -> Self {
        Records { cursor, entity }
    }

    /// Move to the first record with an ID >= `id`.
    pub fn seek(&mut self, id: i64) -> Result<()> {
        self.cursor.seek(&key(self.entity, id))
    }

    /// Move to the last record with an ID <= `id`.
    pub fn seek_back(&mut self, id: i64) -> Result<()> {
        match id.checked_add(1) {
            Some(next) => self.cursor.seek_before(&key(self.entity, next)),
            None => self.cursor.seek_before(&prefix(self.entity + 1).to_be_bytes()),
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<()> {
        self.cursor.next()
    }

    pub fn prev(&mut self) -> Result<()> {
        self.cursor.prev()
    }

    /// ID of the current record, or None outside this entity's records.
    pub fn id(&self) -> Result<Option<i64>> {
        let Some(key) = self.cursor.key()? else {
            return Ok(None);
        };
        let Some((head, id)) = key.split_first_chunk::<4>() else {
            return Ok(None);
        };
        let head = u32::from_be_bytes(*head);
        if head & !3 != prefix(self.entity) {
            return Ok(None);
        }
        // An unknown layout must fail: skipping it would silently hide records.
        let unknown = Error::Corrupt("unknown record key");
        match (head & 3, id.len()) {
            (0, 4) => Ok(Some(u32::from_be_bytes(id.try_into().expect("4 bytes")) as i64)),
            (WIDE, 8) => {
                let id = u64::from_be_bytes(id.try_into().expect("8 bytes"));
                i64::try_from(id).map(Some).map_err(|_| unknown)
            }
            _ => Err(unknown),
        }
    }

    pub fn data(&self) -> Result<&'a [u8]> {
        self.cursor.value()
    }
}
