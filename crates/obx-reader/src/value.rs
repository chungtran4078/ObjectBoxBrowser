//! Converts one property of a record into a plain value.
use crate::Result;
use crate::flat::Table;
use crate::schema::{Property, PropertyType};
use serde::Serialize;
use std::borrow::Cow;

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

/// One property as it is stored, to be copied into another record.
#[derive(Clone, Debug, PartialEq)]
pub enum Field<'a> {
    Absent,
    /// 1, 2, 4 or 8 bytes.
    Scalar(Cow<'a, [u8]>),
    /// The bytes and the width of an element.
    Vector(Cow<'a, [u8]>, usize),
    Text(Cow<'a, [u8]>),
    Texts(Vec<Cow<'a, [u8]>>),
}

/// Reads a property without interpreting it. None if its type is unknown.
pub fn field<'a>(property: &Property, record: &'a [u8]) -> Result<Option<Field<'a>>> {
    use PropertyType::*;
    let table = Table::root(record)?;
    let slot = property.slot;
    let scalar = |width| Ok(table.raw(slot, width)?.map(|b| Field::Scalar(b.into())));
    let vector = |width| Ok(table.bytes(slot, width)?.map(|b| Field::Vector(b.into(), width)));
    let found = match property.kind {
        Bool | Byte => scalar(1),
        Short | Char => scalar(2),
        Int | Float => scalar(4),
        Long | Double | Date | DateNano | Relation => scalar(8),
        BoolVector | ByteVector | Flex => vector(1),
        ShortVector | CharVector => vector(2),
        IntVector | FloatVector => vector(4),
        LongVector | DoubleVector | DateVector | DateNanoVector => vector(8),
        String => Ok(table.bytes(slot, 1)?.map(|b| Field::Text(b.into()))),
        StringVector => {
            let texts = table.strings(slot)?;
            Ok(texts.map(|all| Field::Texts(all.into_iter().map(Cow::from).collect())))
        }
        Unknown(_) => return Ok(None),
    };
    found.map(|field| Some(field.unwrap_or(Field::Absent)))
}

fn json<T: Serialize>(items: &[T]) -> Value<'static> {
    Value::Json(serde_json::to_string(items).expect("plain values serialize"))
}
