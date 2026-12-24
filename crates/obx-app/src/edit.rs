//! Changes records of a database. Nothing else in the app writes to a user's file, except
//! `Backups::restore`.
use crate::backup::{Backup, Backups, copy};
use crate::cell::{difference, short};
use crate::jobs::Job;
use crate::session::Session;
use crate::snapshot::{last_change, same_state};
use crate::{Emit, Error, Result, input};
use obx_sql::obx_reader::{Database, Entity, PropertyType, Value, decode};
use obx_writer::{Field, Library, Mode, Transaction, User, encode, fields, user_of};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

pub const MAX_CHANGES: usize = 10_000;
/// Values that identify a record in the list of changes.
const SHOWN: usize = 4;

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Action {
    Insert,
    Update,
    Delete,
}

#[derive(Deserialize)]
pub struct Change {
    /// Chosen by the interface to recognize the change in answers.
    key: String,
    entity: usize,
    action: Action,
    /// Required, except for new records, where it is a wish.
    id: Option<String>,
    /// A record to copy the other fields of a new one from.
    from: Option<String>,
    /// Column positions and the new values as text.
    #[serde(default)]
    set: Vec<(usize, Option<String>)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// The open file.
    This,
    Copy(PathBuf),
}

/// A change whose input is valid.
struct Prepared<'a> {
    change: &'a Change,
    entity: &'a Entity,
    id: Option<i64>,
    /// The record that the user looked at, or the one to copy.
    base: Option<&'a [u8]>,
    set: Vec<(usize, Field<'static>)>,
}

struct Problem {
    column: Option<usize>,
    error: Error,
}

impl From<Error> for Problem {
    fn from(error: Error) -> Self {
        Problem { column: None, error }
    }
}

/// Why records of an entity cannot be changed.
pub fn locked(entity: &Entity) -> Option<&'static str> {
    if entity.is_synced() {
        Some("sync")
    } else if entity.is_time_series() {
        Some("time_series")
    } else {
        None
    }
}

fn prepare<'a>(session: &'a Session, change: &'a Change) -> Result<Prepared<'a>, Problem> {
    let entity = session.entity(change.entity)?;
    if locked(entity).is_some() {
        return Err(Error::new(format!("Records of {} cannot be changed.", entity.name)).into());
    }
    let db = session.database();
    let record = |id: &str| -> Result<(i64, &'a [u8])> {
        let id = crate::id(id)?;
        let record = db.record(entity, id)?;
        Ok((id, record.ok_or_else(|| Error::new("This record does not exist."))?))
    };
    let missing = || Error::new("This is not an ID.");
    let (id, base) = match change.action {
        Action::Insert => {
            let from = change.from.as_deref().map(record).transpose()?;
            let id = change.id.as_deref().map(|text| {
                let id = text.trim().parse::<i64>().ok().filter(|id| *id > 0 && *id < i64::MAX);
                id.ok_or_else(missing)
            });
            let at = entity.properties.iter().position(|p| p.is_id());
            let id = id.transpose().map_err(|error| Problem { column: at, error })?;
            if id.is_some() && !at.is_some_and(|at| entity.properties[at].is_assignable()) {
                let error = Error::new("ObjectBox assigns the IDs of this entity.");
                return Err(Problem { column: at, error });
            }
            (id, from.map(|(_, record)| record))
        }
        _ => {
            let (id, record) = record(change.id.as_deref().ok_or_else(missing)?)?;
            (Some(id), Some(record))
        }
    };
    if let (true, Some(base)) = (change.action != Action::Delete, base)
        && fields(entity, base).map_err(Error::from)?.is_none()
    {
        return Err(Error::new("This record has a field of an unknown type.").into());
    }
    let mut set = Vec::new();
    for (column, text) in &change.set {
        let property = entity.properties.get(*column);
        let property = property.ok_or_else(|| Error::new("This column does not exist."))?;
        let problem = |error| Problem { column: Some(*column), error };
        if property.is_id() {
            return Err(problem(Error::new("This field cannot be edited.")));
        }
        set.push((*column, input::parse(property, text.as_deref()).map_err(problem)?));
    }
    Ok(Prepared { change, entity, id, base, set })
}

