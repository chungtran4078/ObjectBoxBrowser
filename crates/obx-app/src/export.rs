//! Writes rows as CSV or JSON.
use crate::cell::looks_like_json;
use crate::dates::iso;
use crate::jobs::Job;
use crate::session::{Session, Source};
use crate::{Emit, Error, Result};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use obx_sql::Kind;
use obx_sql::obx_reader::Value;
use serde::Deserialize;
use serde_json::json;
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::{Duration, Instant};

const PREVIEW_ROWS: usize = 3;
const MAX_COPY: usize = 10 << 20;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Csv,
    /// One array.
    Json,
    /// One object per line.
    JsonLines,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub format: Format,
    /// Positions of the columns to write, in order. All if absent.
    pub columns: Option<Vec<usize>>,
    /// Dates as ISO 8601 in UTC instead of numbers.
    pub iso_dates: bool,
    pub separator: char,
    pub header: bool,
    /// A byte order mark, so that Excel detects UTF-8.
    pub bom: bool,
    /// Text that contains a JSON object or array becomes part of the JSON output.
    pub expand_json: bool,
}

/// Writes the file next to its target first, so that a failure leaves nothing half done.
pub fn to_file(
    session: &Session,
    source: &Source,
    options: &Options,
    path: &Path,
    job: &Job,
    emit: Emit,
) -> Result<(usize, u64)> {
    let dir = path.parent().ok_or_else(|| Error::new("Choose a file name."))?;
    let file = tempfile::Builder::new().prefix(".export-").tempfile_in(dir)?;
    let mut out = BufWriter::with_capacity(1 << 20, file);
    let total = source.len();
    let mut last = Instant::now();
    let rows = write(session, source, options, &mut out, job, &mut |rows, _| {
        if last.elapsed() > Duration::from_millis(150) {
            last = Instant::now();
            emit(json!({ "rows": rows, "total": total }));
        }
        true
    })?;
    let file = out.into_inner().map_err(|e| e.into_error())?;
    let bytes = file.as_file().metadata()?.len();
    allow_reading(file.as_file())?;
    file.persist(path).map_err(|e| e.error)?;
    Ok((rows, bytes))
}

/// Temporary files are private. The exported one gets the usual permissions.
#[cfg(unix)]
fn allow_reading(file: &std::fs::File) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    Ok(file.set_permissions(std::fs::Permissions::from_mode(0o644))?)
}

#[cfg(not(unix))]
fn allow_reading(_: &std::fs::File) -> Result<()> {
    Ok(())
}

/// The first rows of the output.
pub fn preview(session: &Session, source: &Source, options: &Options, job: &Job) -> Result<String> {
    let mut out = Vec::new();
    write(session, source, options, &mut out, job, &mut |rows, _| rows < PREVIEW_ROWS)?;
    Ok(String::from_utf8_lossy(&out).trim_start_matches('\u{feff}').to_owned())
}

/// The complete output for the clipboard.
pub fn to_text(session: &Session, source: &Source, options: &Options, job: &Job) -> Result<String> {
    let options = Options { bom: false, ..options.clone() };
    let mut out = Vec::new();
    let mut fits = true;
    write(session, source, &options, &mut out, job, &mut |_, bytes| {
        fits = bytes <= MAX_COPY;
        fits
    })?;
    if !fits {
        return Err(Error::new("This is more than 10 MB. Export it to a file instead."));
    }
    String::from_utf8(out).map_err(|e| Error::new(e.to_string()))
}

