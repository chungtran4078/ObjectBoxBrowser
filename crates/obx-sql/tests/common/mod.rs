use obx_sql::rusqlite::{Connection, Statement, types::Value};
use std::path::PathBuf;

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(name)
}

#[allow(dead_code)]
pub fn rows(statement: &mut Statement) -> obx_sql::rusqlite::Result<Vec<Vec<Value>>> {
    let columns = statement.column_count();
    let rows = statement.query_map([], |row| (0..columns).map(|i| row.get(i)).collect())?;
    rows.collect()
}

/// Ordinary SQLite tables with the rows that the fixture generator recorded. They do not depend
/// on our reader, so they show what the virtual tables must return.
#[allow(dead_code)]
pub fn plain_copy() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE Customer(id INTEGER, uuid TEXT, name TEXT, score REAL);
         CREATE TABLE Invoice(id INTEGER, customerUuid TEXT, qty INTEGER, total REAL,
                              paid INTEGER, createdAt INTEGER, payload TEXT);
         CREATE TABLE Empty(id INTEGER, name TEXT);",
    )
    .unwrap();
    let text = std::fs::read_to_string(fixture("shop.json")).unwrap();
    for (table, columns) in [("Customer", 4), ("Invoice", 7)] {
        let fields: Vec<_> = (0..columns).map(|i| format!("value ->> {i}")).collect();
        let sql = format!(
            "INSERT INTO {table} SELECT {} FROM json_each(?1, '$.{table}')",
            fields.join(", ")
        );
        conn.execute(&sql, [&text]).unwrap();
    }
    conn
}
