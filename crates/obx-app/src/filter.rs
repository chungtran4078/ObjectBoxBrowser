//! Turns the filters and sorting of the grid into SQL.
use crate::{Error, Result};
use obx_sql::rusqlite::types::Value;
use obx_sql::{Kind, TableNames, quote};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operator {
    Contains,
    Equals,
    Differs,
    Greater,
    Less,
    IsNull,
    IsNotNull,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Filter {
    pub column: usize,
    pub operator: Operator,
    /// Numbers, dates (milliseconds or nanoseconds) and booleans as text.
    #[serde(default)]
    pub value: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Sort {
    pub column: usize,
    #[serde(default)]
    pub descending: bool,
}

/// The query for the matching IDs in order.
pub fn query(
    table: &TableNames,
    kinds: &[Kind],
    filters: &[Filter],
    sort: Option<&Sort>,
) -> Result<(String, Vec<Value>)> {
    let column = |index: usize| {
        let name = table.columns.get(index).map(|name| quote(name));
        name.ok_or_else(|| Error::new("This column does not exist."))
    };
    let mut sql = format!("SELECT rowid FROM {}", quote(&table.name));
    let mut values = Vec::new();
    for (i, filter) in filters.iter().enumerate() {
        let name = column(filter.column)?;
        sql += if i == 0 { " WHERE " } else { " AND " };
        let comparison = match filter.operator {
            Operator::IsNull => {
                sql += &format!("{name} IS NULL");
                continue;
            }
            Operator::IsNotNull => {
                sql += &format!("{name} IS NOT NULL");
                continue;
            }
            Operator::Contains => {
                let escaped = filter.value.replace('\\', "\\\\");
                let escaped = escaped.replace('%', "\\%").replace('_', "\\_");
                values.push(Value::Text(format!("%{escaped}%")));
                sql += &format!("{name} LIKE ? ESCAPE '\\'");
                continue;
            }
            Operator::Equals => "=",
            // Unlike <>, this also finds rows without a value.
            Operator::Differs => "IS NOT",
            Operator::Greater => ">",
            Operator::Less => "<",
        };
        sql += &format!("{name} {comparison} ?");
        values.push(parse(kinds[filter.column], &filter.value)?);
    }
    if let Some(sort) = sort {
        let direction = if sort.descending { "DESC" } else { "ASC" };
        // The ID makes the order of equal values stable.
        sql += &format!(" ORDER BY {} {direction}, rowid {direction}", column(sort.column)?);
    } else {
        sql += " ORDER BY rowid";
    }
    Ok((sql, values))
}

fn parse(kind: Kind, text: &str) -> Result<Value> {
    let trimmed = text.trim();
    match kind {
        Kind::Text | Kind::List => Ok(Value::Text(text.to_owned())),
        Kind::Bool => match trimmed {
            "true" | "1" => Ok(Value::Integer(1)),
            "false" | "0" => Ok(Value::Integer(0)),
            _ => Err(Error::new("Enter true or false.")),
        },
        Kind::Bytes => Err(Error::new("Bytes cannot be compared.")),
        // SQL sees large unsigned numbers as negative ones.
        Kind::Unsigned if trimmed.parse::<u64>().is_ok_and(|n| n > i64::MAX as u64) => {
            Ok(Value::Integer(trimmed.parse::<u64>().unwrap_or_default() as i64))
        }
        _ => {
            let integer = trimmed.parse().map(Value::Integer).ok();
            let real = || trimmed.parse().ok().filter(|f: &f64| f.is_finite()).map(Value::Real);
            integer.or_else(real).ok_or_else(|| Error::new(format!("\"{text}\" is not a number.")))
        }
    }
}
