//! Everything the app does, without a window. The interface sends requests as JSON.
mod backup;
mod cell;
mod dates;
mod edit;
mod error;
mod export;
mod filter;
mod input;
mod jobs;
mod scan;
mod session;
mod snapshot;
mod store;
mod update;

pub use error::{Error, Result};

use backup::Backups;
use edit::Change;
use export::Options;
use filter::{Filter, Sort};
use jobs::Jobs;
use obx_writer::Library;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use session::{Session, Source};
use snapshot::Snapshots;
use std::collections::HashMap;
use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use store::{FileChange, Outcome, QueryChange, Store};

/// Receives progress while a request runs.
pub type Emit<'a> = &'a (dyn Fn(Json) + Sync);

/// The setting with the path of an ObjectBox library that replaces the included one.
const LIBRARY: &str = "library";

/// A panic in one request must not block the others.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct App {
    snapshots: Snapshots,
    store: Mutex<Store>,
    /// Shown once by the interface.
    notice: Mutex<Option<String>>,
    sessions: Mutex<(u32, HashMap<u32, Arc<Session>>)>,
    jobs: Jobs,
    backups: Backups,
    library: Mutex<Option<(PathBuf, Arc<Library>)>>,
    /// The library that comes with the app. Missing if the app was built without it.
    included: Option<PathBuf>,
    /// Held while a user's file is changed.
    writing: Mutex<()>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ExportFrom {
    /// The grid with this job.
    Grid(String),
    /// The SQL tab with this name.
    Tab(String),
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", rename_all_fields = "camelCase")]
enum Request {
    Start,
    Resolve {
        path: PathBuf,
    },
    Open {
        path: PathBuf,
    },
    /// Answers which of the pending changes were made to records that are different now.
    Refresh {
        session: u32,
        #[serde(default)]
        changes: Vec<Change>,
    },
    Close {
        session: u32,
    },
    Count {
        session: u32,
        job: String,
    },
    OpenGrid {
        session: u32,
        job: String,
        entity: usize,
        #[serde(default)]
        filters: Vec<Filter>,
        sort: Option<Sort>,
    },
    GridRows {
        session: u32,
        job: String,
        start: usize,
        end: usize,
    },
    GridIds {
        session: u32,
        job: String,
        start: usize,
        end: usize,
    },
    Record {
        session: u32,
        entity: usize,
        id: String,
    },
    RunSql {
        session: u32,
        tab: String,
        job: String,
        sql: String,
    },
    SqlRows {
        session: u32,
        tab: String,
        start: usize,
        end: usize,
    },
    SqlRecord {
        session: u32,
        tab: String,
        job: String,
        row: usize,
    },
    CloseTab {
        session: u32,
        tab: String,
    },
    Cancel {
        job: String,
    },
    Export {
        session: u32,
        job: String,
        from: ExportFrom,
        /// IDs of the selected rows.
        only: Option<Vec<String>>,
        options: Options,
        target: Target,
    },
    Scan {
        path: PathBuf,
        job: String,
    },
    Folders,
    ForgetFolder {
        path: String,
    },
    Files,
    UpdateFile {
        path: String,
        change: FileChange,
    },
    ForgetFile {
        path: String,
    },
    MoveFile {
        path: String,
        to: PathBuf,
    },
    Queries {
        path: Option<String>,
        text: String,
    },
    UpdateQuery {
        id: i64,
        change: QueryChange,
    },
    SaveQuery {
        path: String,
        sql: String,
    },
    ForgetQuery {
        id: i64,
    },
    Clear {
        what: String,
    },
    Setting {
        key: String,
    },
    Set {
        key: String,
        value: Json,
    },
    /// The ObjectBox library for changing files.
    Library,
    /// Without a path, the included library is used again.
    SetLibrary {
        path: Option<PathBuf>,
    },
    /// One value for many records. Answers with changes, like an UPDATE in SQL.
    SetValue {
        session: u32,
        job: String,
        entity: usize,
        column: usize,
        ids: Vec<String>,
        value: Option<String>,
    },
    CheckChanges {
        session: u32,
        job: String,
        changes: Vec<Change>,
    },
    ApplyChanges {
        session: u32,
        job: String,
        changes: Vec<Change>,
        target: edit::Target,
        /// Also while another program has the file open.
        #[serde(default)]
        force: bool,
    },
    Backups {
        path: Option<String>,
    },
    RestoreBackup {
        id: String,
    },
    DeleteBackup {
        id: String,
    },
    DeleteBackups,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Target {
    Preview,
    Text,
    File(PathBuf),
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

/// One spelling per file, so that it appears only once in the history.
fn real_path(path: &Path) -> Result<PathBuf> {
    let found = fs::canonicalize(path);
    let found = found.map_err(|_| Error::new(format!("{} was not found.", path.display())))?;
    // Windows marks such paths with a prefix that people do not expect.
    let shown = text(&found);
    Ok(match (shown.strip_prefix(r"\\?\UNC\"), shown.strip_prefix(r"\\?\")) {
        (Some(share), _) => PathBuf::from(format!(r"\\{share}")),
        (_, Some(plain)) => PathBuf::from(plain),
        _ => found,
    })
}

fn id(text: &str) -> Result<i64> {
    text.parse().map_err(|_| Error::new("This is not an ID."))
}

/// The answer if another program has the file open.
fn in_use(user: &obx_writer::User) -> Json {
    json!({ "inUse": { "pid": user.pid, "name": user.name } })
}

fn answer(value: impl Serialize) -> Result<String> {
    Ok(serde_json::to_string(&value)?)
}

impl App {
    /// `data` keeps the history, `cache` the private copies of open files. `library` is the folder
    /// with the ObjectBox library that comes with the app.
    pub fn new(data: &Path, cache: &Path, library: &Path) -> Result<App> {
        let included = library.join(format!("{DLL_PREFIX}objectbox{DLL_SUFFIX}"));
        let (store, notice) = Store::open(data)?;
        Ok(App {
            snapshots: Snapshots::new(cache.join("copies"))?,
            store: Mutex::new(store),
            notice: Mutex::new(notice),
            sessions: Mutex::default(),
            jobs: Jobs::default(),
            backups: Backups::new(data.join("backups")),
            library: Mutex::default(),
            included: included.is_file().then_some(included),
            writing: Mutex::default(),
        })
    }

    /// Runs a request and returns the answer as JSON. Blocks until it is done.
    pub fn call(&self, request: &str, emit: Emit) -> Result<String> {
        let request: Request = serde_json::from_str(request)?;
        catch_unwind(AssertUnwindSafe(|| self.run(request, emit)))
            .unwrap_or_else(|_| Err(Error::new("Something went wrong inside the app. Try again.")))
    }

    /// Releases all files and deletes their copies.
    pub fn close_all(&self) {
        lock(&self.sessions).1.clear();
    }

    fn session(&self, id: u32) -> Result<Arc<Session>> {
        let session = lock(&self.sessions).1.get(&id).cloned();
        session.ok_or_else(|| Error::new("This file is closed."))
    }

    fn open(&self, path: &Path) -> Result<Json> {
        let path = real_path(path)?;
        let size = fs::metadata(&path)?.len();
        let session = Session::open(&self.snapshots, &path)?;
        let source = text(&path);
        // Viewing data must work even if the history does not.
        let (label, state) = lock(&self.store).file_opened(&source, size).unwrap_or_default();
        let info = json!({
            "path": source,
            "size": size,
            "version": session.version,
            "label": label,
            "state": state,
            "entities": session.entities(),
        });
        let mut sessions = lock(&self.sessions);
        sessions.0 += 1;
        let id = sessions.0;
        sessions.1.insert(id, Arc::new(session));
        let mut info = info;
        info["session"] = json!(id);
        Ok(info)
    }

    /// Loads the library that the user chose, or else the included one.
    fn library(&self) -> Result<Arc<Library>> {
        let path = lock(&self.store).setting(LIBRARY)?;
        let path = path.as_str().map(PathBuf::from).or_else(|| self.included.clone());
        let path = path.ok_or_else(|| Error::new("Choose an ObjectBox library first."))?;
        self.load_library(path)
    }

    fn load_library(&self, path: PathBuf) -> Result<Arc<Library>> {
        let mut loaded = lock(&self.library);
        if let Some((from, library)) = &*loaded
            && *from == path
        {
            return Ok(library.clone());
        }
        let library = Library::load(&path).map(Arc::new);
        let library = library.map_err(|error| Error::new(error.message))?;
        *loaded = Some((path, library.clone()));
        Ok(library)
    }

    fn apply(
        &self,
        id: u32,
        job: &str,
        changes: &[Change],
        target: &edit::Target,
        force: bool,
        emit: Emit,
    ) -> Result<Json> {
        let session = self.session(id)?;
        let library = self.library()?;
        let _writing = lock(&self.writing);
        let job = self.jobs.start(job);
        let context = edit::Context {
            session: &session,
            library: &library,
            backups: &self.backups,
            job: &job,
            emit,
        };
        let done = match context.apply(changes, target, force)? {
            edit::Outcome::InUse(user) => return Ok(in_use(&user)),
            edit::Outcome::Conflicts(keys) => return Ok(json!({ "conflicts": keys })),
            edit::Outcome::Done(done) => done,
        };
        let mut answer =
            json!({ "path": text(&done.path), "ids": done.ids, "backup": done.backup });
        if let edit::Target::This = target {
            // From here on the file is changed, so a problem must not look like a failure to apply.
            match self.open(&done.path) {
                Ok(opened) => {
                    let new =
                        opened["session"].as_u64().and_then(|id| self.session(id as u32).ok());
                    answer["verified"] = json!(
                        new.is_some_and(|new| done.expected.is_met(new.database(), new.version))
                    );
                    answer["opened"] = opened;
                    lock(&self.sessions).1.remove(&id);
                }
                Err(_) => answer["verified"] = json!(false),
            }
        }
        Ok(answer)
    }

    fn run_sql(&self, session: u32, tab: &str, job: &str, sql: &str, emit: Emit) -> Result<String> {
        let session = self.session(session)?;
        let start = Instant::now();
        let result = session.run_sql(tab, sql, &self.jobs.start(job), emit);
        let outcome = match &result {
            Ok(done) => Outcome { ms: done.ms, rows: Some(done.rows), error: None },
            Err(error) => Outcome {
                ms: start.elapsed().as_secs_f64() * 1000.0,
                rows: None,
                error: Some(error.message.clone()),
            },
        };
        if !sql.trim().is_empty() {
            let _ = lock(&self.store).query_ran(&text(&session.source), sql, &outcome);
        }
        answer(result?)
    }

    fn export_source(
        &self,
        session: &Session,
        from: &ExportFrom,
        only: Option<Vec<String>>,
    ) -> Result<Source> {
        match from {
            ExportFrom::Tab(tab) => session.sql_source(tab),
            ExportFrom::Grid(job) => {
                let only = only.map(|ids| ids.iter().map(|text| id(text)).collect());
                session.grid_source(job, only.transpose()?)
            }
        }
    }

    fn run(&self, request: Request, emit: Emit) -> Result<String> {
        let store = || lock(&self.store);
        match request {
            Request::Start => answer(json!({
                "notice": lock(&self.notice).take(),
                "version": env!("CARGO_PKG_VERSION"),
            })),
            Request::Resolve { path } => {
                let inside = path.join("data.mdb");
                answer(if path.is_file() {
                    json!({ "file": text(&path) })
                } else if inside.is_file() {
                    json!({ "file": text(&inside) })
                } else {
                    json!({ "folder": text(&path) })
                })
            }
            Request::Open { path } => answer(self.open(&path)?),
            Request::Refresh { session, changes } => {
                let old = self.session(session)?;
                let mut opened = self.open(&old.source)?;
                let new = opened["session"].as_u64().and_then(|id| self.session(id as u32).ok());
                let new = new.ok_or_else(|| Error::new("This file is closed."))?;
                opened["outdated"] = json!(edit::outdated(&old, &new, &changes));
                lock(&self.sessions).1.remove(&session);
                answer(opened)
            }
            Request::Close { session } => {
                let closed = lock(&self.sessions).1.remove(&session);
                drop(closed);
                answer(())
            }
            Request::Count { session, job } => {
                answer(self.session(session)?.count(emit, &self.jobs.start(&job))?)
            }
            Request::OpenGrid { session, job, entity, filters, sort } => {
                let running = self.jobs.start(&job);
                let session = self.session(session)?;
                answer(session.open_grid(&job, entity, &filters, sort.as_ref(), &running, emit)?)
            }
            Request::GridRows { session, job, start, end } => {
                answer(self.session(session)?.grid_rows(&job, start, end)?)
            }
            Request::GridIds { session, job, start, end } => {
                answer(self.session(session)?.grid_ids(&job, start, end)?)
            }
            Request::Record { session, entity, id: record } => {
                answer(self.session(session)?.record(entity, id(&record)?)?)
            }
            Request::RunSql { session, tab, job, sql } => {
                self.run_sql(session, &tab, &job, &sql, emit)
            }
            Request::SqlRows { session, tab, start, end } => {
                answer(self.session(session)?.sql_rows(&tab, start, end)?)
            }
            Request::SqlRecord { session, tab, job, row } => {
                answer(self.session(session)?.sql_record(&tab, row, &self.jobs.start(&job))?)
            }
            Request::CloseTab { session, tab } => {
                self.session(session)?.close_tab(&tab);
                answer(())
            }
            Request::Cancel { job } => {
                self.jobs.cancel(&job);
                answer(())
            }
            Request::Export { session, job, from, only, options, target } => {
                let job = self.jobs.start(&job);
                let session = self.session(session)?;
                let source = self.export_source(&session, &from, only)?;
                match target {
                    Target::Preview => answer(export::preview(&session, &source, &options, &job)?),
                    Target::Text => answer(export::to_text(&session, &source, &options, &job)?),
                    Target::File(path) => {
                        let (rows, bytes) =
                            export::to_file(&session, &source, &options, &path, &job, emit)?;
                        answer(json!({ "rows": rows, "bytes": bytes }))
                    }
                }
            }
            Request::Scan { path, job } => {
                let result = scan::scan(&path, &self.jobs.start(&job), emit)?;
                answer(store().save_folder(&text(&path), &result)?)
            }
            Request::Folders => answer(store().folders()?),
            Request::ForgetFolder { path } => answer(store().forget_folder(&path)?),
            Request::Files => answer(store().files()?),
            Request::UpdateFile { path, change } => answer(store().update_file(&path, &change)?),
            Request::ForgetFile { path } => answer(store().forget_file(&path)?),
            Request::MoveFile { path, to } => {
                let to = real_path(&to)?;
                // A wrong choice must not take the history along.
                obx_sql::obx_reader::Database::open(&to)?;
                store().move_file(&path, &text(&to))?;
                answer(())
            }
            Request::Queries { path, text } => answer(store().queries(path.as_deref(), &text)?),
            Request::UpdateQuery { id, change } => answer(store().update_query(id, &change)?),
            Request::SaveQuery { path, sql } => answer(store().save_query(&path, &sql)?),
            Request::ForgetQuery { id } => answer(store().forget_query(id)?),
            Request::Clear { what } => answer(store().clear(&what)?),
            Request::Setting { key } => answer(store().setting(&key)?),
            // Loading a library runs its code, so only `SetLibrary` may choose one.
            Request::Set { key, .. } if key == LIBRARY => Err(Error::new("Not possible.")),
            Request::Set { key, value } => answer(store().set(&key, &value)?),
            Request::Library => {
                let path = store().setting(LIBRARY)?;
                let included = self.included.is_some();
                if path.is_null() && !included {
                    return answer(json!({ "path": null, "included": false }));
                }
                let mut state = json!({ "path": path, "included": included });
                match self.library() {
                    Ok(library) => state["version"] = json!(library.release()),
                    Err(error) => state["error"] = json!(error.message),
                }
                answer(state)
            }
            Request::SetLibrary { path } => {
                let file = path.clone().or_else(|| self.included.clone());
                let file = file.ok_or_else(|| Error::new("Choose an ObjectBox library first."))?;
                let library = self.load_library(file)?;
                let path = path.map(|path| text(&path));
                store().set(LIBRARY, &json!(path))?;
                answer(json!({
                    "path": path,
                    "included": self.included.is_some(),
                    "version": library.release(),
                }))
            }
            Request::SetValue { session, job, entity, column, ids, value } => {
                let session = self.session(session)?;
                let job = self.jobs.start(&job);
                answer(update::set_value(&session, entity, column, &ids, value.as_deref(), &job)?)
            }
            Request::CheckChanges { session, job, changes } => {
                let session = self.session(session)?;
                answer(edit::check(&session, &changes, &self.jobs.start(&job))?)
            }
            Request::ApplyChanges { session, job, changes, target, force } => {
                answer(self.apply(session, &job, &changes, &target, force, emit)?)
            }
            Request::Backups { path } => answer(self.backups.list(path.as_deref())),
            Request::RestoreBackup { id } => {
                let _writing = lock(&self.writing);
                let source = self.backups.get(&id)?.source().to_owned();
                if let Some(user) = obx_writer::user_of(&source) {
                    return answer(in_use(&user));
                }
                answer(json!({ "path": text(&self.backups.restore(&id)?) }))
            }
            Request::DeleteBackup { id } => answer(self.backups.remove(&id)?),
            Request::DeleteBackups => answer(self.backups.remove_all()?),
        }
    }
}
