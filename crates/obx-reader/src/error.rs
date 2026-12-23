/// Everything that can go wrong while reading a database file.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("this is not an ObjectBox database")]
    NotADatabase,
    #[error("database version {0} is not supported")]
    UnsupportedVersion(u32),
    #[error("the database is damaged: {0}")]
    Corrupt(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;
