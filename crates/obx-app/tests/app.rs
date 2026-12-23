//! Sends the same requests as the interface.
use obx_app::App;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

struct Client {
    app: App,
    dir: tempfile::TempDir,
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(name)
}

fn expected(name: &str) -> Value {
    serde_json::from_slice(&fs::read(fixture(name)).unwrap()).unwrap()
}

impl Client {
    fn new() -> Client {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(&dir.path().join("data"), &dir.path().join("cache")).unwrap();
        Client { app, dir }
    }

    fn events(&self, request: Value) -> (Result<Value, Value>, Vec<Value>) {
        let events = Mutex::new(Vec::new());
        let result =
            self.app.call(&request.to_string(), &|event| events.lock().unwrap().push(event));
        let result = match result {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap()),
            Err(error) => Err(serde_json::to_value(error).unwrap()),
        };
        (result, events.into_inner().unwrap())
    }

    fn call(&self, request: Value) -> Value {
        self.events(request).0.unwrap()
    }

    fn fail(&self, request: Value) -> Value {
        self.events(request).0.unwrap_err()
    }

    /// Opens a copy of a fixture and returns the session and the path.
    fn open(&self, name: &str) -> (Value, PathBuf) {
        let path = self.dir.path().join(name);
        fs::copy(fixture(name), &path).unwrap();
        (self.call(json!({"cmd": "open", "path": path})), path)
    }

    fn grid(&self, session: &Value, entity: usize, filters: Value, sort: Value) -> Vec<Value> {
        let done = self.call(json!({"cmd": "open_grid", "session": session, "job": "g",
            "entity": entity, "filters": filters, "sort": sort}));
        let total = done["rows"].as_u64().unwrap() as usize;
        let mut rows = Vec::new();
        while rows.len() < total {
            let page = self.call(json!({"cmd": "grid_rows", "session": session, "job": "g",
                "start": rows.len(), "end": rows.len() + 700}));
            rows.extend(page.as_array().unwrap().iter().cloned());
        }
        rows
    }
}

fn position(opened: &Value, entity: &str) -> usize {
    let entities = opened["entities"].as_array().unwrap();
    entities.iter().position(|e| e["name"] == entity).unwrap()
}

fn options(change: Value) -> Value {
    let mut options = json!({"format": "csv", "columns": null, "isoDates": true, "separator": ",",
        "header": true, "bom": false, "expandJson": true});
    options.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
    options
}

#[test]
fn opens_counts_and_closes() {
    let client = Client::new();
    let (opened, path) = client.open("shop.mdb");
    let names: Vec<_> = opened["entities"].as_array().unwrap().iter().map(|e| &e["name"]).collect();
    assert_eq!(names, ["Target", "AllTypes", "Customer", "Invoice", "Empty"]);
    let empty: Vec<_> =
        opened["entities"].as_array().unwrap().iter().map(|e| &e["empty"]).collect();
    assert_eq!(empty, [true, true, false, false, true]);
    let session = &opened["session"];
    let (done, events) = client.events(json!({"cmd": "count", "session": session, "job": "c"}));
    done.unwrap();
    let counts: Vec<_> = events.iter().map(|e| e["count"].as_u64().unwrap()).collect();
    assert_eq!(counts, [0, 0, 200, 3000, 0]);

    client.call(json!({"cmd": "close", "session": session}));
    let error = client.fail(json!({"cmd": "count", "session": session, "job": "c"}));
    assert_eq!(error["message"], "This file is closed.");
    let copies = fs::read_dir(client.dir.path().join("cache/copies")).unwrap().count();
    assert_eq!(copies, 0);
    assert_eq!(fs::read(path).unwrap(), fs::read(fixture("shop.mdb")).unwrap());
}

