use obx_reader::{Database, PropertyType};
use std::path::PathBuf;

fn open(name: &str) -> Database {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    Database::open(dir.join(name)).unwrap()
}

#[test]
fn reads_entities_and_properties() {
    let db = open("types.mdb");
    let names: Vec<_> = db.entities().iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Target", "AllTypes", "Customer", "Invoice", "Empty"]);

    use PropertyType::*;
    let all = &db.entities()[1];
    let kinds: Vec<_> = all.properties.iter().map(|p| p.kind).collect();
    let expected = [
        Long,
        Bool,
        Byte,
        Short,
        Int,
        Long,
        Float,
        Double,
        Date,
        DateNano,
        ByteVector,
        Relation,
        String,
        BoolVector,
        ShortVector,
        IntVector,
        LongVector,
        FloatVector,
        DoubleVector,
    ];
    assert_eq!(kinds, expected);
    let ids: Vec<_> = all.properties.iter().filter(|p| p.is_id()).map(|p| &p.name[..]).collect();
    assert_eq!(ids, ["id"]);
}

#[test]
fn reads_what_limits_editing() {
    let db = open("edit.mdb");
    let find = |name: &str| db.entities().iter().find(|e| e.name == name).unwrap();
    let synced: Vec<_> = db.entities().iter().filter(|e| e.is_synced()).map(|e| &e.name).collect();
    assert_eq!(synced, ["Ticket"]);
    assert!(db.entities().iter().all(|e| !e.is_time_series()));
    let property = |entity: &str, name: &str| {
        find(entity).properties.iter().find(|p| p.name == name).unwrap().clone()
    };
    assert_eq!(property("Person", "team").target, Some(find("Team").id));
    assert_eq!(property("Person", "name").target, None);
    assert!(property("Device", "id").is_assignable() && !property("Person", "id").is_assignable());
    assert!(property("Device", "serial").replaces() && !property("Person", "email").replaces());
}
