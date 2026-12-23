//! Entity definitions that ObjectBox stores inside every database.
use crate::flat::Table;
use crate::lmdb::Env;
use crate::{Error, Result};

const FLAG_ID: u32 = 1;
const FLAG_UNSIGNED: u32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyType {
    Bool,
    Byte,
    Short,
    Char,
    Int,
    Long,
    Float,
    Double,
    String,
    Date,
    Relation,
    DateNano,
    Flex,
    BoolVector,
    ByteVector,
    ShortVector,
    CharVector,
    IntVector,
    LongVector,
    FloatVector,
    DoubleVector,
    StringVector,
    DateVector,
    DateNanoVector,
    Unknown(u16),
}

impl PropertyType {
    fn from_code(code: u16) -> Self {
        use PropertyType::*;
        match code {
            1 => Bool,
            2 => Byte,
            3 => Short,
            4 => Char,
            5 => Int,
            6 => Long,
            7 => Float,
            8 => Double,
            9 => String,
            10 => Date,
            11 => Relation,
            12 => DateNano,
            13 => Flex,
            22 => BoolVector,
            23 => ByteVector,
            24 => ShortVector,
            25 => CharVector,
            26 => IntVector,
            27 => LongVector,
            28 => FloatVector,
            29 => DoubleVector,
            30 => StringVector,
            31 => DateVector,
            32 => DateNanoVector,
            other => Unknown(other),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Property {
    pub name: String,
    pub kind: PropertyType,
    pub flags: u32,
    /// Offset of the field in the FlatBuffers vtable of a record.
    pub slot: usize,
}

impl Property {
    pub fn is_id(&self) -> bool {
        self.flags & FLAG_ID != 0
    }

    pub fn is_unsigned(&self) -> bool {
        self.flags & FLAG_UNSIGNED != 0
    }
}

#[derive(Clone, Debug)]
pub struct Entity {
    pub id: u32,
    pub name: String,
    pub properties: Vec<Property>,
}

/// Vtable offset of the n-th field of a FlatBuffers table.
const fn slot(field: usize) -> usize {
    4 + 2 * field
}

/// Entities live under the keys 0x00000000 | n. Entry 0 holds store metadata and is skipped.
pub(crate) fn read(env: &Env) -> Result<Vec<Entity>> {
    let mut cursor = env.cursor();
    cursor.seek(&1u64.to_be_bytes())?;
    let mut entities = Vec::new();
    while let Some(key) = cursor.key()? {
        if key.len() != 8 || !key.starts_with(&[0; 4]) {
            break;
        }
        entities.push(entity(Table::root(cursor.value()?)?)?);
        cursor.next()?;
    }
    if entities.is_empty() {
        return Err(Error::NotADatabase);
    }
    Ok(entities)
}

fn entity(table: Table) -> Result<Entity> {
    let id = table.scalar(slot(1))?.map(u32::from_le_bytes);
    Ok(Entity {
        // Entity IDs share 32 bits with a 3-bit key prefix and a 2-bit width tag.
        id: id.filter(|id| (1..1 << 24).contains(id)).ok_or(Error::Corrupt("entity ID"))?,
        name: text(&table, slot(3))?,
        properties: table.tables(slot(4))?.into_iter().map(property).collect::<Result<_>>()?,
    })
}

fn property(table: Table) -> Result<Property> {
    let position = table.scalar(slot(8))?.map(u16::from_le_bytes);
    Ok(Property {
        name: text(&table, slot(6))?,
        kind: PropertyType::from_code(table.scalar(slot(7))?.map_or(0, u16::from_le_bytes)),
        slot: position.ok_or(Error::Corrupt("property position"))? as usize,
        flags: table.scalar(slot(9))?.map_or(0, u32::from_le_bytes),
    })
}

fn text(table: &Table, slot: usize) -> Result<String> {
    let raw = table.bytes(slot, 1)?.ok_or(Error::Corrupt("missing name"))?;
    Ok(String::from_utf8_lossy(raw).into_owned())
}
