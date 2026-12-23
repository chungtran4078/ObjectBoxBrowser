//! Builds records in the format of ObjectBox.
use flatbuffers::{FlatBufferBuilder, WIPOffset};
use obx_reader::{Entity, Result, field};

pub use obx_reader::Field;

/// All fields of a record in the order of the properties. None if one has an unknown type, because
/// it could not be copied.
pub fn fields<'a>(entity: &Entity, record: &'a [u8]) -> Result<Option<Vec<Field<'a>>>> {
    entity.properties.iter().map(|property| field(property, record)).collect()
}

/// A position in the buffer for texts and vectors, or a number.
enum Part<'a> {
    Offset(WIPOffset<flatbuffers::UnionWIPOffset>),
    Scalar(&'a [u8]),
}

/// Encodes a record from the fields of all properties, in their order.
pub fn encode(entity: &Entity, fields: &[Field]) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    // Texts and vectors must be complete before the table starts.
    let mut parts = Vec::new();
    for (property, field) in entity.properties.iter().zip(fields) {
        let part = match field {
            Field::Absent => continue,
            Field::Scalar(bytes) => Part::Scalar(bytes),
            Field::Text(text) => Part::Offset(builder.create_byte_string(text).as_union_value()),
            Field::Texts(texts) => {
                let texts: Vec<_> = texts.iter().map(|t| builder.create_byte_string(t)).collect();
                Part::Offset(builder.create_vector(&texts).as_union_value())
            }
            Field::Vector(bytes, width) => Part::Offset(vector(&mut builder, bytes, *width)),
        };
        parts.push((property.slot as u16, part));
    }
    // Large fields first, so that no space is lost between them.
    parts.sort_by_key(|(_, part)| match part {
        Part::Scalar(bytes) => std::cmp::Reverse(bytes.len()),
        Part::Offset(_) => std::cmp::Reverse(4),
    });
    let start = builder.start_table();
    for (slot, part) in parts {
        match part {
            Part::Offset(offset) => builder.push_slot_always(slot, offset),
            Part::Scalar(bytes) => match *bytes {
                [a] => builder.push_slot_always(slot, a),
                [a, b] => builder.push_slot_always(slot, u16::from_le_bytes([a, b])),
                [a, b, c, d] => {
                    builder.push_slot_always(slot, u32::from_le_bytes([a, b, c, d]));
                }
                _ => {
                    let bytes = bytes.try_into().expect("scalars have 1, 2, 4 or 8 bytes");
                    builder.push_slot_always(slot, u64::from_le_bytes(bytes));
                }
            },
        }
    }
    let table = builder.end_table(start);
    builder.finish(table, None);
    builder.finished_data().to_vec()
}

fn vector(
    builder: &mut FlatBufferBuilder,
    bytes: &[u8],
    width: usize,
) -> WIPOffset<flatbuffers::UnionWIPOffset> {
    macro_rules! items {
        ($item:ty) => {{
            let chunks = bytes.chunks_exact(size_of::<$item>());
            let item = |b: &[u8]| <$item>::from_le_bytes(b.try_into().expect("exact chunk"));
            builder.create_vector(&chunks.map(item).collect::<Vec<_>>()).as_union_value()
        }};
    }
    match width {
        1 => builder.create_vector(bytes).as_union_value(),
        2 => items!(u16),
        4 => items!(u32),
        _ => items!(u64),
    }
}
