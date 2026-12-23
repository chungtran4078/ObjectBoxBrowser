//! The SQLite virtual table that reads ObjectBox records on demand.
use crate::index::{Index, hash};
use crate::names::quote;
use crate::{Activity, Shared};
use obx_reader::{PropertyType, Records, Value, decode};
use rusqlite::ffi::{self, SQLITE_INTERRUPT, sqlite3_vtab, sqlite3_vtab_cursor};
use rusqlite::types::{Null, ValueRef};
use rusqlite::vtab::{
    Context, CreateVTab, Filters, IndexConstraintOp, IndexInfo, Module, VTab, VTabConnection,
    VTabCursor, VTabKind,
};
use rusqlite::{Connection, Error, Result};
use std::borrow::Cow;
use std::ffi::{CStr, CString, c_int};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

const MODULE_NAME: &CStr = c"objectbox";

/// What the module needs to create tables on one connection.
#[derive(Clone)]
pub(crate) struct Aux {
    pub shared: Arc<Shared>,
    pub activity: Arc<Activity>,
}

/// Creates one virtual table per entity.
pub(crate) fn attach(conn: &Connection, aux: &Aux) -> Result<()> {
    const MODULE: Module<Table> = Module::read_only_module();
    conn.create_module(MODULE_NAME, &MODULE, Some(aux.clone()))?;
    for (position, table) in aux.shared.tables.iter().enumerate() {
        let name = quote(&table.name);
        conn.execute_batch(&format!(
            "CREATE VIRTUAL TABLE temp.{name} USING objectbox({position})"
        ))?;
    }
    Ok(())
}

fn declared_type(kind: PropertyType) -> &'static str {
    use PropertyType::*;
    match kind {
        Bool | Byte | Short | Char | Int | Long | Date | DateNano | Relation => "INTEGER",
        Float | Double => "REAL",
        ByteVector | Flex | Unknown(_) => "BLOB",
        _ => "TEXT",
    }
}

/// How a column takes part in lookups. Vectors and bytes do not.
fn is_scalar(kind: PropertyType) -> bool {
    kind == PropertyType::String || matches!(declared_type(kind), "INTEGER" | "REAL")
}

/// Query plan bits, passed from `best_index` to `filter`.
mod plan {
    use std::ffi::c_int;
    pub const EQUAL: c_int = 1;
    pub const LOWER: c_int = 2;
    pub const UPPER: c_int = 4;
    pub const DESCENDING: c_int = 8;
    pub const LOOKUP: c_int = 16;
    /// The column of a lookup is stored above the flags.
    pub const COLUMN_SHIFT: c_int = 8;
}

#[repr(C)]
pub(crate) struct Table {
    base: sqlite3_vtab,
    aux: Aux,
    position: usize,
    id_column: Option<c_int>,
}

// SAFETY: SQLite serializes all calls on a connection, and `base` is only used by SQLite.
unsafe impl Send for Table {}

// SAFETY: `base` is the first field and the struct is `repr(C)`.
unsafe impl VTab for Table {
    type Aux = Aux;
    type Cursor<'a> = TableCursor<'a>;

    fn connect(
        _: &mut VTabConnection,
        aux: Option<&Aux>,
        _module: &str,
        _database: &str,
        _table: &str,
        args: &[&str],
    ) -> Result<(Cow<'static, CStr>, Self)> {
        let aux = aux.expect("the module is registered with its data").clone();
        let position = args.first().and_then(|a| a.trim().parse::<usize>().ok());
        let position = position
            .filter(|p| *p < aux.shared.tables.len())
            .ok_or_else(|| Error::ModuleError("unknown entity".into()))?;
        let properties = &aux.shared.db.entities()[position].properties;
        let columns = aux.shared.tables[position].columns.iter().zip(properties);
        let columns: Vec<_> =
            columns.map(|(name, p)| format!("{} {}", quote(name), declared_type(p.kind))).collect();
        let sql = CString::new(format!("CREATE TABLE x({})", columns.join(",")))?;
        let id_column = properties.iter().position(|p| p.is_id()).map(|i| i as c_int);
        Ok((Cow::Owned(sql), Table { base: sqlite3_vtab::default(), aux, position, id_column }))
    }

