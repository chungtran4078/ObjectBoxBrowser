//! Changes of many records at once, by an UPDATE statement or one value for all of them. They
//! become changes like those made by hand, which wait for the review.
use crate::jobs::Job;
use crate::session::Session;
use crate::{Error, Result, edit, input};
use obx_sql::obx_reader::{Entity, PropertyType};
use obx_sql::rusqlite::types::Value;
use obx_sql::{Kind, SqlDatabase};
use obx_writer::{Field, fields};
use serde::Serialize;

/// Most text in one answer.
const MAX_BYTES: usize = 64 << 20;

/// A record and the values that the statement sets.
#[derive(Serialize)]
pub struct Updated {
    entity: usize,
    id: String,
    /// Column position, the value in the form that `input::parse` reads, and whether the file has
    /// this value already.
    set: Vec<(usize, Option<String>, bool)>,
}

impl Updated {
    pub fn is_change(&self) -> bool {
        self.set.iter().any(|(_, _, same)| !same)
    }
}

pub fn run(session: &Session, db: &SqlDatabase, sql: &str, job: &Job) -> Result<Vec<Updated>> {
    let connection = db.connect_for_update(edit::MAX_CHANGES)?;
    job.watch(connection.canceller());
    job.check()?;
    let update = connection.run(sql)?;
    let entity = unlocked(session, update.entity)?;
    let names = &db.tables()[update.entity].columns;
    let mut columns = Vec::new();
    for column in &update.columns {
        // The hidden `rowid` is the ID.
        let name = column.map_or("rowid", |column| &names[column]);
        let property = column.map(|column| (column, &entity.properties[column]));
        match property {
            Some((column, property)) if !property.is_id() && input::is_editable(property) => {
                columns.push((column, property, session.kinds(update.entity)[column]));
            }
            _ => return Err(named(name, Error::new("This field cannot be edited."))),
        }
    }
    let (mut updated, mut bytes) = (Vec::new(), 0);
    for (id, values) in update.rows {
        job.check()?;
        let current = current(session, entity, id)?;
        let mut set = Vec::new();
        for ((column, property, kind), value) in columns.iter().zip(values) {
            let new = text(*kind, property.kind, value).and_then(|text| {
                let field = input::parse(property, text.as_deref())?;
                Ok((text, field))
            });
            let (text, field) = new.map_err(|error| named(&names[*column], error))?;
            bytes += text.as_ref().map_or(0, String::len);
            limit(bytes)?;
            set.push((*column, text, field == current[*column]));
        }
        updated.push(Updated { entity: update.entity, id: id.to_string(), set });
    }
    Ok(updated)
}

/// The same value for one column of many records.
pub fn set_value(
    session: &Session,
    entity: usize,
    column: usize,
    ids: &[String],
    value: Option<&str>,
    job: &Job,
) -> Result<Vec<Updated>> {
    let position = entity;
    let entity = unlocked(session, position)?;
    let property = entity.properties.get(column);
    let property = property.ok_or_else(|| Error::new("This column does not exist."))?;
    if property.is_id() || !input::is_editable(property) {
        return Err(Error::new("This field cannot be edited."));
    }
    let max = edit::MAX_CHANGES;
    if ids.len() > max {
        return Err(Error::new(format!("Apply at most {max} changes at once.")));
    }
    limit(value.map_or(0, str::len) * ids.len())?;
    let field = input::parse(property, value)?;
    let change = |id: &String| {
        job.check()?;
        let same = current(session, entity, crate::id(id)?)?[column] == field;
        let set = vec![(column, value.map(str::to_owned), same)];
        Ok(Updated { entity: position, id: id.clone(), set })
    };
    ids.iter().map(change).collect()
}

fn unlocked(session: &Session, entity: usize) -> Result<&Entity> {
    let entity = session.entity(entity)?;
    if edit::locked(entity).is_some() {
        return Err(Error::new(format!("Records of {} cannot be changed.", entity.name)));
    }
    Ok(entity)
}

fn current<'a>(session: &'a Session, entity: &Entity, id: i64) -> Result<Vec<Field<'a>>> {
    let record = session.database().record(entity, id)?;
    let record = record.ok_or_else(|| Error::new("This record does not exist."))?;
    let fields = fields(entity, record)?;
    fields.ok_or_else(|| Error::new("This record has a field of an unknown type."))
}

fn limit(bytes: usize) -> Result<()> {
    if bytes > MAX_BYTES {
        return Err(Error::new("The new values are too large. Change fewer records at once."));
    }
    Ok(())
}

/// Says which column is meant, because the statement can set several.
fn named(column: &str, error: Error) -> Error {
    Error { message: format!("{column}: {}", error.message), ..error }
}

/// As SQLite writes numbers into text, with a decimal point.
fn real_text(value: f64) -> String {
    format!("{value:?}")
}

/// What a user would type for this value.
fn text(kind: Kind, property: PropertyType, value: Value) -> Result<Option<String>> {
    // Whole numbers that SQL calculated as REAL, such as `total * 2`. Larger ones are not exact.
    let is_whole = |f: f64| f.fract() == 0.0 && f.abs() < 9e15;
    Ok(Some(match (kind, value) {
        (_, Value::Null) => return Ok(None),
        (Kind::Bytes, Value::Blob(bytes)) => bytes.iter().map(|b| format!("{b:02x}")).collect(),
        (Kind::Bytes, _) => return Err(Error::new("Write bytes as x'0aff'.")),
        (_, Value::Blob(_)) => return Err(Error::new("Bytes do not fit into this field.")),
        (Kind::Bool, Value::Integer(i @ (0 | 1))) => (i == 1).to_string(),
        (Kind::Unsigned, Value::Integer(i)) => (i as u64).to_string(),
        (_, Value::Integer(i)) => i.to_string(),
        (Kind::Text | Kind::List, Value::Real(f)) => real_text(f),
        (Kind::Real, Value::Real(f)) if property == PropertyType::Float => (f as f32).to_string(),
        (Kind::Real, Value::Real(f)) => f.to_string(),
        (_, Value::Real(f)) if is_whole(f) => (f as i64).to_string(),
        (_, Value::Real(f)) => f.to_string(),
        (_, Value::Text(text)) => text,
    }))
}
