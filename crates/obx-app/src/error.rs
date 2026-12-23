use serde::Serialize;

/// A failure in words that can be shown to the user.
#[derive(Debug, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    pub message: String,
    /// Position of the problem in an SQL text, in UTF-16 units as JavaScript counts them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<usize>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cancelled: bool,
    /// The key of the change that failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Error { message: message.into(), offset: None, cancelled: false, change: None }
    }

    pub fn cancelled() -> Self {
        Error { cancelled: true, ..Error::new("Cancelled") }
    }
}

impl From<obx_sql::rusqlite::Error> for Error {
    fn from(error: obx_sql::rusqlite::Error) -> Self {
        use obx_sql::rusqlite::Error::*;
        match error {
            SqlInputError { msg, sql, offset, .. } => {
                let before = usize::try_from(offset).ok().and_then(|at| sql.get(..at));
                Error { offset: before.map(|s| s.encode_utf16().count()), ..Error::new(msg) }
            }
            SqliteFailure(_, Some(message)) => Error::new(message),
            other => Error::new(other.to_string()),
        }
    }
}

impl From<obx_sql::Error> for Error {
    fn from(error: obx_sql::Error) -> Self {
        match error {
            obx_sql::Error::Sql(error) => error.into(),
            other => Error::new(other.to_string()),
        }
    }
}

impl From<obx_sql::obx_reader::Error> for Error {
    fn from(error: obx_sql::obx_reader::Error) -> Self {
        Error::new(error.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::new(error.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Error::new(error.to_string())
    }
}