    fn best_index(&self, info: &mut IndexInfo) -> Result<bool> {
        use IndexConstraintOp::*;
        let is_id = |column: c_int| column == -1 || Some(column) == self.id_column;
        let (mut equal, mut lower, mut upper, mut lookup) = (None, None, None, None);
        for (i, constraint) in info.constraints().enumerate() {
            if !constraint.is_usable() {
                continue;
            }
            let column = constraint.column();
            match constraint.operator() {
                SQLITE_INDEX_CONSTRAINT_EQ if is_id(column) => equal = Some(i),
                SQLITE_INDEX_CONSTRAINT_GT | SQLITE_INDEX_CONSTRAINT_GE if is_id(column) => {
                    lower = Some(i);
                }
                SQLITE_INDEX_CONSTRAINT_LT | SQLITE_INDEX_CONSTRAINT_LE if is_id(column) => {
                    upper = Some(i);
                }
                // A literal is cheaper to scan for than to build an index for.
                SQLITE_INDEX_CONSTRAINT_EQ
                    if is_scalar(self.kind(column))
                        && info.rhs_value(i)?.is_none()
                        && info.collation(i)? == "BINARY" =>
                {
                    lookup = Some((i, column));
                }
                _ => {}
            }
        }

        // `omit` stays unset: SQLite checks every condition again, so a plan may return too many
        // rows but never too few.
        let mut arguments = 0;
        let mut pass = |info: &mut IndexInfo, constraint: usize| {
            arguments += 1;
            info.constraint_usage(constraint).set_argv_index(arguments);
        };
        if let Some(i) = equal {
            pass(info, i);
            info.set_estimated_cost(10.0);
            info.set_estimated_rows(1);
            info.set_idx_num(plan::EQUAL);
            return Ok(true);
        }
        if let Some((i, column)) = lookup {
            pass(info, i);
            info.set_estimated_cost(20.0);
            info.set_estimated_rows(5);
            info.set_idx_num(plan::LOOKUP | column << plan::COLUMN_SHIFT);
            return Ok(true);
        }

        let (mut bits, mut rows) = (0, 1_000_000.0);
        for (bound, bit) in [(lower, plan::LOWER), (upper, plan::UPPER)] {
            if let Some(i) = bound {
                pass(info, i);
                bits |= bit;
                rows /= 4.0;
            }
        }
        let order = info.order_bys().next().map(|o| (o.column(), o.is_order_by_desc()));
        if let (1, Some((column, descending))) = (info.num_of_order_by(), order)
            && is_id(column)
        {
            bits |= if descending { plan::DESCENDING } else { 0 };
            info.set_order_by_consumed(true);
        }
        info.set_estimated_cost(rows * 2.0);
        info.set_estimated_rows(rows as i64);
        info.set_idx_num(bits);
        Ok(true)
    }

    fn open(&self) -> Result<TableCursor<'_>> {
        let db = &self.aux.shared.db;
        Ok(TableCursor {
            base: sqlite3_vtab_cursor::default(),
            table: self,
            records: db.records(&db.entities()[self.position]),
            id: None,
            range: Range::default(),
            lookup: None,
            index: None,
        })
    }
}

impl CreateVTab for Table {
    const KIND: VTabKind = VTabKind::Default;
}

impl Table {
    /// Names the entity, so that the user knows which data is affected.
    fn failed(&self, error: obx_reader::Error) -> Error {
        let name = &self.aux.shared.tables[self.position].name;
        Error::ModuleError(format!("{name}: {error}"))
    }

    fn kind(&self, column: c_int) -> PropertyType {
        self.aux.shared.db.entities()[self.position].properties[column as usize].kind
    }

    fn index(&self, column: usize) -> Result<Option<Arc<Index>>> {
        let (shared, activity) = (&self.aux.shared, &self.aux.activity);
        shared.indexes.get((self.position, column), |max_entries| {
            let entity = &shared.db.entities()[self.position];
            let property = &entity.properties[column];
            let mut records = shared.db.records(entity);
            let mut index = Index::new();
            records.seek(0).map_err(|e| self.failed(e))?;
            while let Some(id) = records.id().map_err(|e| self.failed(e))? {
                // sqlite3_interrupt cannot stop this loop, so it has its own check.
                if activity.cancelled.load(Relaxed) {
                    return Err(Error::SqliteFailure(ffi::Error::new(SQLITE_INTERRUPT), None));
                }
                let value = decode(property, records.data().map_err(|e| self.failed(e))?)
                    .map_err(|e| self.failed(e))?;
                if let Some(hash) = hash(&value) {
                    if index.len() == max_entries {
                        return Ok(None);
                    }
                    index.push((hash, id));
                }
                records.next().map_err(|e| self.failed(e))?;
            }
            Ok(Some(index))
        })
    }
}

/// Inclusive ID range of a scan.
#[derive(Default)]
struct Range {
    low: i64,
    high: i64,
    descending: bool,
}

struct Lookup {
    index: Arc<Index>,
    hash: u64,
    position: usize,
}

#[repr(C)]
pub(crate) struct TableCursor<'a> {
    base: sqlite3_vtab_cursor,
    table: &'a Table,
    records: Records<'a>,
    /// Current record, None at the end.
    id: Option<i64>,
    range: Range,
    lookup: Option<Lookup>,
    /// Kept between calls, because a join calls `filter` once per outer row.
    index: Option<(usize, Option<Arc<Index>>)>,
}

