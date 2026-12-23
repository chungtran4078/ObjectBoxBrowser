//! Converts one property of a record into a plain value.
use crate::Result;
use crate::flat::Table;
use crate::schema::{Property, PropertyType};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq)]
pub enum Value<'a> {
    Null,
    Int(i64),
    Real(f64),
    /// Normally UTF-8, but the bytes are passed on as stored.
    Text(&'a [u8]),
    Blob(&'a [u8]),
    /// Vectors and lists, as JSON text.
    Json(String),
}

pub fn decode<'a>(property: &Property, record: &'a [u8]) -> Result<Value<'a>> {
    use PropertyType::*;
    let table = Table::root(record)?;
    let slot = property.slot;

    macro_rules! int {
        ($signed:ty, $unsigned:ty) => {
            table.scalar(slot)?.map(|b| {
                Value::Int(if property.is_unsigned() {
                    <$unsigned>::from_le_bytes(b) as i64
                } else {
                    <$signed>::from_le_bytes(b) as i64
                })
            })
        };
    }
    macro_rules! list {
        ($item:ty) => {{
            const WIDTH: usize = size_of::<$item>();
            let item = |b: &[u8]| <$item>::from_le_bytes(b.try_into().expect("exact chunk"));
            let raw = table.bytes(slot, WIDTH)?;
            raw.map(|b| json(&b.chunks_exact(WIDTH).map(item).collect::<Vec<_>>()))
        }};
    }

    let value = match property.kind {
        Bool => table.scalar::<1>(slot)?.map(|b| Value::Int((b[0] != 0) as i64)),
        Byte => int!(i8, u8),
        Short => int!(i16, u16),
        Char => int!(u16, u16),
        Int => int!(i32, u32),
        Long | Date | DateNano | Relation => int!(i64, u64),
        Float => table.scalar(slot)?.map(|b| Value::Real(f32::from_le_bytes(b) as f64)),
        Double => table.scalar(slot)?.map(|b| Value::Real(f64::from_le_bytes(b))),
        String => table.bytes(slot, 1)?.map(Value::Text),
        BoolVector => {
            let raw = table.bytes(slot, 1)?;
            raw.map(|b| json(&b.iter().map(|x| *x != 0).collect::<Vec<_>>()))
        }
        ShortVector => list!(i16),
        CharVector => list!(u16),
        IntVector => list!(i32),
        LongVector | DateVector | DateNanoVector => list!(i64),
        FloatVector => list!(f32),
        DoubleVector => list!(f64),
        StringVector => table.strings(slot)?.map(|items| {
            let texts = items.iter().map(|b| std::string::String::from_utf8_lossy(b));
            json(&texts.collect::<Vec<_>>())
        }),
        ByteVector | Flex => table.bytes(slot, 1)?.map(Value::Blob),
        // The layout of future types is unknown, so their content is not guessed.
        Unknown(_) => None,
    };
    Ok(value.unwrap_or(Value::Null))
}

fn json<T: Serialize>(items: &[T]) -> Value<'static> {
    Value::Json(serde_json::to_string(items).expect("plain values serialize"))
}
