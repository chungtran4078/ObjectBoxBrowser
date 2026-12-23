//! Reads ObjectBox database files without the ObjectBox library.
mod bytes;
mod error;
mod flat;
pub mod lmdb;
mod records;
mod schema;
mod value;

pub use error::{Error, Result};
pub use records::Records;
pub use schema::{Entity, Property, PropertyType};
pub use value::{Field, Value, decode, field};

use std::path::Path;

pub struct Database {
    env: lmdb::Env,
    entities: Vec<Entity>,
}

impl Database {
    /// Opens a private copy of a `data.mdb` file. The file must not change while it is open.
    pub fn open(path: impl AsRef<Path>) -> Result<Database> {
        let env = lmdb::Env::open(path.as_ref())?;
        let entities = schema::read(&env)?;
        Ok(Database { env, entities })
    }

    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    pub fn records(&self, entity: &Entity) -> Records<'_> {
        Records::new(self.env.cursor(), entity.id)
    }

    /// The stored bytes of one record.
    pub fn record(&self, entity: &Entity, id: i64) -> Result<Option<&[u8]>> {
        let mut records = self.records(entity);
        records.seek(id)?;
        if records.id()? == Some(id) { records.data().map(Some) } else { Ok(None) }
    }

    /// Counts records by walking their keys. Record contents are not read.
    pub fn count(&self, entity: &Entity) -> Result<u64> {
        let mut records = self.records(entity);
        records.seek(0)?;
        let mut count = 0;
        while records.id()?.is_some() {
            count += 1;
            records.next()?;
        }
        Ok(count)
    }
}
