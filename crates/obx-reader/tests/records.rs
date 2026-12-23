use obx_reader::{Database, Entity, Value, decode};
use serde_json::{Value as Json, json};
use std::path::PathBuf;

const WIDE_IDS: [i64; 8] = [1, 2, 3, 2147483653, 4294967295, 4294967296, 4294967303, 1099511627777];

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(name)
}

fn entity<'a>(db: &'a Database, name: &str) -> &'a Entity {
    db.entities().iter().find(|e| e.name == name).unwrap()
}

/// Decoded values in the shape the fixture generator writes.
fn to_json(value: Value, expected: &Json) -> Json {
    match value {
        Value::Null => Json::Null,
        Value::Int(i) if expected.is_boolean() => json!(i == 1),
        Value::Int(i) => json!(i),
        Value::Real(f) => json!(f),
        Value::Text(b) => json!(std::str::from_utf8(b).unwrap()),
        Value::Blob(b) => json!(b),
        Value::Json(s) => serde_json::from_str(&s).unwrap(),
    }
}

#[test]
fn decodes_every_value_written_by_objectbox() {
    for name in ["types", "shop", "edit"] {
        let db = Database::open(fixture(&format!("{name}.mdb"))).unwrap();
        let text = std::fs::read_to_string(fixture(&format!("{name}.json"))).unwrap();
        let expected: serde_json::Map<String, Json> = serde_json::from_str(&text).unwrap();
        for (entity_name, rows) in &expected {
            let entity = entity(&db, entity_name);
            let mut records = db.records(entity);
            records.seek(0).unwrap();
            for row in rows.as_array().unwrap() {
                assert_eq!(records.id().unwrap(), row[0].as_i64());
                for (i, property) in entity.properties.iter().enumerate() {
                    let value = decode(property, records.data().unwrap()).unwrap();
                    assert_eq!(to_json(value, &row[i]), row[i], "{entity_name}.{}", property.name);
                }
                records.next().unwrap();
            }
            assert_eq!(records.id().unwrap(), None);
        }
    }
}

#[test]
fn unsigned_flag_changes_the_sign() {
    let db = Database::open(fixture("types.mdb")).unwrap();
    let all = entity(&db, "AllTypes");
    let mut records = db.records(all);
    records.seek(1).unwrap();
    let mut property = all.properties.iter().find(|p| p.name == "i32").unwrap().clone();
    assert_eq!(decode(&property, records.data().unwrap()).unwrap(), Value::Int(-70000));
    property.flags |= 8192;
    let unsigned = decode(&property, records.data().unwrap()).unwrap();
    assert_eq!(unsigned, Value::Int(4294897296));
}

#[test]
fn seeks_across_narrow_and_wide_ids() {
    let db = Database::open(fixture("types.mdb")).unwrap();
    let mut records = db.records(entity(&db, "AllTypes"));
    for probe in WIDE_IDS.iter().flat_map(|id| [id - 1, *id, id + 1]).chain([0, i64::MAX]) {
        records.seek(probe).unwrap();
        let after = WIDE_IDS.iter().copied().find(|id| *id >= probe);
        assert_eq!(records.id().unwrap(), after, "seek({probe})");
        records.seek_back(probe).unwrap();
        let before = WIDE_IDS.iter().rev().copied().find(|id| *id <= probe);
        assert_eq!(records.id().unwrap(), before, "seek_back({probe})");
    }
}

#[test]
fn counts_records() {
    let db = Database::open(fixture("shop.mdb")).unwrap();
    let counts: Vec<_> = db.entities().iter().map(|e| db.count(e).unwrap()).collect();
    assert_eq!(counts, [0, 0, 200, 3000, 0]);
}
