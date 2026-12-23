//! SQLite names ignore case, ObjectBox names do not.
use std::collections::HashSet;

/// Makes names usable as SQLite identifiers in one namespace. Later duplicates get a suffix.
pub fn unique<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let unique = |name: &'a str| {
        // SQLite reserves this prefix.
        let reserved = name.to_ascii_lowercase().starts_with("sqlite_");
        let base = if reserved { format!("_{name}") } else { name.to_owned() };
        let mut candidate = base.clone();
        let mut number = 2;
        while !seen.insert(candidate.to_ascii_lowercase()) {
            candidate = format!("{base}_{number}");
            number += 1;
        }
        candidate
    };
    names.into_iter().map(unique).collect()
}

/// Writes a name as an SQL identifier.
pub fn quote(name: &str) -> String {
    // SQLite reads SQL up to the first NUL byte.
    format!("\"{}\"", name.replace('"', "\"\"").replace('\0', ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_distinct_names_and_numbers_the_rest() {
        assert_eq!(unique(["uuid", "UUID", "name", "Uuid"]), ["uuid", "UUID_2", "name", "Uuid_3"]);
        assert_eq!(unique(["a", "A", "A_2"]), ["a", "A_2", "A_2_2"]);
        assert_eq!(unique(["sqlite_master"]), ["_sqlite_master"]);
    }

    #[test]
    fn quotes_identifiers() {
        assert_eq!(quote("a\"b"), "\"a\"\"b\"");
    }
}