#[test]
fn shows_every_type() {
    let client = Client::new();
    let (opened, _) = client.open("types.mdb");
    let entity = position(&opened, "AllTypes");
    let kinds = opened["entities"][entity]["columns"].as_array().unwrap().iter();
    let kinds: Vec<_> = kinds.map(|c| c["kind"].as_str().unwrap()).collect();
    assert_eq!(
        kinds[..11].join(" "),
        "number bool number number number number number number date datenano bytes"
    );
    assert_eq!(kinds[11..], ["number", "text", "list", "list", "list", "list", "list", "list"]);

    let rows = client.grid(&opened["session"], entity, json!([]), Value::Null);
    let source = expected("types.json");
    let ids: Vec<_> = rows.iter().map(|r| r[0].as_str().unwrap()).collect();
    let all = source["AllTypes"].as_array().unwrap();
    assert_eq!(ids, all.iter().map(|r| r[0].to_string()).collect::<Vec<_>>());
    // Larger than what JavaScript numbers can hold.
    assert_eq!(rows[0][10], json!({"num": "1750000000123456789"}));
    assert_eq!(rows[0][11], json!({"hex": "0001ff", "size": 3}));
    assert_eq!((&rows[0][2], &rows[1][2]), (&json!(true), &json!(false)));
    assert_eq!(rows[2][8], Value::Null);

    let record = client.call(json!({"cmd": "record", "session": opened["session"],
        "entity": entity, "id": "1099511627777"}));
    assert_eq!(record[0], json!(1_099_511_627_777_u64));
    assert_eq!(record[12], "Tiếng Việt ✓");
    assert_eq!(record[16], "[-5,1099511627776]");
}

#[test]
fn filters_and_sorts_like_the_source() {
    let client = Client::new();
    let (opened, _) = client.open("shop.mdb");
    let entity = position(&opened, "Invoice");
    let source = expected("shop.json");
    let all = source["Invoice"].as_array().unwrap();
    let check = |filters: Value,
                 sort: Value,
                 keep: &dyn Fn(&Value) -> bool,
                 order: &dyn Fn(&mut Vec<&Value>)| {
        let mut wanted: Vec<_> = all.iter().filter(|row| keep(row)).collect();
        order(&mut wanted);
        assert!(!wanted.is_empty() && wanted.len() <= all.len());
        let rows = client.grid(&opened["session"], entity, filters, sort);
        let got: Vec<_> = rows.iter().map(|r| r[0].as_str().unwrap().to_owned()).collect();
        assert_eq!(got, wanted.iter().map(|r| r[0].to_string()).collect::<Vec<_>>());
    };
    let by_id = |_: &mut Vec<&Value>| {};
    check(json!([]), Value::Null, &|_| true, &by_id);
    let filter = |column: usize, operator: &str, value: &str| json!([{"column": column, "operator": operator, "value": value}]);
    check(filter(2, "greater", "3"), Value::Null, &|r| r[2].as_i64() > Some(3), &by_id);
    check(
        filter(3, "less", "10.5"),
        Value::Null,
        &|r| r[3].as_f64().is_some_and(|f| f < 10.5),
        &by_id,
    );
    check(filter(4, "equals", "true"), Value::Null, &|r| r[4] == true, &by_id);
    check(filter(1, "is_null", ""), Value::Null, &|r| r[1].is_null(), &by_id);
    check(filter(1, "is_not_null", ""), Value::Null, &|r| !r[1].is_null(), &by_id);
    let uuid = all.iter().find_map(|r| r[1].as_str()).unwrap();
    check(filter(1, "equals", uuid), Value::Null, &|r| r[1] == uuid, &by_id);
    check(filter(1, "differs", uuid), Value::Null, &|r| r[1] != uuid, &by_id);
    check(
        filter(6, "contains", "\"NO\": 12"),
        Value::Null,
        &|r| r[6].as_str().is_some_and(|s| s.contains("\"no\": 12")),
        &by_id,
    );
    let both = json!([{"column": 4, "operator": "equals", "value": "true"},
        {"column": 2, "operator": "less", "value": "2"}]);
    check(both, Value::Null, &|r| r[4] == true && r[2].as_i64() < Some(2), &by_id);
    check(json!([]), json!({"column": 5, "descending": true}), &|_| true, &|rows| {
        rows.sort_by_key(|r| std::cmp::Reverse((r[5].as_i64(), r[0].as_i64())));
    });
    check(json!([]), json!({"column": 2}), &|_| true, &|rows| {
        rows.sort_by_key(|r| (r[2].as_i64(), r[0].as_i64()));
    });

    // Wildcards of LIKE are ordinary characters here.
    let none =
        client.grid(&opened["session"], entity, filter(6, "contains", "n%\": 1"), Value::Null);
    assert!(none.is_empty());
    let error = client.fail(json!({"cmd": "open_grid", "session": opened["session"], "job": "x",
        "entity": entity, "filters": filter(2, "equals", "abc")}));
    assert_eq!(error["message"], "\"abc\" is not a number.");
    let ids = client.call(json!({"cmd": "open_grid", "session": opened["session"], "job": "i",
        "entity": entity}));
    assert_eq!(ids["rows"], all.len());
    let ids = client.call(json!({"cmd": "grid_ids", "session": opened["session"], "job": "i",
        "start": 1, "end": 4}));
    assert_eq!(ids, json!(["2", "3", "4"]));
    // The grid of an earlier job is gone.
    client.grid(&opened["session"], entity, json!([]), Value::Null);
    let stale = client.fail(json!({"cmd": "grid_rows", "session": opened["session"], "job": "old",
        "start": 0, "end": 5}));
    assert_eq!(stale["cancelled"], true);
}

