//! Reads single fields of FlatBuffers tables without decoding the rest.
use crate::Result;
use crate::bytes::{array, slice, u16_at, u32_at};
use crate::error::Error;

#[derive(Clone, Copy)]
pub(crate) struct Table<'a> {
    data: &'a [u8],
    at: usize,
    vtable: usize,
    vtable_len: usize,
}

impl<'a> Table<'a> {
    pub fn root(data: &'a [u8]) -> Result<Self> {
        Self::new(data, u32_at(data, 0)? as usize)
    }

    fn new(data: &'a [u8], at: usize) -> Result<Self> {
        let back = i32::from_le_bytes(array(data, at)?) as i64;
        let vtable =
            usize::try_from(at as i64 - back).map_err(|_| Error::Corrupt("record table"))?;
        let vtable_len = u16_at(data, vtable)? as usize;
        Ok(Table { data, at, vtable, vtable_len })
    }

    /// Position of the field at vtable offset `slot`, or None when it is absent.
    fn field(&self, slot: usize) -> Result<Option<usize>> {
        if slot + 2 > self.vtable_len {
            return Ok(None);
        }
        let offset = u16_at(self.data, self.vtable + slot)? as usize;
        Ok((offset != 0).then_some(self.at + offset))
    }

    pub fn scalar<const N: usize>(&self, slot: usize) -> Result<Option<[u8; N]>> {
        self.field(slot)?.map(|at| array(self.data, at)).transpose()
    }

    pub fn raw(&self, slot: usize, width: usize) -> Result<Option<&'a [u8]>> {
        self.field(slot)?.map(|at| slice(self.data, at, width)).transpose()
    }

    /// Start of the elements and their count.
    fn vector(&self, slot: usize) -> Result<Option<(usize, usize)>> {
        let Some(field) = self.field(slot)? else {
            return Ok(None);
        };
        let at = field + u32_at(self.data, field)? as usize;
        Ok(Some((at + 4, u32_at(self.data, at)? as usize)))
    }

    /// Raw bytes of a vector whose elements are `width` bytes wide.
    pub fn bytes(&self, slot: usize, width: usize) -> Result<Option<&'a [u8]>> {
        let Some((at, count)) = self.vector(slot)? else {
            return Ok(None);
        };
        slice(self.data, at, count.saturating_mul(width)).map(Some)
    }

    fn offsets(&self, slot: usize) -> Result<Option<Vec<usize>>> {
        let (Some((at, _)), Some(raw)) = (self.vector(slot)?, self.bytes(slot, 4)?) else {
            return Ok(None);
        };
        let offset = |(i, _)| Ok(at + i * 4 + u32_at(raw, i * 4)? as usize);
        raw.chunks_exact(4).enumerate().map(offset).collect::<Result<_>>().map(Some)
    }

    pub fn strings(&self, slot: usize) -> Result<Option<Vec<&'a [u8]>>> {
        let Some(offsets) = self.offsets(slot)? else {
            return Ok(None);
        };
        let text = |at| slice(self.data, at + 4, u32_at(self.data, at)? as usize);
        offsets.into_iter().map(text).collect::<Result<_>>().map(Some)
    }

    pub fn tables(&self, slot: usize) -> Result<Vec<Table<'a>>> {
        let offsets = self.offsets(slot)?.unwrap_or_default();
        offsets.into_iter().map(|at| Table::new(self.data, at)).collect()
    }
}
