//! Bounds-checked little-endian reads. Corrupt offsets become errors, never panics.
use crate::{Error, Result};

pub(crate) fn array<const N: usize>(b: &[u8], at: usize) -> Result<[u8; N]> {
    at.checked_add(N)
        .and_then(|end| b.get(at..end))
        .and_then(|s| s.try_into().ok())
        .ok_or(Error::Corrupt("offset outside the data"))
}

pub(crate) fn slice(b: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    at.checked_add(len)
        .and_then(|end| b.get(at..end))
        .ok_or(Error::Corrupt("length outside the data"))
}

pub(crate) fn u16_at(b: &[u8], at: usize) -> Result<u16> {
    array(b, at).map(u16::from_le_bytes)
}

pub(crate) fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    array(b, at).map(u32::from_le_bytes)
}

pub(crate) fn u64_at(b: &[u8], at: usize) -> Result<u64> {
    array(b, at).map(u64::from_le_bytes)
}
