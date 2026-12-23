//! Values as the user interface receives them.
use obx_sql::Kind;
use obx_sql::obx_reader::Value;
use obx_sql::rusqlite::types::ValueRef;
use serde_json::{Value as Json, json};

/// The name of a kind in the user interface.
pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Int | Kind::Unsigned | Kind::Real => "number",
        Kind::Bool => "bool",
        Kind::Date => "date",
        Kind::DateNano => "datenano",
        Kind::Text => "text",
        Kind::List => "list",
        Kind::Bytes => "bytes",
    }
}

/// Characters of a long text that a grid cell shows.
const PREVIEW: usize = 300;
/// Larger JSON texts are not parsed for the grid.
const MAX_FOLDED: usize = 1 << 20;
const MAX_KEYS: usize = 8;
/// JavaScript numbers are exact up to here.
const MAX_SAFE: i64 = (1 << 53) - 1;

pub fn from_sqlite(value: ValueRef<'_>) -> Value<'_> {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => Value::Int(i),
        ValueRef::Real(f) => Value::Real(f),
        ValueRef::Text(t) => Value::Text(t),
        ValueRef::Blob(b) => Value::Blob(b),
    }
}

/// A short form for the grid. Plain values are plain JSON. Others are objects with one of the keys
/// `num` (exact digits), `text` + `size` (cut off), `keys` or `items` + `size` (folded JSON),
/// `hex` + `size` (bytes).
pub fn short(kind: Kind, value: &Value) -> Json {
    match value {
        Value::Text(t) => short_text(&String::from_utf8_lossy(t)),
        Value::Json(t) => short_text(t),
        Value::Blob(b) => json!({ "hex": hex(&b[..b.len().min(24)]), "size": b.len() }),
        other => number(kind, other),
    }
}

/// Two versions of a value for a comparison. Where the short form would hide what is different,
/// this shows the text around the first difference.
pub fn difference(kind: Kind, before: &Value, after: &Value) -> (Json, Json) {
    const LEAD: usize = 40;
    let text = |value: &Value| match value {
        Value::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
        Value::Json(t) => Some(t.to_string()),
        Value::Blob(b) => Some(hex(b)),
        _ => None,
    };
    let (short_before, short_after) = (short(kind, before), short(kind, after));
    let is_cut = |cell: &Json, value: &Value| match value {
        Value::Blob(b) => b.len() > 24,
        _ => cell.get("size").is_some(),
    };
    let (Some(old), Some(new)) = (text(before), text(after)) else {
        return (short_before, short_after);
    };
    if !is_cut(&short_before, before) && !is_cut(&short_after, after) {
        return (short_before, short_after);
    }
    let same = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).count();
    let from = same.saturating_sub(LEAD);
    let part = |text: &str| {
        let shown: String = text.chars().skip(from).take(PREVIEW).collect();
        let start = if from > 0 { "…" } else { "" };
        let end = if text.chars().nth(from + PREVIEW).is_some() { "…" } else { "" };
        json!(format!("{start}{shown}{end}"))
    };
    (part(&old), part(&new))
}

/// The whole value. Bytes become hex.
pub fn full(kind: Kind, value: &Value) -> Json {
    match value {
        Value::Text(t) => json!(String::from_utf8_lossy(t)),
        Value::Json(t) => json!(t),
        Value::Blob(b) => json!({ "hex": hex(b), "size": b.len() }),
        other => number(kind, other),
    }
}

fn number(kind: Kind, value: &Value) -> Json {
    match (kind, value) {
        (Kind::Bool, Value::Int(i)) => json!(*i != 0),
        (Kind::Unsigned, Value::Int(i)) if *i < 0 => json!({ "num": (*i as u64).to_string() }),
        (_, Value::Int(i)) if (-MAX_SAFE..=MAX_SAFE).contains(i) => json!(i),
        (_, Value::Int(i)) => json!({ "num": i.to_string() }),
        (_, Value::Real(f)) if f.is_finite() => json!(f),
        (_, Value::Real(f)) => json!({ "num": f.to_string() }),
        _ => Json::Null,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn short_text(text: &str) -> Json {
    let size = text.len();
    if size <= MAX_FOLDED && looks_like_json(text) {
        match serde_json::from_str(text) {
            Ok(Json::Object(map)) => {
                let count = |v: &Json| v.as_array().map(Vec::len);
                let keys: Vec<_> = map.iter().take(MAX_KEYS).map(|(k, v)| (k, count(v))).collect();
                return json!({ "keys": keys, "more": map.len() - keys.len(), "size": size });
            }
            Ok(Json::Array(items)) if size > 60 => {
                return json!({ "items": items.len(), "size": size });
            }
            _ => {}
        }
    }
    match text.char_indices().nth(PREVIEW) {
        Some((end, _)) => json!({ "text": &text[..end], "size": size }),
        None => json!(text),
    }
}

pub fn looks_like_json(text: &str) -> bool {
    let text = text.trim();
    (text.starts_with('{') && text.ends_with('}')) || (text.starts_with('[') && text.ends_with(']'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_every_digit() {
        assert_eq!(short(Kind::Int, &Value::Int(42)), json!(42));
        assert_eq!(short(Kind::Int, &Value::Int(MAX_SAFE + 1)), json!({"num": "9007199254740992"}));
        assert_eq!(short(Kind::Unsigned, &Value::Int(-1)), json!({"num": "18446744073709551615"}));
        assert_eq!(short(Kind::Bool, &Value::Int(1)), json!(true));
        assert_eq!(short(Kind::Real, &Value::Real(f64::NAN)), json!({"num": "NaN"}));
    }

    #[test]
    fn shows_the_difference() {
        let show = |a: &str, b: &str| {
            difference(Kind::Text, &Value::Text(a.as_bytes()), &Value::Text(b.as_bytes()))
        };
        assert_eq!(show("a", "b"), (json!("a"), json!("b")));
        let long = "ệ".repeat(1000);
        let (old, new) = show(&format!("{long}1{long}"), &format!("{long}2{long}"));
        let lead = "ệ".repeat(40);
        assert!(old.as_str().unwrap().starts_with(&format!("…{lead}1")), "{old}");
        assert!(new.as_str().unwrap().starts_with(&format!("…{lead}2")), "{new}");
        let (old, new) = show(r#"{"a":1}"#, r#"{"a":2}"#);
        assert_eq!((old, new), (json!(r#"{"a":1}"#), json!(r#"{"a":2}"#)));
        let empty = difference(Kind::Text, &Value::Null, &Value::Text(b""));
        assert_eq!(empty, (json!(null), json!("")));
    }

    #[test]
    fn folds_json_and_cuts_text() {
        let folded = short(Kind::Text, &Value::Text(br#"{"b":1,"a":[1,2]}"#));
        assert_eq!(folded, json!({"keys": [["b", null], ["a", 2]], "more": 0, "size": 17}));
        let broken = short(Kind::Text, &Value::Text(b"{not json}"));
        assert_eq!(broken, json!("{not json}"));
        let long = "ệ".repeat(PREVIEW + 1);
        let cut = short(Kind::Text, &Value::Text(long.as_bytes()));
        assert_eq!(cut, json!({"text": "ệ".repeat(PREVIEW), "size": long.len()}));
        assert_eq!(full(Kind::Text, &Value::Text(long.as_bytes())), json!(long));
    }
}
