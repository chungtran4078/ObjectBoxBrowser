//! An open file: its private copy, the grid and the SQL tabs.
use crate::cell::{from_sqlite, full, kind_name, short};
use crate::edit::{has_unknown_type, locked};
use crate::filter::{self, Filter, Sort};
use crate::input::is_editable;
use crate::jobs::Job;
use crate::snapshot::{Snapshot, Snapshots};
use crate::update::{self, Updated};
use crate::{Emit, Error, Result, lock};
use obx_sql::obx_reader::lmdb::Env;
use obx_sql::obx_reader::{Database, Entity, Records, Value, decode};
use obx_sql::rusqlite::params_from_iter;
use obx_sql::{Kind, SqlConnection, SqlDatabase};
use serde::Serialize;
use serde_json::value::{RawValue, to_raw_value};
use serde_json::{Value as Json, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Limits for the rows of a query that stay in memory.
const MAX_ROWS: usize = 100_000;
const MAX_BYTES: usize = 64 << 20;
/// Rows that are ready before the interface hears of them for the first time.
const FIRST_ROWS: usize = 200;
const TICK: Duration = Duration::from_millis(150);
/// Most rows in one answer.
const MAX_PAGE: usize = 1000;

pub struct Session {
    pub source: PathBuf,
    /// Transaction number of the copy. It grows with every change of the file.
    pub version: u64,
    db: SqlDatabase,
    kinds: Vec<Vec<Kind>>,
    grid_connection: Mutex<SqlConnection>,
    grid: Mutex<Arc<Grid>>,
    tabs: Mutex<HashMap<String, Arc<Tab>>>,
    // Dropped last: the fields above have the copy open.
    snapshot: Snapshot,
}

/// The matching IDs of the entity in view, in display order.
#[derive(Default)]
struct Grid {
    job: String,
    entity: usize,
    ids: Mutex<Vec<i64>>,
    complete: AtomicBool,
}

struct Tab {
    connection: Mutex<SqlConnection>,
    result: Mutex<Arc<Rows>>,
}

#[derive(Default)]
struct Rows {
    sql: String,
    rows: Mutex<Vec<Box<RawValue>>>,
}

#[derive(Serialize)]
pub struct EntityInfo {
    /// The name in SQL. Differs from the entity's own name if two names clash.
    pub name: String,
    pub original: String,
    /// Known at once, while counting may take a moment.
    pub empty: bool,
    /// Why no record can be changed: `sync` or `time_series`.
    pub locked: Option<&'static str>,
    /// Records can be deleted, but not updated.
    pub fixed: bool,
    pub columns: Vec<Column>,
}

#[derive(Clone, Serialize)]
pub struct Column {
    pub name: String,
    /// None for computed columns.
    pub kind: Option<&'static str>,
    pub id: bool,
    /// Can be edited. For IDs: can be chosen for new records.
    pub editable: bool,
}

#[derive(Serialize)]
pub struct Finished {
    /// The columns of a query. Also sent as an event, before the first rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<Column>>,
    pub rows: usize,
    pub ms: f64,
    /// More rows exist than are kept in memory.
    pub cut: bool,
    /// A join had to scan a table for every row.
    pub slow: bool,
    /// The result of an UPDATE. The file does not have it yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated: Option<Vec<Updated>>,
}

/// Receives the kinds and values of a row. Returns false to stop.
type EachRow<'a> = &'a mut dyn FnMut(&[Kind], &[Value]) -> Result<bool>;

/// What an export reads.
pub struct Source {
    pub columns: Vec<(String, Kind)>,
    rows: SourceRows,
}

enum SourceRows {
    Entity { entity: usize, ids: Vec<i64> },
    Query(String),
}

impl Source {
    /// Number of rows, if known before reading them.
    pub fn len(&self) -> Option<usize> {
        match &self.rows {
            SourceRows::Entity { ids, .. } => Some(ids.len()),
            SourceRows::Query(_) => None,
        }
    }
}

/// Tells the interface about progress, but not too often.
struct Ticker {
    last: Option<Instant>,
}

impl Ticker {
    fn due(&mut self, rows: usize) -> bool {
        let due = match self.last {
            None => rows >= FIRST_ROWS,
            Some(last) => rows.is_multiple_of(64) && last.elapsed() >= TICK,
        };
        if due {
            self.last = Some(Instant::now());
        }
        due
    }
}

impl Session {
    pub fn open(snapshots: &Snapshots, source: &Path) -> Result<Session> {
        let snapshot = snapshots.create(source)?;
        let version = Env::open(snapshot.path())?.txn_id();
        let db = SqlDatabase::open(snapshot.path())?;
        let kinds = |e: &Entity| {
            e.properties.iter().map(|p| Kind::of(p.kind, p.is_unsigned())).collect::<Vec<_>>()
        };
        Ok(Session {
            source: source.to_owned(),
            version,
            kinds: db.database().entities().iter().map(kinds).collect(),
            grid_connection: Mutex::new(db.connect()?),
            grid: Mutex::default(),
            tabs: Mutex::default(),
            db,
            snapshot,
        })
    }

    pub fn entities(&self) -> Vec<EntityInfo> {
        let entities = self.db.database().entities().iter().zip(self.db.tables());
        let info = entities.enumerate().map(|(i, (entity, table))| EntityInfo {
            name: table.name.clone(),
            original: entity.name.clone(),
            empty: self.is_empty(entity),
            locked: locked(entity),
            fixed: has_unknown_type(entity),
            columns: (table.columns.iter().zip(&entity.properties).zip(&self.kinds[i]))
                .map(|((name, property), kind)| Column {
                    name: name.clone(),
                    kind: Some(kind_name(*kind)),
                    id: property.is_id(),
                    editable: if property.is_id() {
                        property.is_assignable()
                    } else {
                        is_editable(property)
                    },
                })
                .collect(),
        });
        info.collect()
    }

    /// False if the entity is damaged, so that it stays visible.
    fn is_empty(&self, entity: &Entity) -> bool {
        let mut records = self.db.database().records(entity);
        records.seek(i64::MIN).and_then(|()| records.id()).is_ok_and(|id| id.is_none())
    }

    /// The record count of each entity, emitted on the way and returned together, because the
    /// interface ignores events that arrive after the answer. Damaged ones get an error instead.
    pub fn count(&self, emit: Emit, job: &Job) -> Result<Vec<Json>> {
        let mut counts = Vec::new();
        for (index, entity) in self.db.database().entities().iter().enumerate() {
            job.check()?;
            let found = match self.db.database().count(entity) {
                Ok(count) => json!({ "entity": index, "count": count }),
                Err(error) => json!({ "entity": index, "error": error.to_string() }),
            };
            emit(found.clone());
            counts.push(found);
        }
        Ok(counts)
    }

    pub fn database(&self) -> &Database {
        self.db.database()
    }

    pub fn kinds(&self, entity: usize) -> &[Kind] {
        &self.kinds[entity]
    }

    /// The private copy that the session reads.
    pub fn copy_path(&self) -> &Path {
        self.snapshot.path()
    }

    pub fn entity(&self, index: usize) -> Result<&Entity> {
        let entity = self.db.database().entities().get(index);
        entity.ok_or_else(|| Error::new("This entity does not exist."))
    }

    fn damaged(&self, entity: usize, error: obx_sql::obx_reader::Error) -> Error {
        Error::new(format!("{}: {error}", self.db.tables()[entity].name))
    }

    /// Finds the records for the grid. The interface may fetch rows after the first event.
    pub fn open_grid(
        &self,
        id: &str,
        entity: usize,
        filters: &[Filter],
        sort: Option<&Sort>,
        job: &Job,
        emit: Emit,
    ) -> Result<Finished> {
        self.entity(entity)?;
        let (sql, values) =
            filter::query(&self.db.tables()[entity], &self.kinds[entity], filters, sort)?;
        let grid = Arc::new(Grid { job: id.to_owned(), entity, ..Grid::default() });
        let connection = lock(&self.grid_connection);
        job.watch(connection.canceller());
        job.check()?;
        *lock(&self.grid) = grid.clone();
        let start = Instant::now();
        let mut ticker = Ticker { last: None };
        let run = || -> Result<usize> {
            let mut statement = connection.prepare(&sql)?;
            let mut rows = statement.query(params_from_iter(values))?;
            let mut count = 0;
            while let Some(row) = rows.next()? {
                job.check()?;
                lock(&grid.ids).push(row.get(0)?);
                count += 1;
                if ticker.due(count) {
                    emit(json!({ "rows": count }));
                }
            }
            Ok(count)
        };
        let rows = job.explain(run())?;
        lock(&grid.ids).shrink_to_fit();
        grid.complete.store(true, Relaxed);
        Ok(Finished { columns: None, rows, ms: ms(start), cut: false, slow: false, updated: None })
    }

    fn grid(&self, id: &str) -> Result<Arc<Grid>> {
        let grid = lock(&self.grid).clone();
        if grid.job == id { Ok(grid) } else { Err(Error::cancelled()) }
    }

    /// IDs of the rows `start..end`, as text because JavaScript would round large ones.
    pub fn grid_ids(&self, id: &str, start: usize, end: usize) -> Result<Vec<String>> {
        let grid = self.grid(id)?;
        let ids = lock(&grid.ids);
        let ids = ids.get(start..end.min(ids.len())).unwrap_or_default();
        Ok(ids.iter().map(i64::to_string).collect())
    }

    /// Rows `start..end` of the grid, each with the ID first.
    pub fn grid_rows(&self, id: &str, start: usize, end: usize) -> Result<Vec<Vec<Json>>> {
        let grid = self.grid(id)?;
        let ids = slice(&lock(&grid.ids), start, end);
        let entity = self.entity(grid.entity)?;
        let mut records = self.db.database().records(entity);
        let kinds = &self.kinds[grid.entity];
        let row = |id: i64| {
            let values =
                read(&mut records, entity, id).map_err(|e| self.damaged(grid.entity, e))?;
            let cells = values.iter().zip(kinds).map(|(value, kind)| short(*kind, value));
            Ok(std::iter::once(json!(id.to_string())).chain(cells).collect())
        };
        ids.into_iter().map(row).collect()
    }

    /// All values of a record in full.
    pub fn record(&self, entity: usize, id: i64) -> Result<Vec<Json>> {
        let info = self.entity(entity)?;
        let mut records = self.db.database().records(info);
        let values = read(&mut records, info, id).map_err(|e| self.damaged(entity, e))?;
        Ok(values.iter().zip(&self.kinds[entity]).map(|(value, kind)| full(*kind, value)).collect())
    }

    /// Runs a query and keeps the first rows. Emits the columns, then the number of rows.
    pub fn run_sql(&self, tab: &str, sql: &str, job: &Job, emit: Emit) -> Result<Finished> {
        let tab = self.tab(tab)?;
        let connection = lock(&tab.connection);
        job.watch(connection.canceller());
        job.check()?;
        let result = Arc::new(Rows { sql: sql.to_owned(), rows: Mutex::default() });
        *lock(&tab.result) = result.clone();
        let start = Instant::now();
        // This connection only reads, so it refuses an UPDATE. The other one also explains other
        // problems with the same words.
        if connection.prepare(sql).is_err() {
            let updated = job.explain(update::run(self, &self.db, sql, job))?;
            return Ok(Finished {
                columns: Some(Vec::new()),
                rows: updated.iter().filter(|one| one.is_change()).count(),
                ms: ms(start),
                cut: false,
                slow: false,
                updated: Some(updated),
            });
        }
        let run = || -> Result<(Vec<Column>, usize, bool)> {
            let mut statement = connection.prepare(sql)?;
            job.check()?;
            let columns = columns(&statement);
            let info = columns.iter().map(|(name, kind)| Column {
                name: name.clone(),
                kind: kind.map(kind_name),
                id: false,
                editable: false,
            });
            let info: Vec<_> = info.collect();
            emit(json!({ "columns": info }));
            let mut ticker = Ticker { last: None };
            let (mut count, mut bytes) = (0, 0);
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                job.check()?;
                if count == MAX_ROWS || bytes >= MAX_BYTES {
                    return Ok((info, count, true));
                }
                let mut cells = Vec::with_capacity(columns.len());
                for (i, (_, kind)) in columns.iter().enumerate() {
                    cells.push(short(kind.unwrap_or(Kind::Text), &from_sqlite(row.get_ref(i)?)));
                }
                let cells = to_raw_value(&cells)?;
                bytes += cells.get().len() + size_of::<Box<RawValue>>();
                lock(&result.rows).push(cells);
                count += 1;
                if ticker.due(count) {
                    emit(json!({ "rows": count }));
                }
            }
            Ok((info, count, false))
        };
        let (columns, rows, cut) = job.explain(run())?;
        let slow = connection.used_slow_lookup();
        Ok(Finished { columns: Some(columns), rows, ms: ms(start), cut, slow, updated: None })
    }

    fn tab(&self, id: &str) -> Result<Arc<Tab>> {
        let mut tabs = lock(&self.tabs);
        if let Some(tab) = tabs.get(id) {
            return Ok(tab.clone());
        }
        let connection = Mutex::new(self.db.connect()?);
        let tab = Arc::new(Tab { connection, result: Mutex::default() });
        tabs.insert(id.to_owned(), tab.clone());
        Ok(tab)
    }

    pub fn close_tab(&self, id: &str) {
        lock(&self.tabs).remove(id);
    }

    fn result(&self, tab: &str) -> Result<Arc<Rows>> {
        let tab = lock(&self.tabs).get(tab).cloned();
        let tab = tab.ok_or_else(|| Error::new("Run the query first."))?;
        Ok(lock(&tab.result).clone())
    }

    pub fn sql_rows(&self, tab: &str, start: usize, end: usize) -> Result<Vec<Box<RawValue>>> {
        Ok(slice(&lock(&self.result(tab)?.rows), start, end))
    }

    /// All values of a result row in full. Runs the query again up to this row.
    pub fn sql_record(&self, tab: &str, index: usize, job: &Job) -> Result<Vec<Json>> {
        let result = self.result(tab)?;
        let shown = lock(&result.rows).get(index).cloned();
        let source = Source { columns: Vec::new(), rows: SourceRows::Query(result.sql.clone()) };
        let (mut at, mut found, mut same) = (0, Vec::new(), false);
        self.read(&source, job, &mut |kinds, values| {
            if at == index {
                let cells = || values.iter().zip(kinds);
                let short: Vec<_> = cells().map(|(value, kind)| short(*kind, value)).collect();
                same = shown.as_ref().is_some_and(|row| {
                    serde_json::to_string(&short).is_ok_and(|text| text == row.get())
                });
                found = cells().map(|(value, kind)| full(*kind, value)).collect();
            }
            at += 1;
            Ok(at <= index)
        })?;
        if !same {
            return Err(Error::new("This query returns other rows each time it runs."));
        }
        Ok(found)
    }

    /// The rows of the grid in their order, or only the given ones, with the chosen columns.
    pub fn grid_source(&self, id: &str, only: Option<HashSet<i64>>) -> Result<Source> {
        let grid = self.grid(id)?;
        if !grid.complete.load(Relaxed) {
            return Err(Error::new(
                "The rows are still loading. Try again when they are complete.",
            ));
        }
        let names = &self.db.tables()[grid.entity].columns;
        let columns = names.iter().cloned().zip(self.kinds[grid.entity].iter().copied()).collect();
        let mut ids = lock(&grid.ids).clone();
        if let Some(only) = only {
            ids.retain(|id| only.contains(id));
        }
        Ok(Source { columns, rows: SourceRows::Entity { entity: grid.entity, ids } })
    }

    /// The complete result of the last query in a tab.
    pub fn sql_source(&self, tab: &str) -> Result<Source> {
        let sql = self.result(tab)?.sql.clone();
        let connection = self.db.connect()?;
        let columns = columns(&connection.prepare(&sql)?);
        let names = obx_sql::unique(columns.iter().map(|(name, _)| name.as_str()));
        let kinds = columns.iter().map(|(_, kind)| kind.unwrap_or(Kind::Text));
        Ok(Source { columns: names.into_iter().zip(kinds).collect(), rows: SourceRows::Query(sql) })
    }

    /// Calls `each` with the kinds and values of every row until it returns false.
    pub fn read(&self, source: &Source, job: &Job, each: EachRow) -> Result<()> {
        match &source.rows {
            SourceRows::Entity { entity, ids } => {
                let info = self.entity(*entity)?;
                let mut records = self.db.database().records(info);
                for id in ids {
                    job.check()?;
                    let values =
                        read(&mut records, info, *id).map_err(|e| self.damaged(*entity, e))?;
                    if !each(&self.kinds[*entity], &values)? {
                        break;
                    }
                }
                Ok(())
            }
            SourceRows::Query(sql) => {
                let connection = self.db.connect()?;
                job.watch(connection.canceller());
                let mut run = || -> Result<()> {
                    let mut statement = connection.prepare(sql)?;
                    let kinds: Vec<_> = (columns(&statement).into_iter())
                        .map(|(_, kind)| kind.unwrap_or(Kind::Text))
                        .collect();
                    let mut rows = statement.query([])?;
                    while let Some(row) = rows.next()? {
                        job.check()?;
                        let mut values = Vec::with_capacity(kinds.len());
                        for i in 0..kinds.len() {
                            values.push(from_sqlite(row.get_ref(i)?));
                        }
                        if !each(&kinds, &values)? {
                            break;
                        }
                    }
                    Ok(())
                };
                job.explain(run())
            }
        }
    }
}

fn read<'a>(
    records: &mut Records<'a>,
    entity: &Entity,
    id: i64,
) -> obx_sql::obx_reader::Result<Vec<Value<'a>>> {
    records.seek(id)?;
    if records.id()? != Some(id) {
        return Err(obx_sql::obx_reader::Error::Corrupt("a record is missing"));
    }
    let data = records.data()?;
    entity.properties.iter().map(|property| decode(property, data)).collect()
}

fn columns(statement: &obx_sql::rusqlite::Statement) -> Vec<(String, Option<Kind>)> {
    let columns = statement.columns();
    columns.map(|c| (c.name().to_owned(), c.decl_type().and_then(Kind::from_declaration))).collect()
}

fn slice<T: Clone>(items: &[T], start: usize, end: usize) -> Vec<T> {
    let end = end.min(items.len()).min(start.saturating_add(MAX_PAGE));
    items.get(start..end).unwrap_or_default().to_vec()
}

fn ms(start: Instant) -> f64 {
    (start.elapsed().as_secs_f64() * 1e4).round() / 10.0
}