#[test]
fn runs_sql_and_remembers_it() {
    let client = Client::new();
    let (opened, path) = client.open("shop.mdb");
    let session = &opened["session"];
    let run = |sql: &str| {
        client.events(
            json!({"cmd": "run_sql", "session": session, "tab": "t", "job": "s", "sql": sql}),
        )
    };
    let sql = "SELECT i.createdAt, c.name, count(*) AS n, i.payload FROM Invoice i
        JOIN Customer c ON c.uuid = i.customerUuid GROUP BY i.id ORDER BY i.id";
    let (done, events) = run(sql);
    let done = done.unwrap();
    let total = done["rows"].as_u64().unwrap() as usize;
    assert!(total > 1000);
    assert_eq!(done["columns"], events[0]["columns"]);
    let kinds: Vec<_> =
        events[0]["columns"].as_array().unwrap().iter().map(|c| &c["kind"]).collect();
    assert_eq!(kinds, [&json!("date"), &json!("text"), &Value::Null, &json!("text")]);
    let rows = client.call(json!({"cmd": "sql_rows", "session": session, "tab": "t",
        "start": total - 2, "end": total + 50}));
    assert_eq!(rows.as_array().unwrap().len(), 2);
    let full = client.call(json!({"cmd": "sql_record", "session": session, "tab": "t", "job": "r",
        "row": total - 1}));
    assert_eq!(full[0], rows[1][0]);
    assert!(full[3].as_str().unwrap().starts_with("{\"no\""));

    let random = "SELECT random(), payload || random() FROM Invoice WHERE id = 1";
    run(random).0.unwrap();
    let other = client
        .fail(json!({"cmd": "sql_record", "session": session, "tab": "t", "job": "r",
        "row": 0}));
    assert_eq!(other["message"], "This query returns other rows each time it runs.");

    let error = run("SELECT 'ệ😀', nope FROM Customer").0.unwrap_err();
    assert_eq!(error["message"], "no such column: nope");
    assert_eq!(error["offset"], 14);
    assert!(run("DELETE FROM Customer").0.is_err());

    let (done, events) = run("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n
        WHERE i < 200000) SELECT i FROM n");
    let done = done.unwrap();
    assert_eq!((&done["rows"], &done["cut"]), (&json!(100_000), &json!(true)));
    assert_eq!(events[1], json!({"rows": 200}));

    let path = fs::canonicalize(path).unwrap();
    let entries = client.call(json!({"cmd": "queries", "path": path, "text": ""}));
    assert_eq!(entries.as_array().unwrap().len(), 5);
    assert_eq!(entries[2]["error"], "no such column: nope");
    run(sql).0.unwrap();
    let entries = client.call(json!({"cmd": "queries", "path": null, "text": "JOIN customer"}));
    assert_eq!((&entries[0]["runs"], &entries[0]["rows"]), (&json!(2), &json!(total)));
}

#[test]
fn cancels_a_running_query() {
    let client = Client::new();
    let (opened, _) = client.open("shop.mdb");
    let request = json!({"cmd": "run_sql", "session": opened["session"], "tab": "t", "job": "long",
        "sql": "SELECT count(*) FROM Invoice a, Invoice b, Invoice c WHERE a.id + b.id = c.id * 7"});
    std::thread::scope(|scope| {
        let query = scope.spawn(|| client.fail(request));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!query.is_finished());
        client.call(json!({"cmd": "cancel", "job": "long"}));
        assert_eq!(query.join().unwrap()["cancelled"], true);
    });
    // The tab stays usable.
    let next = json!({"cmd": "run_sql", "session": opened["session"], "tab": "t", "job": "next",
        "sql": "SELECT count(*) FROM Invoice"});
    assert_eq!(client.call(next)["rows"], 1);
}

