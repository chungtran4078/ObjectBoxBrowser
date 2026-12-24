mod common;

use common::fixture;
use obx_sql::rusqlite::types::Value::{self, Integer, Real, Text};
use obx_sql::{Error, Result, SqlDatabase, Update};

fn run(sql: &str) -> Result<Update> {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    db.connect_for_update(1000)?.run(sql)
}

/// Column names and rows.
fn changes(sql: &str) -> (Vec<String>, Vec<(i64, Vec<Value>)>) {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let update = run(sql).unwrap();
    let names = &db.tables()[update.entity].columns;
    let columns = update.columns.iter().map(|c| c.map_or("rowid".into(), |c| names[c].clone()));
    (columns.collect(), update.rows)
}

fn text(text: &str) -> Value {
    Text(text.into())
}

#[test]
fn collects_what_an_update_changes() {
    let (columns, rows) = changes("UPDATE Customer SET name = 'x', score = score * 2 WHERE id = 3");
    assert_eq!(columns, ["name", "score"]);
    assert_eq!(rows, [(3, vec![text("x"), Real(2.0)])]);

    let (_, rows) = changes("update customer set NAME = null where id in (1, 2); -- done");
    assert_eq!(rows, [(1, vec![Value::Null]), (2, vec![Value::Null])]);

    let (_, rows) = changes("UPDATE Customer SET name = 'x' WHERE id = 999999");
    assert!(rows.is_empty());
}

#[test]
fn reads_other_tables_and_the_old_values() {
    // Every row sees the file as it is, not what the statement set before.
    let sql = "UPDATE Customer SET score = (SELECT max(score) FROM Customer) + 1 WHERE id < 3";
    let (_, rows) = changes(sql);
    assert_eq!(rows[0].1, rows[1].1);

    let sql = "WITH big AS (SELECT customerUuid AS u, count(*) AS n FROM Invoice GROUP BY 1)
        UPDATE Customer SET score = big.n FROM big WHERE big.u = uuid AND id = 5";
    let (columns, rows) = changes(sql);
    assert_eq!(columns, ["score"]);
    assert!(matches!(&rows[..], [(5, values)] if matches!(values[..], [Integer(1..)])), "{rows:?}");
}

#[test]
fn reports_changes_of_the_id() {
    assert_eq!(changes("UPDATE Customer SET id = 7 WHERE id = 3").0, ["id"]);
    assert_eq!(changes("UPDATE Customer SET rowid = 7 WHERE id = 3").0, ["rowid"]);
}

#[test]
fn limits_the_number_of_records() {
    let error = run("UPDATE Invoice SET qty = 1").unwrap_err();
    assert!(matches!(error, Error::TooManyRecords(1000)), "{error}");
}

#[test]
fn refuses_everything_else() {
    for sql in [
        "SELECT 1",
        "",
        "DELETE FROM Customer",
        "INSERT INTO Customer(uuid) VALUES ('x')",
        "REPLACE INTO Customer(uuid) VALUES ('x')",
        "EXPLAIN UPDATE Customer SET name = 'x'",
        "PRAGMA writable_schema = ON",
        "ATTACH 'other.db' AS other",
        "DROP TABLE Customer",
    ] {
        let error = run(sql).unwrap_err();
        assert!(matches!(error, Error::NotAQuery), "{sql}: {error}");
    }
    let two = run("UPDATE Customer SET name = 'x'; UPDATE Customer SET name = 'y'").unwrap_err();
    assert!(matches!(two, Error::SeveralStatements), "{two}");
    for sql in [
        "UPDATE sqlite_temp_schema SET sql = ''",
        "CREATE TEMP TRIGGER t AFTER UPDATE ON Customer BEGIN SELECT 1; END",
        "UPDATE Customer SET nope = 1",
        "UPDATE Customer SET name = 'x' RETURNING id",
    ] {
        assert!(run(sql).is_err(), "allowed: {sql}");
    }
}