/// Calls `more` after each row with the number of rows and bytes so far. It returns false to stop.
fn write(
    session: &Session,
    source: &Source,
    options: &Options,
    out: &mut dyn Write,
    job: &Job,
    more: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<usize> {
    let columns = match &options.columns {
        Some(columns) => columns.clone(),
        None => (0..source.columns.len()).collect(),
    };
    if columns.iter().any(|&c| c >= source.columns.len()) {
        return Err(Error::new("This column does not exist."));
    }
    let names: Vec<_> = columns.iter().map(|&c| source.columns[c].0.as_str()).collect();
    let keys = names.iter().map(serde_json::to_string).collect::<Result<Vec<_>, _>>()?;
    let mut line = Vec::new();
    if options.format == Format::Csv {
        if options.bom {
            line.extend("\u{feff}".as_bytes());
        }
        if options.header {
            for (i, name) in names.iter().enumerate() {
                separate(&mut line, i, options.separator);
                csv_text(&mut line, name, options.separator);
            }
            line.extend(b"\r\n");
        }
    } else if options.format == Format::Json {
        line.push(b'[');
    }
    out.write_all(&line)?;
    let (mut rows, mut bytes) = (0, line.len());
    session.read(source, job, &mut |kinds, values| {
        line.clear();
        match options.format {
            Format::Csv => {
                for (i, &c) in columns.iter().enumerate() {
                    separate(&mut line, i, options.separator);
                    csv_value(&mut line, kinds[c], &values[c], options);
                }
                line.extend(b"\r\n");
            }
            Format::Json | Format::JsonLines => {
                if options.format == Format::Json {
                    line.extend(if rows == 0 { &b"\n  "[..] } else { b",\n  " });
                }
                line.push(b'{');
                for (i, &c) in columns.iter().enumerate() {
                    separate(&mut line, i, ',');
                    line.extend(keys[i].as_bytes());
                    line.push(b':');
                    json_value(&mut line, kinds[c], &values[c], options)?;
                }
                line.push(b'}');
                if options.format == Format::JsonLines {
                    line.push(b'\n');
                }
            }
        }
        out.write_all(&line)?;
        rows += 1;
        bytes += line.len();
        Ok(more(rows, bytes))
    })?;
    if options.format == Format::Json {
        out.write_all(if rows == 0 { b"]\n" } else { b"\n]\n" })?;
    }
    out.flush()?;
    Ok(rows)
}

fn separate(line: &mut Vec<u8>, index: usize, separator: char) {
    if index > 0 {
        line.extend(separator.encode_utf8(&mut [0; 4]).as_bytes());
    }
}

fn csv_text(line: &mut Vec<u8>, text: &str, separator: char) {
    if text.is_empty() || text.contains(['"', '\r', '\n', separator]) {
        line.push(b'"');
        line.extend(text.replace('"', "\"\"").as_bytes());
        line.push(b'"');
    } else {
        line.extend(text.as_bytes());
    }
}

/// Dates as ISO 8601, if wanted and possible.
fn date(kind: Kind, value: i64, options: &Options) -> Option<String> {
    match kind {
        Kind::Date if options.iso_dates => iso(value, 1000),
        Kind::DateNano if options.iso_dates => iso(value, 1_000_000_000),
        _ => None,
    }
}

/// Numbers with all digits.
fn integer(kind: Kind, value: i64) -> String {
    match kind {
        Kind::Unsigned => (value as u64).to_string(),
        Kind::Bool => (value != 0).to_string(),
        _ => value.to_string(),
    }
}

fn text<'a>(value: &'a Value) -> Option<Cow<'a, str>> {
    match value {
        Value::Text(text) => Some(String::from_utf8_lossy(text)),
        Value::Json(text) => Some(Cow::Borrowed(text)),
        Value::Blob(bytes) => Some(Cow::Owned(BASE64_STANDARD.encode(bytes))),
        _ => None,
    }
}

fn csv_value(line: &mut Vec<u8>, kind: Kind, value: &Value, options: &Options) {
    match value {
        Value::Null => {}
        Value::Int(i) => {
            line.extend(date(kind, *i, options).unwrap_or_else(|| integer(kind, *i)).as_bytes());
        }
        Value::Real(f) => csv_text(line, &f.to_string(), options.separator),
        other => csv_text(line, &text(other).unwrap_or_default(), options.separator),
    }
}

fn json_value(line: &mut Vec<u8>, kind: Kind, value: &Value, options: &Options) -> Result<()> {
    match value {
        Value::Null => line.extend(b"null"),
        Value::Int(i) => match date(kind, *i, options) {
            Some(date) => serde_json::to_writer(line, &date)?,
            None => line.extend(integer(kind, *i).as_bytes()),
        },
        // Writes null for infinity and NaN, which JSON does not have.
        Value::Real(f) => serde_json::to_writer(line, f)?,
        Value::Json(text) => line.extend(text.as_bytes()),
        other => {
            let text = text(other).unwrap_or_default();
            let expand = options.expand_json && matches!(other, Value::Text(_));
            if expand && looks_like_json(&text) && serde_json::from_str::<&RawValue>(&text).is_ok()
            {
                compact(line, &text);
            } else {
                serde_json::to_writer(line, &text)?;
            }
        }
    }
    Ok(())
}

/// Copies valid JSON without the space between tokens. Unlike parsing it, this keeps every digit.
fn compact(line: &mut Vec<u8>, json: &str) {
    let (mut quoted, mut escaped) = (false, false);
    for byte in json.bytes() {
        if quoted {
            quoted = byte != b'"' || escaped;
            escaped = byte == b'\\' && !escaped;
        } else if byte.is_ascii_whitespace() {
            continue;
        } else {
            quoted = byte == b'"';
        }
        line.push(byte);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compacts_only_outside_of_strings() {
        let mut out = Vec::new();
        compact(&mut out, "{ \"a b\" : \"x \\\" y\\\\\" ,\n \"n\" : 12345678901234567890.10 }");
        let expected = r#"{"a b":"x \" y\\","n":12345678901234567890.10}"#;
        assert_eq!(String::from_utf8(out).unwrap(), expected);
    }
}
