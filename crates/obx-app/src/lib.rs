//! Everything the app does, without a window. The interface sends requests as JSON.
mod cell;
mod dates;
mod error;
mod export;
mod filter;
mod jobs;
mod scan;
mod session;
mod snapshot;
mod store;

pub use error::{Error, Result};

use export::Options;
use filter::{Filter, Sort};
use jobs::Jobs;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use session::{Session, Source};
use snapshot::Snapshots;
use std::collections::HashMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use store::{FileChange, Outcome, QueryChange, Store};

/// Receives progress while a request runs.
pub type Emit<'a> = &'a (dyn Fn(Json) + Sync);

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
    Refresh {
        session: u32,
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

fn answer(value: impl Serialize) -> Result<String> {
    Ok(serde_json::to_string(&value)?)
}

impl App {
    /// `data` keeps the history, `cache` the private copies of open files.
    pub fn new(data: &Path, cache: &Path) -> Result<App> {
        let (store, notice) = Store::open(data)?;
        Ok(App {
            snapshots: Snapshots::new(cache.join("copies"))?,
            store: Mutex::new(store),
            notice: Mutex::new(notice),
            sessions: Mutex::default(),
            jobs: Jobs::default(),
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

    fn open(&self, path: &Path) -> Result<String> {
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
        answer(info)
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
            Request::Open { path } => self.open(&path),
            Request::Refresh { session } => {
                let path = self.session(session)?.source.clone();
                let opened = self.open(&path)?;
                lock(&self.sessions).1.remove(&session);
                Ok(opened)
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
            Request::Set { key, value } => answer(store().set(&key, &value)?),
        }
    }
}
