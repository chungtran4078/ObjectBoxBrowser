mod common;

use common::{fixture, rows};
use obx_sql::rusqlite::{ErrorCode, types::Value};
use obx_sql::{Error, SqlDatabase};
use std::time::{Duration, Instant};

#[test]
fn rejects_everything_but_single_queries() {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let conn = db.connect().unwrap();
    for sql in [
        "",
        "-- only a comment",
        "DROP TABLE Customer",
        "CREATE TABLE t(a)",
        "CREATE TEMP TABLE t(a)",
        "ATTACH 'other.db' AS other",
        "PRAGMA temp_store = MEMORY",
        "BEGIN",
        "VACUUM INTO 'copy.db'",
    ] {
        let error = conn.prepare(sql).err().unwrap_or_else(|| panic!("allowed: {sql}"));
        assert!(matches!(error, Error::NotAQuery), "{sql}: {error}");
    }
    // Depending on the statement, SQLite itself or our check rejects it first.
    for sql in [
        "INSERT INTO Customer(uuid) VALUES ('x')",
        "UPDATE Customer SET name = 'x'",
        "DELETE FROM Customer",
    ] {
        assert!(conn.prepare(sql).is_err(), "allowed: {sql}");
    }
    // Reading connections stay read-only, although others can work out an UPDATE.
    let extension = conn.prepare("SELECT load_extension('x')").err().unwrap();
    assert!(extension.to_string().contains("not authorized"));
    let two = conn.prepare("SELECT 1; SELECT 2").err().unwrap();
    assert!(matches!(two, Error::SeveralStatements));
    let typo = conn.prepare("SELECT nope FROM Customer").err().unwrap();
    assert!(typo.to_string().contains("no such column: nope"));
}

#[test]
fn accepts_ordinary_queries() {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let conn = db.connect().unwrap();
    for sql in [
        "SELECT 1;",
        "SELECT 1; -- done",
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 9) SELECT * FROM n",
        "SELECT name, row_number() OVER (ORDER BY score) FROM Customer",
        "SELECT datetime(createdAt / 1000, 'unixepoch') FROM Invoice",
        "EXPLAIN QUERY PLAN SELECT * FROM Customer",
        "VALUES (1), (2)",
    ] {
        rows(&mut conn.prepare(sql).unwrap()).unwrap();
    }
}

#[test]
fn cancels_a_running_query_and_recovers() {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let conn = db.connect().unwrap();
    let canceller = conn.canceller();
    let started = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            canceller.cancel();
        });
        // Billions of combinations: this only ends if it is cancelled.
        let sql =
            "SELECT count(*) FROM Invoice a, Invoice b, Invoice c WHERE a.qty + b.qty + c.qty < 0";
        let error = rows(&mut conn.prepare(sql).unwrap()).unwrap_err();
        assert_eq!(error.sqlite_error_code(), Some(ErrorCode::OperationInterrupted));
    });
    assert!(started.elapsed() < Duration::from_secs(5));

    let count = rows(&mut conn.prepare("SELECT count(*) FROM Customer").unwrap()).unwrap();
    assert_eq!(count, [[Value::Integer(200)]]);
}

#[test]
fn connections_work_in_parallel() {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let sql = "SELECT count(*) FROM Customer c JOIN Invoice i ON i.customerUuid = c.uuid";
    let run = || rows(&mut db.connect().unwrap().prepare(sql).unwrap()).unwrap();
    let expected = run();
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8).map(|_| scope.spawn(run)).collect();
        for thread in threads {
            assert_eq!(thread.join().unwrap(), expected);
        }
    });
}

#[test]
fn names_the_damaged_entity_and_keeps_the_others() {
    let intact = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let entities = intact.database().entities();
    let customer = entities.iter().find(|e| e.name == "Customer").unwrap().id;

    // Small records follow their key directly. Point the first one outside the file.
    let mut data = std::fs::read(fixture("shop.mdb")).unwrap();
    let key = [(0x1800_0000 | customer << 2).to_be_bytes(), 1u32.to_be_bytes()].concat();
    let found: Vec<_> = (0..data.len() - 12).filter(|i| data[*i..].starts_with(&key)).collect();
    assert!(!found.is_empty());
    for at in found {
        data[at + 8..at + 12].fill(0xFF);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("damaged.mdb");
    std::fs::write(&path, data).unwrap();

    let conn = SqlDatabase::open(&path).unwrap().connect().unwrap();
    let error = rows(&mut conn.prepare("SELECT * FROM Customer").unwrap()).unwrap_err();
    assert!(error.to_string().contains("Customer: the database is damaged"), "{error}");
    let invoices = rows(&mut conn.prepare("SELECT count(total) FROM Invoice").unwrap()).unwrap();
    assert_eq!(invoices, [[Value::Integer(3000)]]);
}
