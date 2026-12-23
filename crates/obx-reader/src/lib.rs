//! Reads ObjectBox database files without the ObjectBox library.
mod bytes;
mod error;
mod flat;
pub mod lmdb;
mod schema;

pub use error::{Error, Result};
pub use schema::{Entity, Property, PropertyType};

use std::path::Path;

pub struct Database {
    entities: Vec<Entity>,
}

impl Database {
    /// Opens a private copy of a `data.mdb` file. The file must not change while it is open.
    pub fn open(path: impl AsRef<Path>) -> Result<Database> {
        let env = lmdb::Env::open(path.as_ref())?;
        Ok(Database { entities: schema::read(&env)? })
    }

    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }
}
