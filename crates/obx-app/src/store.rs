//! What the app remembers between runs, in `app.sqlite`.
use crate::Result;
use crate::snapshot::make_private;
use obx_sql::rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_FILES: usize = 100;
const MAX_QUERIES: usize = 2000;
const VERSION: i64 = 1;
const SCHEMA: &str = "
    CREATE TABLE files (
        path TEXT PRIMARY KEY, label TEXT NOT NULL DEFAULT '', pinned INTEGER NOT NULL DEFAULT 0,
        size INTEGER NOT NULL, opened_at INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'null'
    ) STRICT;
    CREATE TABLE queries (
        id INTEGER PRIMARY KEY, path TEXT NOT NULL, sql TEXT NOT NULL,
        name TEXT NOT NULL DEFAULT '', starred INTEGER NOT NULL DEFAULT 0,
        ran_at INTEGER NOT NULL, runs INTEGER NOT NULL DEFAULT 1,
        ms REAL, rows INTEGER, error TEXT, UNIQUE (path, sql)
    ) STRICT;
    CREATE TABLE folders (
        path TEXT PRIMARY KEY, scanned_at INTEGER NOT NULL, result TEXT NOT NULL
    ) STRICT;
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
    PRAGMA user_version = 1;";

pub struct Store {
    db: Connection,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub label: String,
    pub pinned: bool,
    pub size: u64,
    pub opened_at: i64,
    pub missing: bool,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub label: Option<String>,
    pub pinned: Option<bool>,
    /// What the interface restores on reopening.
    pub state: Option<Json>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryEntry {
    pub id: i64,
    pub path: String,
    pub sql: String,
    pub name: String,
    pub starred: bool,
    pub ran_at: i64,
    pub runs: i64,
    pub ms: Option<f64>,
    pub rows: Option<i64>,
    pub error: Option<String>,
}

#[derive(Default, Deserialize)]
pub struct QueryChange {
    pub name: Option<String>,
    pub starred: Option<bool>,
}

/// How a query ended.
pub struct Outcome {
    pub ms: f64,
    pub rows: Option<usize>,
    pub error: Option<String>,
}

impl Store {
    /// Opens or creates the database. The second value is a message for the user if a damaged one
    /// was put aside.
    pub fn open(dir: &Path) -> Result<(Store, Option<String>)> {
        fs::create_dir_all(dir)?;
        make_private(dir)?;
        let path = dir.join("app.sqlite");
        if let Ok(store) = Self::try_open(&path) {
            return Ok((store, None));
        }
        let aside = dir.join(format!("app-damaged-{}.sqlite", now()));
        fs::rename(&path, &aside)?;
        for suffix in ["-wal", "-shm"] {
            let _ = fs::remove_file(dir.join(format!("app.sqlite{suffix}")));
        }
        let message = format!(
            "The app's history was damaged and starts empty. The old file was kept as {}.",
            aside.display()
        );
        Ok((Self::try_open(&path)?, Some(message)))
    }

    fn try_open(path: &PathBuf) -> Result<Store> {
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(3))?;
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        let check: String = db.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
        if check != "ok" {
            return Err(crate::Error::new(check));
        }
        let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version == 0 {
            db.execute_batch(&format!("BEGIN; {SCHEMA} COMMIT;"))?;
        } else if version > VERSION {
            return Err(crate::Error::new("made by a newer version"));
        }
        db.prepare("SELECT state FROM files, queries, folders, settings")?;
        Ok(Store { db })
    }

    // Files