/// The bytes of a record with the changes. They are read again, because the library would also
/// store damaged records.
fn build(
    entity: &Entity,
    id: i64,
    base: Option<&[u8]>,
    set: &[(usize, Field<'static>)],
) -> Result<Vec<u8>> {
    let damaged = || Error::new("The new record cannot be read back. Nothing was changed.");
    let mut all = match base {
        Some(base) => fields(entity, base)?.ok_or_else(damaged)?,
        None => vec![Field::Absent; entity.properties.len()],
    };
    for (column, field) in set {
        all[*column] = field.clone();
    }
    for (property, field) in entity.properties.iter().zip(&mut all) {
        if property.is_id() {
            *field = Field::Scalar(id.to_le_bytes().to_vec().into());
        }
    }
    let record = encode(entity, &all);
    if fields(entity, &record)?.as_ref() == Some(&all) { Ok(record) } else { Err(damaged()) }
}

/// Describes changes for the review: problems, warnings, and values before and after.
pub fn check(session: &Session, changes: &[Change], job: &Job) -> Result<Vec<Json>> {
    limit(changes)?;
    let deleted: HashSet<(usize, i64)> = (changes.iter())
        .filter(|change| change.action == Action::Delete)
        .filter_map(|change| Some((change.entity, crate::id(change.id.as_deref()?).ok()?)))
        .collect();
    let references = references(session, &deleted, job)?;
    let mut answers = Vec::new();
    for change in changes {
        job.check()?;
        answers.push(match prepare(session, change) {
            Ok(prepared) => describe(session, &prepared, &deleted, &references)?,
            Err(Problem { column, error }) => json!({
                "key": change.key,
                "problem": { "column": column, "message": error.message },
                "cells": [],
                "warnings": [],
            }),
        });
    }
    Ok(answers)
}

/// The keys of changes to records that differ between two states of a file. The user made these
/// changes while looking at the old state.
pub fn outdated(old: &Session, new: &Session, changes: &[Change]) -> Vec<String> {
    let same = |change: &Change, id: &str| -> Option<bool> {
        let entity = old.entity(change.entity).ok()?;
        let now = new.database().entities().iter().find(|e| *e == entity)?;
        let id = crate::id(id).ok()?;
        let before = old.database().record(entity, id).ok()??;
        let after = new.database().record(now, id).ok()??;
        // The app may have saved the same values in another arrangement.
        Some(before == after || fields(entity, before).ok()?? == fields(now, after).ok()??)
    };
    let differs = |change: &&Change| {
        let id = if change.action == Action::Insert { &change.from } else { &change.id };
        // What cannot be compared counts as different.
        id.as_deref().is_some_and(|id| same(change, id) != Some(true))
    };
    changes.iter().filter(differs).map(|change| change.key.clone()).collect()
}

fn limit(changes: &[Change]) -> Result<()> {
    if changes.len() > MAX_CHANGES {
        return Err(Error::new(format!("Apply at most {MAX_CHANGES} changes at once.")));
    }
    let mut seen = HashSet::new();
    let twice = changes.iter().any(|change| {
        change.action != Action::Insert && !seen.insert((change.entity, change.id.as_deref()))
    });
    if twice { Err(Error::new("The same record is changed twice.")) } else { Ok(()) }
}

type References = HashMap<(usize, i64), Vec<(String, String, usize)>>;

/// The records that point to deleted ones. ObjectBox clears these relations.
fn references(session: &Session, deleted: &HashSet<(usize, i64)>, job: &Job) -> Result<References> {
    let mut found = References::new();
    let db = session.database();
    for (from, entity) in db.entities().iter().enumerate() {
        for property in &entity.properties {
            let target = db.entities().iter().position(|e| Some(e.id) == property.target);
            let Some(target) = target else { continue };
            if property.kind != PropertyType::Relation
                || !deleted.iter().any(|(entity, _)| *entity == target)
            {
                continue;
            }
            let mut counts = HashMap::new();
            let mut records = db.records(entity);
            records.seek(0)?;
            while let Some(id) = records.id()? {
                job.check()?;
                if let Value::Int(to) = decode(property, records.data()?)?
                    && deleted.contains(&(target, to))
                    && !deleted.contains(&(from, id))
                {
                    *counts.entry(to).or_insert(0) += 1;
                }
                records.next()?;
            }
            for (to, count) in counts {
                let one = (entity.name.clone(), property.name.clone(), count);
                found.entry((target, to)).or_default().push(one);
            }
        }
    }
    Ok(found)
}

fn describe(
    session: &Session,
    prepared: &Prepared,
    deleted: &HashSet<(usize, i64)>,
    references: &References,
) -> Result<Json> {
    let Prepared { change, entity, id, base, set } = prepared;
    let kinds = session.kinds(change.entity);
    let cell = |column: usize, record: &[u8]| -> Result<Json> {
        Ok(short(kinds[column], &decode(&entity.properties[column], record)?))
    };
    let mut cells = Vec::new();
    let mut warnings = Vec::new();
    if change.action == Action::Delete {
        let record = base.expect("deleted records exist");
        for column in 0..entity.properties.len() {
            let value = cell(column, record)?;
            if !value.is_null() && !entity.properties[column].is_id() && cells.len() < SHOWN {
                cells.push(json!({ "column": column, "before": value, "after": null }));
            }
        }
        let here = (change.entity, id.expect("deleted records have an ID"));
        for (entity, column, count) in references.get(&here).into_iter().flatten() {
            warnings.push(json!({
                "kind": "references", "entity": entity, "column": column, "count": count
            }));
        }
    } else {
        let record = build(entity, id.unwrap_or(0), *base, set)?;
        let changed: HashSet<_> = set.iter().map(|(column, _)| *column).collect();
        let mut empty = 0;
        for (column, property) in entity.properties.iter().enumerate() {
            let mut after = cell(column, &record)?;
            let insert = change.action == Action::Insert;
            if insert && !property.is_id() && after.is_null() {
                empty += 1;
            }
            if changed.contains(&column) || (insert && !property.is_id() && !after.is_null()) {
                let mut before = Json::Null;
                if let (Some(base), false) = (base, insert) {
                    let old = decode(property, base)?;
                    (before, after) = difference(kinds[column], &old, &decode(property, &record)?);
                }
                cells.push(json!({ "column": column, "before": before, "after": after }));
            }
            if property.kind == PropertyType::Relation
                && (insert || changed.contains(&column))
                && let Value::Int(to) = decode(property, &record)?
                && to != 0
            {
                let entities = session.database().entities();
                let target = entities.iter().position(|e| Some(e.id) == property.target);
                let exists = target.is_some_and(|target| {
                    !deleted.contains(&(target, to))
                        && session
                            .database()
                            .record(&entities[target], to)
                            .is_ok_and(|r| r.is_some())
                });
                if !exists {
                    warnings.push(json!({
                        "kind": "missing_target", "column": property.name, "id": to.to_string()
                    }));
                }
            }
        }
        if empty > 0 {
            warnings.push(json!({ "kind": "empty_fields", "count": empty }));
        }
    }
    Ok(json!({ "key": change.key, "problem": null, "cells": cells, "warnings": warnings }))
}

pub enum Outcome {
    /// Another program has the file open. Nothing was changed.
    InUse(User),
    /// The keys of changes to records that are different in the file by now. Nothing was changed.
    Conflicts(Vec<String>),
    Done(Done),
}

pub struct Done {
    pub path: PathBuf,
    /// The IDs of new records by the keys of their changes.
    pub ids: Vec<(String, String)>,
    pub backup: Option<Backup>,
    pub expected: Expected,
}

/// What the file must contain afterwards.
pub struct Expected {
    /// The number of the transaction. A larger one means that another program wrote since.
    version: u64,
    /// Entity ID, record ID, and the record unless it was deleted.
    records: Vec<(u32, i64, Option<Vec<u8>>)>,
}

impl Expected {
    /// Compares the file with the changes.
    pub fn is_met(&self, db: &Database, version: u64) -> bool {
        version != self.version
            || self.records.iter().all(|(entity, id, record)| {
                let same = || -> Option<bool> {
                    let entity = db.entities().iter().find(|e| e.id == *entity)?;
                    let stored = db.record(entity, *id).ok()?;
                    match (stored, record) {
                        (None, None) => Some(true),
                        (Some(stored), Some(record)) => {
                            Some(fields(entity, stored).ok()?? == fields(entity, record).ok()??)
                        }
                        _ => Some(false),
                    }
                };
                same() == Some(true)
            })
    }
}

/// Everything that `apply` works with.
pub struct Context<'a> {
    pub session: &'a Session,
    pub library: &'a Library,
    pub backups: &'a Backups,
    pub job: &'a Job<'a>,
    pub emit: Emit<'a>,
}

enum Written {
    Conflicts(Vec<String>),
    Done { ids: Vec<(String, String)>, expected: Expected },
}

impl Context<'_> {
    /// `force` also writes while another program uses the file.
    pub fn apply(&self, changes: &[Change], target: &Target, force: bool) -> Result<Outcome> {
        limit(changes)?;
        let prepared = changes.iter().map(|change| {
            prepare(self.session, change)
                .map_err(|problem| Error { change: Some(change.key.clone()), ..problem.error })
        });
        let prepared = prepared.collect::<Result<Vec<_>>>()?;
        let written = match target {
            Target::This => &self.session.source,
            Target::Copy(path) => path,
        };
        if self.backups.contain(written) {
            return Err(Error::new("This is a backup. Save the changes as a copy."));
        }
        match target {
            // The library opens nothing but `data.mdb`.
            Target::This if self.session.source.file_name().is_some_and(|n| n == "data.mdb") => {
                self.apply_here(&prepared, force)
            }
            Target::This => self.apply_to_copy(&prepared, &self.session.source, true),
            Target::Copy(path) => self.apply_to_copy(&prepared, path, false),
        }
    }

    fn apply_here(&self, prepared: &[Prepared], force: bool) -> Result<Outcome> {
        let source = &self.session.source;
        let folder =
            source.parent().ok_or_else(|| Error::new("The folder of this file is missing."))?;
        let writable = File::options().write(true).open(source).is_ok()
            && tempfile::tempfile_in(folder).is_ok();
        if !writable {
            return Err(Error::new("This file is write-protected. Save the changes as a copy."));
        }
        // Must come before the library opens the file, see `user_of`.
        if let (false, Some(user)) = (force, user_of(source)) {
            return Ok(Outcome::InUse(user));
        }
        let mut backup = None;
        let result = self.write(folder, prepared, &mut || {
            backup = Some(self.backups.create(source, Some(prepared.len()))?);
            Ok(())
        });
        match result {
            Ok(Written::Done { ids, expected }) => {
                self.backups.prune(source);
                Ok(Outcome::Done(Done { path: source.clone(), ids, backup, expected }))
            }
            other => {
                if let Some(backup) = backup {
                    let _ = self.backups.remove(&backup.id);
                }
                other.map(|written| match written {
                    Written::Conflicts(keys) => Outcome::Conflicts(keys),
                    Written::Done { .. } => unreachable!("handled above"),
                })
            }
        }
    }

    /// Changes a copy and moves it to `path` when everything is right.
    fn apply_to_copy(&self, prepared: &[Prepared], path: &Path, replace: bool) -> Result<Outcome> {
        let folder = path.parent().filter(|folder| folder.is_dir());
        let folder = folder.ok_or_else(|| Error::new("The folder of this file is missing."))?;
        let same = |a: &Path, b: &Path| fs::canonicalize(a).ok() == fs::canonicalize(b).ok();
        if !replace && path.exists() && same(path, &self.session.source) {
            return Err(Error::new("Choose another file name for the copy."));
        }
        // Another file is about to be replaced. An app could be using it.
        if let (true, Some(user)) = (path.ends_with("data.mdb") && path.exists(), user_of(path)) {
            return Ok(Outcome::InUse(user));
        }
        let temporary = tempfile::Builder::new().prefix(".obx-edit-").tempdir_in(folder)?;
        let copied = temporary.path().join("data.mdb");
        copy(self.session.copy_path(), &copied)?;
        let (ids, expected) = match self.write(temporary.path(), prepared, &mut || Ok(()))? {
            Written::Conflicts(keys) => return Ok(Outcome::Conflicts(keys)),
            Written::Done { ids, expected } => (ids, expected),
        };
        let version = last_change(&copied)?;
        if !expected.is_met(&Database::open(&copied)?, version) {
            return Err(Error::new("The new record cannot be read back. Nothing was changed."));
        }
        let mut backup = None;
        if replace {
            if !same_state(path, self.session.copy_path())? {
                return Err(Error::new("The file changed since it was opened. Reload it first."));
            }
            backup = Some(self.backups.create(path, Some(prepared.len()))?);
        } else if path.exists() {
            backup = Some(self.backups.create_of_any(path, Some(prepared.len()))?);
        }
        fs::rename(&copied, path)?;
        self.backups.prune(path);
        Ok(Outcome::Done(Done { path: path.to_owned(), ids, backup, expected }))
    }

    /// Runs all changes in one transaction. `ready` is called when nobody else can write any more
    /// and nothing has been changed yet.
    fn write(
        &self,
        folder: &Path,
        prepared: &[Prepared],
        ready: &mut dyn FnMut() -> Result<()>,
    ) -> Result<Written> {
        let path = folder.join("data.mdb");
        let size = fs::metadata(&path)?.len();
        // The usual limit of 1 GB is kept, so that the file does not outgrow what the app can open.
        let limit = (size > 900 << 20).then(|| size / 1024 * 11 / 10);
        let store = self.library.open(folder, limit).map_err(explain)?;
        let mut transaction = store.write().map_err(explain)?;
        let before = last_change(&path)?;
        let now = Database::open(&path)?;
        for change in prepared {
            if !now.entities().contains(change.entity) {
                return Err(Error::new(format!(
                    "The structure of {} changed since the file was opened. Reload it first.",
                    change.entity.name
                )));
            }
        }
        drop(now);
        let mut conflicts = Vec::new();
        for one in prepared.iter().filter(|one| one.change.action != Action::Insert) {
            self.job.check()?;
            let id = one.id.expect("checked before");
            if transaction.get(one.entity.id, id).map_err(explain)?.as_deref() != one.base {
                conflicts.push(one.change.key.clone());
            }
        }
        if !conflicts.is_empty() {
            return Ok(Written::Conflicts(conflicts));
        }
        ready()?;
        let mut ids = Vec::new();
        let mut records = Vec::new();
        // In this order, a unique value of a deleted record can be used again.
        for action in [Action::Delete, Action::Update, Action::Insert] {
            for one in prepared.iter().filter(|one| one.change.action == action) {
                self.job.check()?;
                let (id, record) = one
                    .write(&mut transaction)
                    .map_err(|error| Error { change: Some(one.change.key.clone()), ..error })?;
                if action == Action::Insert {
                    ids.push((one.change.key.clone(), id.to_string()));
                }
                records.push((one.entity.id, id, record));
                if records.len().is_multiple_of(100) {
                    (self.emit)(json!({ "done": records.len() }));
                }
            }
        }
        // Last chance to stop.
        self.job.check()?;
        transaction.commit().map_err(explain)?;
        Ok(Written::Done { ids, expected: Expected { version: before + 1, records } })
    }
}

