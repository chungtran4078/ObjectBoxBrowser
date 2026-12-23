//! Damaged files must give errors: no panic, no endless loop.
use obx_reader::{Database, Result, decode};
use std::path::{Path, PathBuf};

/// Small deterministic generator, so a failure can be repeated from its seed.
struct Rng(u64);

impl Rng {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

/// Returns false if the walk did not end within a generous number of steps.
fn read_everything(path: &Path) -> Result<bool> {
    let db = Database::open(path)?;
    for entity in db.entities() {
        let mut records = db.records(entity);
        // One damaged entity must not stop the others from being read.
        if records.seek(0).is_err() {
            continue;
        }
        let mut steps = 0;
        while let Ok(Some(_)) = records.id() {
            if let Ok(data) = records.data() {
                for property in &entity.properties {
                    let _ = decode(property, data);
                }
            }
            steps += 1;
            if steps > 1_000_000 {
                return Ok(false);
            }
            if records.next().is_err() {
                break;
            }
        }
    }
    Ok(true)
}

#[test]
fn survives_damaged_files() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("damaged.mdb");
    let (mut opened, mut rejected) = (0, 0);
    for (name, rounds) in [("types.mdb", 400), ("shop.mdb", 100)] {
        let original = std::fs::read(fixtures.join(name)).unwrap();
        for seed in 1..=rounds {
            let mut rng = Rng(u64::wrapping_mul(seed, 0x9E37_79B9_7F4A_7C15));
            let mut data = original.clone();
            if seed % 5 == 0 {
                data.truncate(rng.below(original.len()));
            }
            for _ in 0..[1, 20, 500][seed as usize % 3] {
                if !data.is_empty() {
                    let at = rng.below(data.len());
                    data[at] = rng.below(256) as u8;
                }
            }
            std::fs::write(&path, &data).unwrap();
            match read_everything(&path) {
                Ok(finished) => {
                    assert!(finished, "endless walk in {name}, seed {seed}");
                    opened += 1;
                }
                Err(_) => rejected += 1,
            }
        }
    }
    assert!(opened > 50 && rejected > 50, "opened {opened}, rejected {rejected}");
}
