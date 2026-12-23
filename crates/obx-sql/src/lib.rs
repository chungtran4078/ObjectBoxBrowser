//! Runs read-only SQL on ObjectBox database files.
mod index;
mod kind;
mod names;
mod table;

pub use kind::Kind;
pub use names::{quote, unique};
pub use obx_reader;
pub use rusqlite;

use obx_reader::Database;
use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::{Batch, Connection, ErrorCode, InterruptHandle, Statement};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Memory for lookup indexes per open file.
const INDEX_BUDGET: usize = 128 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Read(#[from] obx_reader::Error),
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error("only queries that read data are allowed")]
    NotAQuery,
    #[error("run one statement at a time")]
    SeveralStatements,
}

pub type Result<T> = std::result::Result<T, Error>;

/// SQL names of an entity. Same order as `Database::entities` and `Entity::properties`.
#[derive(Clone, Debug)]
pub struct TableNames {
    pub name: String,
    pub columns: Vec<String>,
}

pub(crate) struct Shared {
    db: Database,
    tables: Vec<TableNames>,
    indexes: index::Cache,
}

/// Signals between a running query and the thread that watches it.
#[derive(Default)]
pub(crate) struct Activity {
    cancelled: AtomicBool,
    slow_lookup: AtomicBool,
}

/// An open file. Connections made from it share the lookup indexes.
#[derive(Clone)]
pub struct SqlDatabase {
    shared: Arc<Shared>,
}

impl SqlDatabase {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::with_index_budget(path, INDEX_BUDGET)
    }

    pub fn with_index_budget(path: impl AsRef<Path>, bytes: usize) -> Result<Self> {
        let db = Database::open(path)?;
        let names = names::unique(db.entities().iter().map(|e| e.name.as_str()));
        let columns = db
            .entities()
            .iter()
            .map(|e| names::unique(e.properties.iter().map(|p| p.name.as_str())));
        let tables =
            names.into_iter().zip(columns).map(|(name, columns)| TableNames { name, columns });
        let tables = tables.collect();
        Ok(SqlDatabase {
            shared: Arc::new(Shared { db, tables, indexes: index::Cache::new(bytes) }),
        })
    }

    pub fn database(&self) -> &Database {
        &self.shared.db
    }

    pub fn tables(&self) -> &[TableNames] {
        &self.shared.tables
    }

    /// Creates a connection. Each thread that runs queries needs its own.
    pub fn connect(&self) -> Result<SqlConnection> {
        let mut conn = Connection::open_in_memory()?;
        // Large sorts go to disk instead of memory.
        conn.execute_batch("PRAGMA temp_store = FILE; PRAGMA cache_size = -32000;")?;
        let activity = Arc::new(Activity::default());
        table::attach(
            &conn,
            &table::Aux { shared: self.shared.clone(), activity: activity.clone() },
        )?;
        conn.authorizer(Some(authorize))?;
        Ok(SqlConnection { conn, activity })
    }
}

/// Allows what plain queries need and nothing else.
fn authorize(context: AuthContext<'_>) -> Authorization {
    match context.action {
        AuthAction::Select | AuthAction::Read { .. } | AuthAction::Recursive => {
            Authorization::Allow
        }
        AuthAction::Function { function_name } if function_name != "load_extension" => {
            Authorization::Allow
        }
        _ => Authorization::Deny,
    }
}

pub struct SqlConnection {
    conn: Connection,
    activity: Arc<Activity>,
}

impl SqlConnection {
    /// Prepares a single read-only statement and clears an earlier cancellation.
    pub fn prepare(&self, sql: &str) -> Result<Statement<'_>> {
        self.activity.cancelled.store(false, Relaxed);
        self.activity.slow_lookup.store(false, Relaxed);
        let mut batch = Batch::new(&self.conn, sql);
        let first = batch.next().map_err(|error| match error.sqlite_error_code() {
            Some(ErrorCode::AuthorizationForStatementDenied) => Error::NotAQuery,
            _ => Error::Sql(error),
        });
        let statement = first?.ok_or(Error::NotAQuery)?;
        if !matches!(batch.next(), Ok(None)) {
            return Err(Error::SeveralStatements);
        }
        if !statement.readonly() || statement.column_count() == 0 {
            return Err(Error::NotAQuery);
        }
        Ok(statement)
    }

    /// True if the last query had to scan a table for every lookup and may have been slow.
    pub fn used_slow_lookup(&self) -> bool {
        self.activity.slow_lookup.load(Relaxed)
    }

    /// A handle that stops the running query from another thread.
    pub fn canceller(&self) -> Canceller {
        Canceller { interrupt: self.conn.get_interrupt_handle(), activity: self.activity.clone() }
    }
}

pub struct Canceller {
    interrupt: InterruptHandle,
    activity: Arc<Activity>,
}

impl Canceller {
    pub fn cancel(&self) {
        self.activity.cancelled.store(true, Relaxed);
        self.interrupt.interrupt();
    }
}
