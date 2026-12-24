//! Writes to ObjectBox databases through the official library, which the user has to provide.
//!
//! This is the only crate that may change a user's database.
mod encode;
mod in_use;
mod library;
mod store;

pub use encode::{Field, encode, fields};
pub use in_use::{User, user_of};
pub use library::Library;
pub use store::{Mode, Store, Transaction};

/// An error of the library, or a failure to load it.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    /// The code in `objectbox.h`, or 0 if the error comes from elsewhere.
    pub code: i32,
    pub message: String,
}

impl Error {
    /// A unique value exists already.
    pub const UNIQUE: i32 = 10201;
    pub const DATABASE_FULL: i32 = 10101;

    fn new(message: impl Into<String>) -> Error {
        Error { code: 0, message: message.into() }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