    /// Puts a file on top of the history and returns its label and saved state.
    pub fn file_opened(&self, path: &str, size: u64) -> Result<(String, Json)> {
        let pruned = "DELETE FROM files WHERE NOT pinned AND label = '' AND path NOT IN
             (SELECT path FROM files ORDER BY opened_at DESC, rowid DESC LIMIT ?)";
        if self.recording()? {
            let sql = "INSERT INTO files(path, size, opened_at) VALUES (?, ?, ?)
                 ON CONFLICT DO UPDATE SET size = excluded.size, opened_at = excluded.opened_at";
            self.db.execute(sql, params![path, size as i64, now()])?;
            self.db.execute(pruned, [MAX_FILES as i64])?;
        }
        let sql = "SELECT label, state FROM files WHERE path = ?";
        let found: Option<(String, String)> =
            self.db.query_row(sql, [path], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let (label, state) = found.unwrap_or_default();
        Ok((label, serde_json::from_str(&state).unwrap_or_default()))
    }

    pub fn files(&self) -> Result<Vec<FileEntry>> {
        let sql = "SELECT path, label, pinned, size, opened_at FROM files
             ORDER BY pinned DESC, opened_at DESC, rowid DESC";
        let mut statement = self.db.prepare(sql)?;
        let entries = statement.query_map([], |row| {
            let path: String = row.get(0)?;
            Ok(FileEntry {
                missing: !Path::new(&path).is_file(),
                path,
                label: row.get(1)?,
                pinned: row.get(2)?,
                size: row.get::<_, i64>(3)? as u64,
                opened_at: row.get(4)?,
            })
        })?;
        Ok(entries.collect::<Result<_, _>>()?)
    }

    pub fn update_file(&self, path: &str, change: &FileChange) -> Result<()> {
        let sql = "UPDATE files SET label = coalesce(?, label), pinned = coalesce(?, pinned),
             state = coalesce(?, state) WHERE path = ?";
        let state = change.state.as_ref().map(Json::to_string);
        self.db.execute(sql, params![change.label, change.pinned, state, path])?;
        Ok(())
    }

    pub fn forget_file(&self, path: &str) -> Result<()> {
        self.db.execute("DELETE FROM files WHERE path = ?", [path])?;
        Ok(())
    }

    /// Moves an entry with its label and queries to the new place of the file. If that file is
    /// already known, both entries are merged and what it has takes precedence.
    pub fn move_file(&self, old: &str, new: &str) -> Result<()> {
        if old == new {
            return Ok(());
        }
        let change = self.db.unchecked_transaction()?;
        for sql in [
            "INSERT INTO files(path, label, pinned, size, opened_at, state)
                 SELECT ?1, label, pinned, size, opened_at, state FROM files WHERE path = ?2
             ON CONFLICT DO UPDATE SET
                 label = iif(label = '', excluded.label, label),
                 pinned = max(pinned, excluded.pinned),
                 state = iif(state = 'null', excluded.state, state)",
            "INSERT INTO queries(path, sql, name, starred, ran_at, runs, ms, rows, error)
                 SELECT ?1, sql, name, starred, ran_at, runs, ms, rows, error
                 FROM queries WHERE path = ?2
             ON CONFLICT DO UPDATE SET
                 name = iif(name = '', excluded.name, name),
                 starred = max(starred, excluded.starred),
                 runs = runs + excluded.runs",
        ] {
            change.execute(sql, [new, old])?;
        }
        change.execute("DELETE FROM files WHERE path = ?", [old])?;
        change.execute("DELETE FROM queries WHERE path = ?", [old])?;
        Ok(change.commit()?)
    }

    // Queries

    /// Whether files and queries are remembered.
    pub fn recording(&self) -> Result<bool> {
        Ok(self.setting("recording")? != json!(false))
    }

    pub fn query_ran(&self, path: &str, sql: &str, outcome: &Outcome) -> Result<()> {
        if !self.recording()? {
            return Ok(());
        }
        let insert = "INSERT INTO queries(path, sql, ran_at, ms, rows, error)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT DO UPDATE SET ran_at = excluded.ran_at, runs = runs + 1,
                 ms = excluded.ms, rows = excluded.rows, error = excluded.error";
        let rows = outcome.rows.map(|rows| rows as i64);
        let values = params![path, sql.trim(), now(), outcome.ms, rows, outcome.error];
        self.db.execute(insert, values)?;
        let prune = "DELETE FROM queries WHERE NOT starred AND id NOT IN
             (SELECT id FROM queries ORDER BY ran_at DESC, id DESC LIMIT ?)";
        self.db.execute(prune, [MAX_QUERIES as i64])?;
        Ok(())
    }

    /// Stars a query, also if it never ran, and returns its ID.
    pub fn save_query(&self, path: &str, sql: &str) -> Result<i64> {
        let insert = "INSERT INTO queries(path, sql, ran_at, runs, starred) VALUES (?, ?, ?, 0, 1)
             ON CONFLICT DO UPDATE SET starred = 1 RETURNING id";
        let values = params![path, sql.trim(), now()];
        Ok(self.db.query_row(insert, values, |row| row.get(0))?)
    }

    /// Entries of one file or of all, newest first, whose SQL or name contains the text.
    pub fn queries(&self, path: Option<&str>, text: &str) -> Result<Vec<QueryEntry>> {
        let sql = "SELECT id, path, sql, name, starred, ran_at, runs, ms, rows, error FROM queries
             WHERE (?1 IS NULL OR path = ?1)
                 AND (instr(lower(sql), lower(?2)) OR instr(lower(name), lower(?2)))
             ORDER BY ran_at DESC, id DESC LIMIT 500";
        let mut statement = self.db.prepare(sql)?;
        let entry = |row: &Row| {
            Ok(QueryEntry {
                id: row.get(0)?,
                path: row.get(1)?,
                sql: row.get(2)?,
                name: row.get(3)?,
                starred: row.get(4)?,
                ran_at: row.get(5)?,
                runs: row.get(6)?,
                ms: row.get(7)?,
                rows: row.get(8)?,
                error: row.get(9)?,
            })
        };
        let entries = statement.query_map(params![path, text], entry)?;
        Ok(entries.collect::<Result<_, _>>()?)
    }

    pub fn update_query(&self, id: i64, change: &QueryChange) -> Result<()> {
        let sql = "UPDATE queries SET name = coalesce(?, name), starred = coalesce(?, starred)
             WHERE id = ?";
        self.db.execute(sql, params![change.name, change.starred, id])?;
        Ok(())
    }

    pub fn forget_query(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM queries WHERE id = ?", [id])?;
        Ok(())
    }

    /// Clears one of the histories: `files`, `queries` or `folders`.
    pub fn clear(&self, what: &str) -> Result<()> {
        let table = match what {
            "files" | "queries" | "folders" => what,
            _ => return Err(crate::Error::new("There is no such history.")),
        };
        // Overwrites the deleted text, which may contain customer data.
        self.db.execute_batch(&format!(
            "PRAGMA secure_delete = ON; DELETE FROM {table}; VACUUM;
             PRAGMA wal_checkpoint(TRUNCATE);"
        ))?;
        Ok(())
    }

    // Folders

    pub fn save_folder(&self, path: &str, result: &Json) -> Result<Json> {
        let sql = "INSERT OR REPLACE INTO folders(path, scanned_at, result) VALUES (?, ?, ?)";
        let time = now();
        self.db.execute(sql, params![path, time, result.to_string()])?;
        Ok(folder(path, time, result.clone()))
    }

    pub fn folders(&self) -> Result<Vec<Json>> {
        let sql = "SELECT path, scanned_at, result FROM folders ORDER BY scanned_at DESC";
        let mut statement = self.db.prepare(sql)?;
        let entries = statement.query_map([], |row| {
            let result = serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default();
            Ok(folder(&row.get::<_, String>(0)?, row.get(1)?, result))
        })?;
        Ok(entries.collect::<Result<_, _>>()?)
    }

    pub fn forget_folder(&self, path: &str) -> Result<()> {
        self.db.execute("DELETE FROM folders WHERE path = ?", [path])?;
        Ok(())
    }

    // Settings

    /// Null if it was never set.
    pub fn setting(&self, key: &str) -> Result<Json> {
        let sql = "SELECT value FROM settings WHERE key = ?";
        let found: Option<String> = self.db.query_row(sql, [key], |row| row.get(0)).optional()?;
        Ok(found.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }

    pub fn set(&self, key: &str, value: &Json) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO settings(key, value) VALUES (?, ?)";
        self.db.execute(sql, params![key, value.to_string()])?;
        Ok(())
    }
}

fn folder(path: &str, scanned_at: i64, result: Json) -> Json {
    json!({ "path": path, "scannedAt": scanned_at, "result": result })
}

/// Milliseconds since 1970.
pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap().0;
        (dir, store)
    }

    const OK: Outcome = Outcome { ms: 1.0, rows: Some(3), error: None };

    #[test]
    fn keeps_recent_pinned_and_labeled_files() {
        let (_dir, store) = store();
        let label = |s: &str| FileChange { label: Some(s.into()), ..Default::default() };
        for i in 0..MAX_FILES + 10 {
            store.file_opened(&format!("/{i}"), 5).unwrap();
            if i == 0 {
                let pin = FileChange { pinned: Some(true), ..Default::default() };
                store.update_file("/0", &pin).unwrap();
            } else if i == 1 {
                store.update_file("/1", &label("Store 12")).unwrap();
            }
        }
        let files = store.files().unwrap();
        assert_eq!(files.len(), MAX_FILES + 2);
        assert_eq!(files[0].path, "/0");
        assert!(files.iter().any(|f| f.label == "Store 12"));
        assert!(files.iter().all(|f| f.path != "/2" && f.missing));
    }

    #[test]
    fn restores_the_state_of_a_file() {
        let (_dir, store) = store();
        assert_eq!(store.file_opened("/a", 5).unwrap(), (String::new(), Json::Null));
        let state = json!({"entity": "Customer"});
        let change = FileChange { state: Some(state.clone()), ..Default::default() };
        store.update_file("/a", &change).unwrap();
        store.query_ran("/a", "SELECT 1", &OK).unwrap();
        store.move_file("/a", "/b").unwrap();
        assert_eq!(store.file_opened("/b", 6).unwrap().1, state);
        assert_eq!(store.queries(Some("/b"), "").unwrap().len(), 1);
        assert_eq!(store.files().unwrap().len(), 1);
    }

    #[test]
    fn moving_onto_a_known_file_keeps_both_histories() {
        let (_dir, store) = store();
        for path in ["/a", "/b"] {
            store.file_opened(path, 5).unwrap();
            store.query_ran(path, "SELECT 1", &OK).unwrap();
        }
        store.query_ran("/a", "SELECT 2", &OK).unwrap();
        let known = FileChange {
            label: Some("B".into()),
            pinned: Some(true),
            state: Some(json!({"b": 1})),
        };
        store.update_file("/b", &known).unwrap();
        let id = store.save_query("/b", "SELECT 1").unwrap();
        let name = QueryChange { name: Some("Mine".into()), starred: None };
        store.update_query(id, &name).unwrap();

        store.move_file("/a", "/b").unwrap();
        let files = store.files().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].label.as_str(), files[0].pinned), ("B", true));
        assert_eq!(store.file_opened("/b", 5).unwrap().1, json!({"b": 1}));
        let queries = store.queries(None, "").unwrap();
        assert_eq!(queries.len(), 2);
        let kept = queries.iter().find(|q| q.sql == "SELECT 1").unwrap();
        assert_eq!((kept.name.as_str(), kept.starred, kept.runs), ("Mine", true, 2));
    }

    #[test]
    fn counts_repeated_queries_and_keeps_starred_ones() {
        let (_dir, store) = store();
        store.query_ran("/a", "SELECT 'first'", &OK).unwrap();
        let id = store.queries(None, "FIRST").unwrap()[0].id;
        let star = QueryChange { name: Some("Mine".into()), starred: Some(true) };
        store.update_query(id, &star).unwrap();
        store.query_ran("/a", " SELECT 'first' ", &OK).unwrap();
        for i in 0..MAX_QUERIES + 5 {
            store.query_ran("/a", &format!("SELECT {i}"), &OK).unwrap();
        }
        let count = "SELECT count(*) FROM queries";
        let count: i64 = store.db.query_row(count, [], |r| r.get(0)).unwrap();
        assert_eq!(count, MAX_QUERIES as i64 + 1);
        let kept = &store.queries(Some("/a"), "mine").unwrap()[0];
        assert_eq!((kept.runs, kept.starred, kept.rows), (2, true, Some(3)));
        assert!(store.queries(Some("/other"), "").unwrap().is_empty());

        assert_eq!(store.save_query("/a", "SELECT 'first'").unwrap(), id);
        store.save_query("/a", "SELECT 'new'").unwrap();
        let saved = &store.queries(Some("/a"), "'new'").unwrap()[0];
        assert_eq!((saved.runs, saved.starred), (0, true));
    }

    #[test]
    fn records_nothing_when_switched_off() {
        let (_dir, store) = store();
        store.set("recording", &json!(false)).unwrap();
        store.file_opened("/a", 5).unwrap();
        store.query_ran("/a", "SELECT 1", &OK).unwrap();
        assert!(store.files().unwrap().is_empty());
        assert!(store.queries(None, "").unwrap().is_empty());
    }

    #[test]
    fn clearing_leaves_no_text_behind() {
        let (dir, store) = store();
        store.query_ran("/a", "SELECT 'secret-text'", &OK).unwrap();
        store.clear("queries").unwrap();
        for entry in fs::read_dir(dir.path()).unwrap() {
            let bytes = fs::read(entry.unwrap().path()).unwrap();
            assert!(!bytes.windows(11).any(|w| w == b"secret-text"));
        }
    }

    #[test]
    fn puts_a_damaged_file_aside() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("app.sqlite"), "not a database ".repeat(100)).unwrap();
        let (store, message) = Store::open(dir.path()).unwrap();
        assert!(message.unwrap().contains("app-damaged-"));
        store.file_opened("/a", 1).unwrap();
        let (store, message) = Store::open(dir.path()).unwrap();
        assert!(message.is_none());
        assert_eq!(store.files().unwrap().len(), 1);
    }
}