impl Prepared<'_> {
    /// Returns the ID and the new content.
    fn write(&self, transaction: &mut Transaction) -> Result<(i64, Option<Vec<u8>>)> {
        let entity = self.entity;
        // Such a property deletes other records without telling. See `Property::replaces`.
        let watched = entity.properties.iter().any(|property| property.replaces());
        let before = if watched { transaction.count(entity.id).map_err(explain)? } else { 0 };
        let (id, record, added) = match self.change.action {
            Action::Delete => {
                let id = self.id.expect("checked before");
                transaction.remove(entity.id, id).map_err(explain)?;
                return Ok((id, None));
            }
            Action::Update => {
                let id = self.id.expect("checked before");
                // Deleting a record may have cleared relations in this one.
                let now = transaction.get(entity.id, id).map_err(explain)?;
                let record = build(entity, id, now.as_deref(), &self.set)?;
                transaction.put(entity.id, id, &record, Mode::Update).map_err(explain)?;
                (id, record, 0)
            }
            Action::Insert => {
                let id = transaction.new_id(entity.id, self.id).map_err(explain)?;
                let record = build(entity, id, self.base, &self.set)?;
                transaction.put(entity.id, id, &record, Mode::Insert).map_err(explain)?;
                (id, record, 1)
            }
        };
        if watched && transaction.count(entity.id).map_err(explain)? != before + added {
            return Err(Error::new(
                "Another record has the same unique value, and saving this one would delete it.",
            ));
        }
        Ok((id, Some(record)))
    }
}

/// Errors of the library in words for the user.
fn explain(error: obx_writer::Error) -> Error {
    match error.code {
        obx_writer::Error::UNIQUE => {
            // "Unique constraint for Person.email would be violated by …"
            let name = error.message.split(" for ").nth(1).and_then(|m| m.split(' ').next());
            Error::new(match name {
                Some(name) => format!("{name} must be unique, and another record has this value."),
                None => error.message,
            })
        }
        obx_writer::Error::DATABASE_FULL => {
            Error::new("The database has reached its size limit. Nothing was changed.")
        }
        _ => Error::new(error.message),
    }
}

/// Used by the interface to decide whether a record can be updated.
pub fn has_unknown_type(entity: &Entity) -> bool {
    let unknown = |kind| matches!(kind, PropertyType::Unknown(_));
    entity.properties.iter().any(|property| unknown(property.kind))
}
