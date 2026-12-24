//! Private copies of the opened files, so that the app never works on a file in use.
use crate::{Error, Result};
use obx_sql::obx_reader::lmdb::Env;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const LOCK: &str = "in-use.lock";

pub struct Snapshots {
    root: PathBuf,
}

pub struct Snapshot {
    path: PathBuf,
    dir: PathBuf,
    lock: Option<File>,
}

impl Snapshots {
    /// Uses `root` for the copies and removes those that a crashed instance left behind.
    pub fn new(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root)?;
        make_private(&root)?;
        let snapshots = Snapshots { root };
        snapshots.sweep();
        Ok(snapshots)
    }

    fn sweep(&self) {
        for entry in fs::read_dir(&self.root).into_iter().flatten().flatten() {
            let dir = entry.path();
            let lock = File::open(dir.join(LOCK));
            // A running instance holds the lock of each of its copies.
            if lock.is_ok_and(|lock| lock.try_lock().is_ok()) {
                let _ = fs::remove_dir_all(dir);
            }
        }
    }

    pub fn create(&self, source: &Path) -> Result<Snapshot> {
        let dir = tempfile::Builder::new().prefix("copy-").tempdir_in(&self.root)?.keep();
        let lock = File::create(dir.join(LOCK))?;
        lock.lock()?;
        let snapshot = Snapshot { path: dir.join("data.mdb"), dir, lock: Some(lock) };
        for _ in 0..3 {
            let _ = fs::remove_file(&snapshot.path);
            let before = last_change(source)?;
            // Cloning is atomic. A plain copy may mix two states if another app writes meanwhile.
            let copied = reflink_copy::reflink_or_copy(source, &snapshot.path)
                .map_err(|e| copy_error(e, source))?;
            if copied.is_none() || last_change(source)? == before {
                return Ok(snapshot);
            }
        }
        Err(Error::new("The file keeps changing. Stop the app that writes to it and try again."))
    }
}

/// The number of the last transaction in a file.
pub(crate) fn last_change(source: &Path) -> Result<u64> {
    Ok(Env::open(source)?.txn_id())
}

/// Whether two files hold the same state of the same database. The number of the transaction alone
/// would not tell two databases apart. The first pages also name the roots of all data.
pub(crate) fn same_state(a: &Path, b: &Path) -> Result<bool> {
    let start = |path: &Path| -> Result<(u64, Vec<u8>)> {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        let mut start = Vec::new();
        // LMDB has two of these pages, of at most 64 KB.
        file.take(128 << 10).read_to_end(&mut start)?;
        Ok((size, start))
    };
    Ok(start(a)? == start(b)?)
}

fn copy_error(error: std::io::Error, source: &Path) -> Error {
    if error.kind() == std::io::ErrorKind::StorageFull {
        let size = fs::metadata(source).map(|m| m.len()).unwrap_or_default();
        return Error::new(format!(
            "Not enough disk space. Opening this file needs {} MB for a temporary copy.",
            size.div_ceil(1 << 20)
        ));
    }
    error.into()
}

impl Snapshot {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        // Windows cannot delete a file that is still open.
        self.lock = None;
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[cfg(unix)]
pub(crate) fn make_private(dir: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?)
}

/// The per-user folders of Windows are private already.
#[cfg(not(unix))]
pub(crate) fn make_private(_: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/types.mdb")
    }

    #[test]
    fn copies_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let snapshots = Snapshots::new(dir.path().join("copies")).unwrap();
        let snapshot = snapshots.create(&fixture()).unwrap();
        assert_eq!(fs::read(snapshot.path()).unwrap(), fs::read(fixture()).unwrap());
        let path = snapshot.path().to_owned();
        drop(snapshot);
        assert!(!path.parent().unwrap().exists());
    }

    #[test]
    fn sweeps_only_abandoned_copies() {
        let dir = tempfile::tempdir().unwrap();
        let snapshots = Snapshots::new(dir.path().into()).unwrap();
        let used = snapshots.create(&fixture()).unwrap();
        let abandoned = dir.path().join("copy-old");
        fs::create_dir(&abandoned).unwrap();
        fs::write(abandoned.join(LOCK), "").unwrap();
        Snapshots::new(dir.path().into()).unwrap();
        assert!(used.path().exists());
        assert!(!abandoned.exists());
    }

    #[test]
    fn rejects_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("other.mdb");
        fs::write(&other, [1; 20_000]).unwrap();
        let snapshots = Snapshots::new(dir.path().join("copies")).unwrap();
        assert!(snapshots.create(&other).is_err());
        assert!(snapshots.create(&dir.path().join("missing.mdb")).is_err());
    }
}