#[test]
fn refresh_shows_the_new_state_and_survives_a_missing_file() {
    let client = Client::new();
    let (opened, path) = client.open("shop.mdb");
    fs::copy(fixture("types.mdb"), &path).unwrap();
    let refreshed = client.call(json!({"cmd": "refresh", "session": opened["session"]}));
    assert_ne!(opened["session"], refreshed["session"]);
    let entity = position(&refreshed, "AllTypes");
    let rows = client.grid(&refreshed["session"], entity, json!([]), Value::Null);
    assert_eq!(rows.len(), 8);

    fs::remove_file(&path).unwrap();
    let error = client.fail(json!({"cmd": "refresh", "session": refreshed["session"]}));
    assert!(error["message"].as_str().unwrap().contains("was not found"));
    assert_eq!(client.grid(&refreshed["session"], entity, json!([]), Value::Null).len(), 8);
}

#[test]
fn exports_can_be_read_back() {
    let client = Client::new();
    let (opened, _) = client.open("shop.mdb");
    let entity = position(&opened, "Invoice");
    client.grid(&opened["session"], entity, json!([]), Value::Null);
    let source = expected("shop.json");
    let source = source["Invoice"].as_array().unwrap();
    let export = |from: Value, only: Value, options: Value, name: &str| {
        let path = client.dir.path().join(name);
        let done = client.call(json!({"cmd": "export", "session": opened["session"], "job": "e",
            "from": from, "only": only, "options": options, "target": {"file": path}}));
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(done["bytes"], text.len());
        (done["rows"].as_u64().unwrap() as usize, text)
    };
    let grid = || json!({"grid": "g"});

    let raw = json!({"format": "json", "isoDates": false, "expandJson": false});
    let (count, text) = export(grid(), Value::Null, options(raw), "all.json");
    let parsed: Vec<serde_json::Map<String, Value>> = serde_json::from_str(&text).unwrap();
    assert_eq!((count, parsed.len()), (source.len(), source.len()));
    for (object, row) in parsed.iter().zip(source) {
        assert_eq!(&object.values().cloned().collect::<Vec<_>>(), row.as_array().unwrap());
    }

    let lines = json!({"format": "json_lines", "columns": [6, 5, 0]});
    let (_, text) = export(grid(), json!(["3", "1", "99999"]), options(lines), "two.jsonl");
    let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[0].as_object().unwrap().keys().collect::<Vec<_>>(),
        ["payload", "createdAt", "id"]
    );
    assert_eq!((&lines[0]["id"], &lines[0]["payload"]["no"]), (&json!(1), &json!(0)));
    assert_eq!(lines[0]["createdAt"], "2025-06-15T15:06:40.000Z");

    let (_, text) = export(grid(), json!(["1", "2"]), options(json!({"bom": true})), "two.csv");
    let mut rows = text.strip_prefix('\u{feff}').unwrap().split("\r\n");
    assert_eq!(rows.next(), Some("id,customerUuid,qty,total,paid,createdAt,payload"));
    let first = rows.next().unwrap();
    assert!(first.starts_with("1,,0,0,true,2025-06-15T15:06:40.000Z,\"{\"\"no\"\": 0,"), "{first}");

    let sql = "SELECT id, id, '' AS empty, NULL AS none, x'00ff' AS raw, 9007199254740993 AS big,
        name FROM Customer WHERE id < 3";
    client.call(
        json!({"cmd": "run_sql", "session": opened["session"], "tab": "t", "job": "s", "sql": sql}),
    );
    let (_, text) =
        export(json!({"tab": "t"}), Value::Null, options(json!({"separator": ";"})), "sql.csv");
    assert_eq!(
        text,
        "id;id_2;empty;none;raw;big;name\r\n1;1;\"\";;AP8=;9007199254740993;An\r\n\
        2;2;\"\";;AP8=;9007199254740993;Bình\r\n"
    );

    let (preview, _) = client
        .events(json!({"cmd": "export", "session": opened["session"], "job": "e",
        "from": grid(), "options": options(json!({"columns": [0]})), "target": "preview"}));
    assert_eq!(preview.unwrap(), "id\r\n1\r\n2\r\n3\r\n");
    let names: Vec<_> =
        fs::read_dir(client.dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(names.iter().all(|name| !name.to_string_lossy().starts_with(".export-")));
}

