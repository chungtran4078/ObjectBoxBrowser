use obx_reader::{Error, lmdb::Env};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(name)
}

fn keys(env: &Env) -> Vec<Vec<u8>> {
    let mut cursor = env.cursor();
    cursor.seek(&[]).unwrap();
    let mut keys = Vec::new();
    while let Some(key) = cursor.key().unwrap() {
        keys.push(key.to_vec());
        cursor.next().unwrap();
    }
    keys
}

#[test]
fn walks_all_keys_in_order_and_back() {
    let env = Env::open(&fixture("shop.mdb")).unwrap();
    let keys = keys(&env);
    assert!(keys.len() > 3200);
    assert!(keys.is_sorted());
    assert!(env.txn_id() > 0);

    let mut cursor = env.cursor();
    cursor.seek_before(&[0xFF; 16]).unwrap();
    for key in keys.iter().rev() {
        assert_eq!(cursor.key().unwrap(), Some(&key[..]));
        cursor.prev().unwrap();
    }
    assert_eq!(cursor.key().unwrap(), None);
}

#[test]
fn seeks_to_every_key_and_its_neighbors() {
    let env = Env::open(&fixture("shop.mdb")).unwrap();
    let keys = keys(&env);
    let mut cursor = env.cursor();
    for (i, key) in keys.iter().enumerate() {
        cursor.seek(key).unwrap();
        assert_eq!(cursor.key().unwrap(), Some(&key[..]));
        cursor.seek(&[&key[..], &[0]].concat()).unwrap();
        assert_eq!(cursor.key().unwrap(), keys.get(i + 1).map(|k| &k[..]));
        cursor.seek_before(key).unwrap();
        assert_eq!(cursor.key().unwrap(), i.checked_sub(1).map(|i| &keys[i][..]));
    }
}

#[test]
fn rejects_other_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.mdb");
    let open = |content: &[u8]| {
        std::fs::write(&path, content).unwrap();
        Env::open(&path).err().unwrap()
    };
    assert!(matches!(open(b""), Error::NotADatabase));
    assert!(matches!(open(&[7; 20_000]), Error::NotADatabase));

    let mut newer = std::fs::read(fixture("types.mdb")).unwrap();
    newer[20] = 2;
    assert!(matches!(open(&newer), Error::UnsupportedVersion(2)));
}