impl TableCursor<'_> {
    fn load(&mut self) -> Result<()> {
        if let Some(lookup) = &self.lookup {
            let entry = lookup.index.get(lookup.position).filter(|e| e.0 == lookup.hash);
            self.id = entry.map(|e| e.1);
            if let Some(id) = self.id {
                self.records.seek(id).map_err(|e| self.table.failed(e))?;
            }
        } else {
            let id = self.records.id().map_err(|e| self.table.failed(e))?;
            self.id = id.filter(|id| (self.range.low..=self.range.high).contains(id));
        }
        Ok(())
    }

    /// Starts a lookup. Returns false if this value has to be searched by scanning.
    fn start_lookup(&mut self, column: usize, value: ValueRef) -> Result<bool> {
        let text = self.table.kind(column as c_int) == PropertyType::String;
        // Only equal storage classes are looked up. Conversions are left to SQLite.
        let key = match value {
            ValueRef::Text(t) if text => Value::Text(t),
            ValueRef::Integer(i) if !text => Value::Int(i),
            ValueRef::Real(f) if !text => Value::Real(f),
            _ => return Ok(false),
        };
        if self.index.as_ref().is_none_or(|(cached, _)| *cached != column) {
            self.index = Some((column, self.table.index(column)?));
        }
        let Some((_, Some(index))) = &self.index else {
            self.table.aux.activity.slow_lookup.store(true, Relaxed);
            return Ok(false);
        };
        let hash = hash(&key).expect("text and numbers have a hash");
        let position = index.partition_point(|entry| entry.0 < hash);
        self.lookup = Some(Lookup { index: index.clone(), hash, position });
        Ok(true)
    }
}

// SAFETY: `base` is the first field and the struct is `repr(C)`.
unsafe impl VTabCursor for TableCursor<'_> {
    fn filter(&mut self, bits: c_int, _: Option<&CStr>, args: &Filters<'_>) -> Result<()> {
        self.id = None;
        self.lookup = None;
        self.range = Range { low: 0, high: i64::MAX, descending: bits & plan::DESCENDING != 0 };
        let mut args = args.iter();

        if bits & plan::LOOKUP != 0 {
            let value = args.next().expect("a lookup has one argument");
            if value == ValueRef::Null {
                return Ok(());
            }
            if self.start_lookup((bits >> plan::COLUMN_SHIFT) as usize, value)? {
                return self.load();
            }
        } else {
            // Bounds that are not integers are ignored here and checked by SQLite.
            let mut bound = |bit| {
                let value = if bits & bit != 0 { args.next() } else { None };
                value.and_then(|v| if let ValueRef::Integer(i) = v { Some(i) } else { None })
            };
            if let Some(id) = bound(plan::EQUAL) {
                (self.range.low, self.range.high) = (id, id);
            }
            if let Some(id) = bound(plan::LOWER) {
                self.range.low = id;
            }
            if let Some(id) = bound(plan::UPPER) {
                self.range.high = id;
            }
        }

        if self.range.high < 0 {
            return Ok(());
        }
        if self.range.descending {
            self.records.seek_back(self.range.high).map_err(|e| self.table.failed(e))?;
        } else {
            self.records.seek(self.range.low).map_err(|e| self.table.failed(e))?;
        }
        self.load()
    }

    fn next(&mut self) -> Result<()> {
        if let Some(lookup) = &mut self.lookup {
            lookup.position += 1;
        } else if self.range.descending {
            self.records.prev().map_err(|e| self.table.failed(e))?;
        } else {
            self.records.next().map_err(|e| self.table.failed(e))?;
        }
        self.load()
    }

    fn eof(&self) -> bool {
        self.id.is_none()
    }

    fn column(&self, ctx: &mut Context, column: c_int) -> Result<()> {
        // The ID comes from the key, which avoids reading the record.
        if Some(column) == self.table.id_column {
            return ctx.set_result(self.id);
        }
        let entity = &self.table.aux.shared.db.entities()[self.table.position];
        let record = self.records.data().map_err(|e| self.table.failed(e))?;
        match decode(&entity.properties[column as usize], record)
            .map_err(|e| self.table.failed(e))?
        {
            Value::Null => ctx.set_result(Null),
            Value::Int(i) => ctx.set_result(i),
            Value::Real(f) => ctx.set_result(f),
            Value::Text(t) => ctx.set_result(ValueRef::Text(t)),
            Value::Blob(b) => ctx.set_result(ValueRef::Blob(b)),
            Value::Json(s) => ctx.set_result(s),
        }
    }

    fn rowid(&self) -> Result<i64> {
        Ok(self.id.unwrap_or_default())
    }
}
