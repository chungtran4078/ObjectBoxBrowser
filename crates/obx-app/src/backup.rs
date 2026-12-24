//! Copies of databases from before the app changed them.
use crate::snapshot::{last_change, make_private};
use crate::{Error, Result, store};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Copies that are kept of each file.
const KEPT: usize = 5;
const INFO: &str = "info.json";

pub struct Backups {
    root: PathBuf,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    /// The database that was copied.
    source: String,
    made_at: i64,
    /// How many changes followed. None before a restore.
    changes: Option<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub id: String,
    /// The copy itself. It can be opened like any database.
    pub path: PathBuf,
    pub size: u64,
    #[serde(flatten)]
    info: Info,
}

impl Backups {
    pub fn new(root: PathBuf) -> Backups {
        Backups { root }
    }

    /// Whether a file is or would be in the folder of the copies.
    pub fn contain(&self, path: &Path) -> bool {
        let folder = path.parent().map(fs::canonicalize);
        match (fs::canonicalize(&self.root), folder) {
            (Ok(root), Some(Ok(folder))) => folder.starts_with(root),
            _ => false,
        }
    }

    /// Copies a database that nobody writes to at the moment.
    pub fn create(&self, source: &Path, changes: Option<usize>) -> Result<Backup> {
        let before = last_change(source)?;
        self.copy(source, changes, Some(before))
    }

    /// Copies a file that is about to be replaced, even if it is damaged or no database.
    pub fn create_of_any(&self, source: &Path, changes: Option<usize>) -> Result<Backup> {
        self.copy(source, changes, last_change(source).ok())
    }

    /// `version` is the expected transaction number, if the file has one.
    fn copy(&self, source: &Path, changes: Option<usize>, version: Option<u64>) -> Result<Backup> {
        fs::create_dir_all(&self.root)?;
        make_private(&self.root)?;
        let made_at = store::now();
        let dir = tempfile::Builder::new().prefix(&format!("{made_at}-")).tempdir_in(&self.root)?;
        let path = dir.path().join("data.mdb");
        copy(source, &path)?;
        if let Some(version) = version
            && (last_change(source)? != version || last_change(&path)? != version)
        {
            return Err(Error::new("The file changed while it was backed up. Try again."));
        }
        let info = Info { source: source.display().to_string(), made_at, changes };
        fs::write(dir.path().join(INFO), serde_json::to_vec(&info)?)?;
        read(&dir.keep()).ok_or_else(|| Error::new("The backup cannot be read."))
    }

    /// Newest first, of one file or of all.
    pub fn list(&self, source: Option<&str>) -> Vec<Backup> {
        let dirs = fs::read_dir(&self.root).into_iter().flatten().flatten();
        let mut all: Vec<_> = dirs
            .filter_map(|dir| read(&dir.path()))
            .filter(|backup| source.is_none_or(|source| backup.info.source == source))
            .collect();
        all.sort_by(|a, b| (b.info.made_at, &b.id).cmp(&(a.info.made_at, &a.id)));
        all
    }

    /// Deletes old copies of a file.
    pub fn prune(&self, source: &Path) {
        for old in self.list(Some(&source.display().to_string())).iter().skip(KEPT) {
            let _ = self.remove(&old.id);
        }
    }

    pub fn get(&self, id: &str) -> Result<Backup> {
        let found = self.list(None).into_iter().find(|backup| backup.id == id);
        found.ok_or_else(|| Error::new("This backup does not exist any more."))
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        Ok(fs::remove_dir_all(self.root.join(self.get(id)?.id))?)
    }

    pub fn remove_all(&self) -> Result<()> {
        self.list(None).iter().try_for_each(|backup| self.remove(&backup.id))
    }

    /// Puts a copy back in the place of the database, which is copied first.
    pub fn restore(&self, id: &str) -> Result<PathBuf> {
        let backup = self.get(id)?;
        let source = PathBuf::from(&backup.info.source);
        let folder = source.parent().filter(|folder| folder.is_dir());
        let folder = folder.ok_or_else(|| Error::new("The folder of this file is missing."))?;
        // Next to the file, so that it can take its place in one step.
        let temporary = tempfile::Builder::new().prefix(".obx-restore-").tempdir_in(folder)?;
        let copied = temporary.path().join("data.mdb");
        copy(&backup.path, &copied)?;
        if source.exists() {
            self.create_of_any(&source, None)?;
        }
        fs::rename(&copied, &source)?;
        self.prune(&source);
        Ok(source)
    }
}

impl Backup {
    pub fn source(&self) -> &Path {
        Path::new(&self.info.source)
    }
}

fn read(dir: &Path) -> Option<Backup> {
    let info = serde_json::from_slice(&fs::read(dir.join(INFO)).ok()?).ok()?;
    let path = dir.join("data.mdb");
    let size = fs::metadata(&path).ok()?.len();
    Some(Backup { id: dir.file_name()?.to_str()?.to_owned(), path, size, info })
}

/// Clones a file, or copies it where that is not possible.
pub fn copy(from: &Path, to: &Path) -> Result<()> {
    let copied = reflink_copy::reflink_or_copy(from, to);
    copied.map(|_| ()).map_err(|error| match error.kind() {
        std::io::ErrorKind::StorageFull => {
            let size = fs::metadata(from).map(|m| m.len()).unwrap_or_default();
            let size = size.div_ceil(1 << 20);
            Error::new(format!("Not enough disk space. The copy needs {size} MB."))
        }
        _ => error.into(),
    })
}
