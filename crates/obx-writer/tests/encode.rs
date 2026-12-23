//! Rebuilds the records of all fixtures. Needs no library.
use obx_reader::{Database, decode};
use obx_writer::{Field, encode, fields};
use std::path::PathBuf;

fn each_record(mut check: impl FnMut(&obx_reader::Entity, &[u8])) {
    for name in ["types", "shop", "edit"] {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let db = Database::open(dir.join(format!("{name}.mdb"))).unwrap();
        for entity in db.entities() {
            let mut records = db.records(entity);
            records.seek(0).unwrap();
            while records.id().unwrap().is_some() {
                check(entity, records.data().unwrap());
                records.next().unwrap();
            }
        }
    }
}

#[test]
fn copies_records_without_a_difference() {
    let mut count = 0;
    each_record(|entity, record| {
        let before = fields(entity, record).unwrap().unwrap();
        let copy = encode(entity, &before);
        assert_eq!(fields(entity, &copy).unwrap().unwrap(), before);
        for property in &entity.properties {
            assert_eq!(decode(property, &copy).unwrap(), decode(property, record).unwrap());
        }
        count += 1;
    });
    assert!(count > 3000);
}

#[test]
fn changes_one_field_and_keeps_the_others() {
    each_record(|entity, record| {
        // The large records of this entity would take long and show nothing new.
        if entity.name == "Invoice" {
            return;
        }
        let before = fields(entity, record).unwrap().unwrap();
        for i in 0..before.len() {
            let other = match &before[i] {
                Field::Scalar(bytes) => Field::Scalar(vec![7; bytes.len()].into()),
                Field::Vector(_, width) => Field::Vector(vec![9; width * 5].into(), *width),
                Field::Texts(_) => Field::Texts(vec![b"a"[..].into(), b""[..].into()]),
                Field::Text(_) | Field::Absent => Field::Absent,
            };
            for changed in [other, Field::Absent] {
                let mut after = before.clone();
                after[i] = changed;
                let copy = encode(entity, &after);
                assert_eq!(fields(entity, &copy).unwrap().unwrap(), after);
            }
        }
    });
}

#[test]
fn encodes_lists_of_texts() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let db = Database::open(dir.join("edit.mdb")).unwrap();
    let mut entity = db.entities().iter().find(|e| e.name == "Team").unwrap().clone();
    entity.properties[1].kind = obx_reader::PropertyType::StringVector;
    let texts = Field::Texts(vec!["Tiếng Việt".as_bytes().into(), b""[..].into()]);
    let all = vec![Field::Scalar(5u64.to_le_bytes().to_vec().into()), texts];
    let record = encode(&entity, &all);
    assert_eq!(fields(&entity, &record).unwrap().unwrap(), all);
}
