//! UPDATE statements. SQLite works out the new values, but they are only collected. Nothing here
//! can write to a file.
use crate::table::{self, Aux};
use crate::{Activity, Canceller, Error, Result, SqlDatabase, authorize, single};
use rusqlite::Connection;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::types::Value;
use std::sync::{Arc, Mutex, PoisonError};

/// What an UPDATE statement would change.
#[derive(Debug, PartialEq)]
pub struct Update {
    /// Position in `Database::entities`.
    pub entity: usize,
    /// Positions of the columns after SET. None for the hidden `rowid`.
    pub columns: Vec<Option<usize>>,
    /// Object IDs and the new values, in the order of `columns`.
    pub rows: Vec<(i64, Vec<Value>)>,
}

/// Filled while a statement is prepared and run.
#[derive(Default)]
pub(crate) struct Collector {
    table: Option<String>,
    names: Vec<String>,
    pub columns: Vec<Option<usize>>,
    pub rows: Vec<(i64, Vec<Value>)>,
    pub max_rows: usize,
    pub is_full: bool,
}

pub(crate) type Shared = Arc<Mutex<Collector>>;

/// A connection for one UPDATE statement.
pub struct UpdateConnection {
    db: SqlDatabase,
    conn: Connection,
    activity: Arc<Activity>,
    collector: Shared,
}

impl SqlDatabase {
    /// Creates a connection that collects at most `max_rows` changed records.
    pub fn connect_for_update(&self, max_rows: usize) -> Result<UpdateConnection> {
        let mut conn = Connection::open_in_memory()?;
        let activity = Arc::new(Activity::default());
        let collector = Shared::default();
        lock(&collector).max_rows = max_rows;
        let aux = Aux {
            shared: self.shared.clone(),
            activity: activity.clone(),
            collector: Some(collector.clone()),
        };
        table::attach(&conn, &aux)?;
        let seen = collector.clone();
        conn.authorizer(Some(move |context: AuthContext<'_>| match context.action {
            // The tables of SQLite itself cannot be ours, see `names::unique`.
            AuthAction::Update { table_name, column_name }
                if !table_name.starts_with("sqlite_") =>
            {
                let mut seen = lock(&seen);
                seen.table = Some(table_name.to_owned());
                if !seen.names.iter().any(|name| name == column_name) {
                    seen.names.push(column_name.to_owned());
                }
                Authorization::Allow
            }
            _ => authorize(context),
        }))?;
        Ok(UpdateConnection { db: self.clone(), conn, activity, collector })
    }
}

impl UpdateConnection {
    /// Runs the statement. Fails with `NotAQuery` if it is something else than an UPDATE.
    pub fn run(self, sql: &str) -> Result<Update> {
        let mut statement = single(&self.conn, sql)?;
        let (entity, columns) = {
            let mut collector = lock(&self.collector);
            let position =
                self.db.tables().iter().position(|t| Some(&t.name) == collector.table.as_ref());
            let entity = position.ok_or(Error::NotAQuery)?;
            let names = &self.db.tables()[entity].columns;
            let columns: Vec<_> =
                collector.names.iter().map(|set| names.iter().position(|n| n == set)).collect();
            collector.columns = columns.clone();
            (entity, columns)
        };
        if statement.readonly() || statement.column_count() > 0 {
            return Err(Error::NotAQuery);
        }
        let done = statement.execute([]);
        let mut collector = lock(&self.collector);
        if collector.is_full {
            return Err(Error::TooManyRecords(collector.max_rows));
        }
        done?;
        Ok(Update { entity, columns, rows: std::mem::take(&mut collector.rows) })
    }

    pub fn canceller(&self) -> Canceller {
        Canceller { interrupt: self.conn.get_interrupt_handle(), activity: self.activity.clone() }
    }
}

pub(crate) fn lock(collector: &Shared) -> std::sync::MutexGuard<'_, Collector> {
    collector.lock().unwrap_or_else(PoisonError::into_inner)
}
