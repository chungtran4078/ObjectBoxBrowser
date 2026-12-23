//! Finds the ObjectBox databases inside a folder.
use crate::jobs::Job;
use crate::{Emit, Error, Result};
use obx_sql::obx_reader::Database;
use serde_json::{Value as Json, json};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, UNIX_EPOCH};
use walkdir::{DirEntry, WalkDir};

/// Emits `{found}` for every database and `{folders}` as progress. Returns everything it found,
/// also when it was stopped early.
pub fn scan(root: &Path, job: &Job, emit: Emit) -> Result<Json> {
    if !root.is_dir() {
        return Err(Error::new("This folder does not exist any more."));
    }
    let (mut found, mut denied, mut folders) = (Vec::new(), Vec::new(), 0);
    let mut last = Instant::now();
    let walk = WalkDir::new(root).sort_by_file_name().into_iter().filter_entry(|e| !is_skipped(e));
    for entry in walk {
        if job.stopped() {
            break;
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                denied.extend(error.path().map(|path| path.display().to_string()));
                continue;
            }
        };
        if entry.file_type().is_dir() {
            folders += 1;
        } else if entry.file_type().is_file()
            && let Some(database) = check(entry.path())
        {
            emit(json!({ "found": database }));
            found.push(database);
        }
        if last.elapsed() > Duration::from_millis(150) {
            last = Instant::now();
            emit(json!({ "folders": folders }));
        }
    }
    let stopped = job.stopped();
    Ok(json!({ "found": found, "denied": denied, "folders": folders, "stopped": stopped }))
}

fn is_skipped(entry: &DirEntry) -> bool {
    entry.depth() > 0
        && entry.file_type().is_dir()
        && (entry.file_name() == ".git" || entry.file_name() == "node_modules")
}

/// Reads only the header and the schema. Other files that end in .mdb are left out.
fn check(path: &Path) -> Option<Json> {
    if !path.extension()?.eq_ignore_ascii_case("mdb") {
        return None;
    }
    let entities = Database::open(path).ok()?.entities().len();
    let info = fs::metadata(path).ok()?;
    let modified = info.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64;
    (entities > 0).then(|| {
        json!({
            "path": path.display().to_string(),
            "entities": entities,
            "size": info.len(),
            "modified": modified,
        })
    })
}
