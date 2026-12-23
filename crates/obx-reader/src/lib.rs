//! Reads ObjectBox database files without the ObjectBox library.
mod bytes;
mod error;
pub mod lmdb;

pub use error::{Error, Result};
