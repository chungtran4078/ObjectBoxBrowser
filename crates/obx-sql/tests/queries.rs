mod common;

use common::{fixture, plain_copy, rows};
use obx_sql::rusqlite::types::Value;
use obx_sql::{Kind, SqlDatabase};

const QUERIES: &[&str] = &[
    // Scans, filters and sorting
    "SELECT * FROM Customer ORDER BY id",
    "SELECT * FROM Invoice ORDER BY id DESC",
    "SELECT count(*), sum(qty), sum(total) FROM Invoice",
    "SELECT count(*) FROM Empty",
    "SELECT id FROM Invoice WHERE payload LIKE '%\"no\": 1500,%'",
    "SELECT id, total FROM Invoice WHERE total > 200 ORDER BY total DESC, id LIMIT 20 OFFSET 5",
    "SELECT name, count(*) FROM Customer GROUP BY name ORDER BY name",
    "SELECT json_extract(payload, '$.no') FROM Invoice WHERE id = 501",
    // IDs
    "SELECT id FROM Invoice WHERE id = 7",
    "SELECT id FROM Invoice WHERE id = 7.0",
    "SELECT id FROM Invoice WHERE id = '7'",
    "SELECT id FROM Invoice WHERE id = 'x'",
    "SELECT id FROM Invoice WHERE id > 2990 ORDER BY id",
    "SELECT id FROM Invoice WHERE id >= 10 AND id < 15 ORDER BY id DESC",
    "SELECT id FROM Invoice WHERE id > 2.5 AND id < 5.5 ORDER BY id",
    "SELECT id FROM Invoice WHERE id < 0 OR id > 9999999999",
    "SELECT id FROM Invoice WHERE id BETWEEN 8 AND 3",
    "SELECT id FROM Invoice WHERE id = NULL",
    "SELECT id FROM Invoice WHERE id IN (5, 3, 99999) ORDER BY id",
    // Joins on every kind of column
    "SELECT c.name, count(*), sum(i.total) FROM Invoice i JOIN Customer c ON c.uuid = i.customerUuid \
     GROUP BY c.name ORDER BY 1",
    "SELECT count(*), count(i.id) FROM Customer c LEFT JOIN Invoice i ON i.customerUuid = c.uuid AND i.qty = 3",
    "SELECT count(*), sum(i.id) FROM Customer c JOIN Invoice i ON i.total = c.id",
    "SELECT count(*), sum(i.id) FROM Customer c JOIN Invoice i ON i.qty = c.score",
    "SELECT count(*), sum(i.id) FROM Customer c JOIN Invoice i ON i.paid = c.score",
    "SELECT count(*) FROM Customer a JOIN Customer b ON a.name = b.name",
    "SELECT count(*) FROM Customer a JOIN Customer b ON a.name = b.name COLLATE NOCASE",
    "SELECT count(*) FROM Customer c JOIN Invoice i ON i.customerUuid = c.id",
    "SELECT count(*) FROM Customer c JOIN Invoice i ON i.qty = c.name",
    "SELECT count(*) FROM Customer c JOIN Invoice i ON i.qty = CAST(c.score AS TEXT)",
    "SELECT sum((SELECT count(*) FROM Invoice i WHERE i.customerUuid = c.uuid)) FROM Customer c",
    "SELECT count(*) FROM Invoice WHERE customerUuid IN (SELECT uuid FROM Customer WHERE score > 10)",
    "SELECT count(*) FROM Invoice WHERE customerUuid NOT IN (SELECT uuid FROM Customer WHERE score > 10)",
    "SELECT count(*) FROM Invoice a JOIN Customer c ON c.uuid = a.customerUuid \
     JOIN Invoice b ON b.customerUuid = c.uuid WHERE a.id < 200",
];

#[test]
fn matches_ordinary_sqlite_tables() {
    let plain = plain_copy();
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let conn = db.connect().unwrap();
    for sql in QUERIES {
        let expected = rows(&mut plain.prepare(sql).unwrap()).unwrap();
        assert_eq!(rows(&mut conn.prepare(sql).unwrap()).unwrap(), expected, "{sql}");
        assert!(!conn.used_slow_lookup(), "{sql}");
    }
}

#[test]
fn bound_parameters_match_literals() {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let conn = db.connect().unwrap();
    let count = |sql: &str| conn.prepare(sql).unwrap().query_row(["An"], |r| r.get::<_, i64>(0));
    let expected: i64 = plain_copy()
        .query_row("SELECT count(*) FROM Customer WHERE name = 'An'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count("SELECT count(*) FROM Customer WHERE name = ?1").unwrap(), expected);
}

#[test]
fn joins_stay_correct_without_room_for_an_index() {
    let db = SqlDatabase::with_index_budget(fixture("shop.mdb"), 1024).unwrap();
    let conn = db.connect().unwrap();
    let sql = "SELECT count(*), sum(i.total) FROM Customer c JOIN Invoice i ON i.customerUuid = c.uuid \
               WHERE c.id < 20";
    let expected = rows(&mut plain_copy().prepare(sql).unwrap()).unwrap();
    assert_eq!(rows(&mut conn.prepare(sql).unwrap()).unwrap(), expected);
    assert!(conn.used_slow_lookup());
}

#[test]
fn maps_types_and_wide_ids() {
    let db = SqlDatabase::open(fixture("types.mdb")).unwrap();
    let conn = db.connect().unwrap();
    let query = |sql: &str| rows(&mut conn.prepare(sql).unwrap()).unwrap();
    assert_eq!(
        query("SELECT group_concat(id) FROM (SELECT id FROM AllTypes ORDER BY id DESC)")[0][0],
        Value::Text("1099511627777,4294967303,4294967296,4294967295,2147483653,3,2,1".into())
    );
    assert_eq!(query("SELECT text FROM AllTypes WHERE id = 1099511627777").len(), 1);

    let text = |s: &str| Value::Text(s.into());
    let expected = [
        Value::Integer(1),
        Value::Real(1.5),
        Value::Integer(1750000000123456789),
        Value::Blob(vec![0, 1, 255]),
        text("Tiếng Việt ✓"),
        text("[true,false]"),
        text("[-5,1099511627776]"),
        text("[0.5,1.5]"),
    ];
    assert_eq!(
        query("SELECT flag, f32, nano, raw, text, flags, v64, vf FROM AllTypes WHERE id = 1"),
        [expected]
    );
    assert_eq!(
        query("SELECT text IS NULL, f64 IS NULL, raw IS NULL FROM AllTypes WHERE id = 3"),
        [[Value::Integer(1), Value::Integer(1), Value::Integer(1)]]
    );
}

#[test]
fn column_kinds_survive_queries() {
    let db = SqlDatabase::open(fixture("types.mdb")).unwrap();
    let conn = db.connect().unwrap();
    let sql = "SELECT a.day AS d, flag, nano, v32, text, raw, f32, i32, day + 1, count(*) \
               FROM AllTypes a GROUP BY a.id ORDER BY a.id";
    let statement = conn.prepare(sql).unwrap();
    let kinds: Vec<_> =
        statement.columns().map(|c| c.decl_type().and_then(Kind::from_declaration)).collect();
    use Kind::*;
    let expected = [Date, Bool, DateNano, List, Text, Bytes, Real, Int].map(Some);
    assert_eq!(kinds[..8], expected);
    assert_eq!(kinds[8..], [None, None]);
}
