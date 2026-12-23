//! Command line access to a database file: `obxq <data.mdb> tables` or `obxq <data.mdb> <sql>...`.
use obx_sql::SqlDatabase;
use obx_sql::rusqlite::types::ValueRef;
use std::io::{BufWriter, Write, stdout};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, commands @ ..] = args.as_slice() else {
        return Err("usage: obxq <data.mdb> tables | <sql>...".into());
    };
    let start = Instant::now();
    let db = SqlDatabase::open(path)?;
    let conn = db.connect()?;
    eprintln!("open {:.1} ms", start.elapsed().as_secs_f64() * 1e3);
    let mut out = BufWriter::new(stdout().lock());

    for command in commands {
        let start = Instant::now();
        let mut count = 0;
        if command == "tables" {
            for (entity, table) in db.database().entities().iter().zip(db.tables()) {
                writeln!(out, "{}\t{}", table.name, db.database().count(entity)?)?;
                count += 1;
            }
        } else {
            let mut statement = conn.prepare(command)?;
            let columns = statement.column_count();
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let cells: Vec<_> = (0..columns).map(|i| cell(row.get_ref_unwrap(i))).collect();
                writeln!(out, "{}", cells.join("\t"))?;
                count += 1;
            }
        }
        out.flush()?;
        eprintln!("{count} rows, {:.1} ms", start.elapsed().as_secs_f64() * 1e3);
    }
    Ok(())
}

fn cell(value: ValueRef) -> String {
    match value {
        ValueRef::Null => "NULL".into(),
        ValueRef::Integer(i) => i.to_string(),
        ValueRef::Real(f) => f.to_string(),
        ValueRef::Text(t) => String::from_utf8_lossy(t).replace(['\t', '\n', '\r'], " "),
        ValueRef::Blob(b) => format!("<{} bytes>", b.len()),
    }
}