#[test]
fn failed_exports_leave_nothing_behind() {
    let client = Client::new();
    let (opened, _) = client.open("shop.mdb");
    let folder = client.dir.path().join("out");
    fs::create_dir(&folder).unwrap();
    let sql = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n";
    client.call(
        json!({"cmd": "run_sql", "session": opened["session"], "tab": "t", "job": "s", "sql": sql}),
    );
    let export = json!({"cmd": "export", "session": opened["session"], "job": "e", "from": {"tab": "t"},
        "options": options(json!({})), "target": {"file": folder.join("endless.csv")}});
    std::thread::scope(|scope| {
        let running = scope.spawn(|| client.events(export));
        std::thread::sleep(std::time::Duration::from_millis(500));
        client.call(json!({"cmd": "cancel", "job": "e"}));
        let (result, events) = running.join().unwrap();
        assert_eq!(result.unwrap_err()["cancelled"], true);
        assert!(!events.is_empty());
    });
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    let copy = json!({"cmd": "export", "session": opened["session"], "job": "e", "from": {"tab": "t"},
        "options": options(json!({})), "target": "text"});
    assert!(client.fail(copy)["message"].as_str().unwrap().contains("10 MB"));
}

#[test]
fn never_exports_a_part_of_the_rows() {
    let client = Client::new();
    let (opened, _) = client.open("shop.mdb");
    let export = json!({"cmd": "export", "session": opened["session"], "job": "e",
        "from": {"grid": "g"}, "options": options(json!({})), "target": "text"});
    let during = Mutex::new(Vec::new());
    let grid = json!({"cmd": "open_grid", "session": opened["session"], "job": "g",
        "entity": position(&opened, "Invoice")});
    // The event arrives while the rows are still being collected.
    let result = client.app.call(&grid.to_string(), &|_| {
        during.lock().unwrap().push(client.fail(export.clone()));
    });
    assert!(result.is_ok());
    let during = during.into_inner().unwrap();
    assert!(!during.is_empty());
    assert!(during[0]["message"].as_str().unwrap().contains("still loading"));
    assert_eq!(client.call(export).as_str().unwrap().lines().count(), 3001);
}

#[test]
fn scans_folders() {
    let client = Client::new();
    let root = client.dir.path().join("dumps");
    for dir in ["a/objectbox", "b", "node_modules/x", ".git"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    fs::copy(fixture("shop.mdb"), root.join("a/objectbox/data.mdb")).unwrap();
    fs::copy(fixture("types.mdb"), root.join("b/renamed copy.MDB")).unwrap();
    fs::copy(fixture("types.mdb"), root.join("node_modules/x/data.mdb")).unwrap();
    fs::copy(fixture("types.mdb"), root.join(".git/data.mdb")).unwrap();
    fs::write(root.join("access.mdb"), b"\0\x01\0\0Standard Jet DB\0".repeat(900)).unwrap();
    fs::write(root.join("empty.mdb"), "").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&root, root.join("b/loop")).unwrap();

    let (result, events) = client.events(json!({"cmd": "scan", "path": root, "job": "f"}));
    let result = result.unwrap();
    let found = result["result"]["found"].as_array().unwrap();
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0]["entities"], 5);
    assert_eq!(events.iter().filter(|e| e.get("found").is_some()).count(), 2);
    assert_eq!(client.call(json!({"cmd": "folders"})), json!([result]));

    assert!(client.call(json!({"cmd": "resolve", "path": root}))["folder"].is_string());
    let direct = client.call(json!({"cmd": "resolve", "path": root.join("a/objectbox")}));
    assert!(direct["file"].as_str().unwrap().ends_with("data.mdb"));
    client.call(json!({"cmd": "forget_folder", "path": root}));
    fs::remove_dir_all(&root).unwrap();
    let error = client.fail(json!({"cmd": "scan", "path": root, "job": "f"}));
    assert_eq!(error["message"], "This folder does not exist any more.");
}

#[test]
fn explains_files_that_cannot_be_opened() {
    let client = Client::new();
    let path = client.dir.path().join("notes.mdb");
    fs::write(&path, "just text ".repeat(3000)).unwrap();
    let error = client.fail(json!({"cmd": "open", "path": path}));
    assert!(error["message"].as_str().unwrap().to_lowercase().contains("not an"), "{error}");
    let locate = json!({"cmd": "move_file", "path": "/gone/data.mdb", "to": path});
    assert_eq!(client.fail(locate)["message"], error["message"]);
    assert_eq!(client.call(json!({"cmd": "files"})), json!([]));
}
