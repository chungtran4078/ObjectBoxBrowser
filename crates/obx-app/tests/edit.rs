//! Changing files. Most tests need the library named by `OBX_LIBRARY`.
mod common;

use common::*;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// A client that may write, and a copy of the fixture in a folder of its own.
struct Editor {
    client: Client,
    opened: Value,
    path: PathBuf,
}

impl Editor {
    fn new(name: &str) -> Option<Editor> {
        let Some(library) = std::env::var_os("OBX_LIBRARY") else {
            eprintln!("SKIPPED: set OBX_LIBRARY to the path of libobjectbox");
            return None;
        };
        let editor = Self::without_library(name);
        editor.client.call(json!({"cmd": "set_library", "path": PathBuf::from(library)}));
        Some(editor)
    }

    fn without_library(name: &str) -> Editor {
        Self::with(Client::new(), name)
    }

    fn with(client: Client, name: &str) -> Editor {
        let folder = client.dir.path().join("project");
        fs::create_dir(&folder).unwrap();
        let path = folder.join(name);
        fs::copy(fixture("edit.mdb"), &path).unwrap();
        let opened = client.call(json!({"cmd": "open", "path": path}));
        Editor { client, opened, path }
    }

    fn session(&self) -> &Value {
        &self.opened["session"]
    }

    fn entity(&self, name: &str) -> usize {
        position(&self.opened, name)
    }

    fn column(&self, entity: &str, name: &str) -> usize {
        let columns = self.opened["entities"][self.entity(entity)]["columns"].as_array().unwrap();
        columns.iter().position(|c| c["name"] == name).unwrap()
    }

    fn change(&self, action: &str, entity: &str, id: Value, set: &[(&str, Value)]) -> Value {
        let set: Vec<_> =
            set.iter().map(|(name, v)| json!([self.column(entity, name), v])).collect();
        json!({"key": format!("{action}{id}"), "entity": self.entity(entity), "action": action,
            "id": id, "set": set})
    }

    fn request(&self, changes: &[Value], more: Value) -> Value {
        let mut request = json!({"cmd": "apply_changes", "session": self.session(), "job": "a",
            "changes": changes, "target": "this"});
        request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        request
    }

    fn check(&self, changes: &[Value]) -> Vec<Value> {
        let answer = self.client.call(json!({"cmd": "check_changes", "session": self.session(),
            "job": "c", "changes": changes}));
        answer.as_array().unwrap().clone()
    }

    fn apply(&mut self, changes: &[Value]) -> Value {
        let answer = self.client.call(self.request(changes, json!({})));
        assert_eq!(answer["verified"], true, "{answer}");
        self.opened = answer["opened"].clone();
        answer
    }

    fn rows(&self, entity: &str) -> Vec<Value> {
        self.client.grid(self.session(), self.entity(entity), json!([]), json!(null))
    }

    fn backups(&self) -> Vec<Value> {
        let answer = self.client.call(json!({"cmd": "backups", "path": self.opened["path"]}));
        answer.as_array().unwrap().clone()
    }
}

/// Files in the folder of the database, without the lock file that the library leaves behind.
fn files(path: &Path) -> Vec<String> {
    let entries = fs::read_dir(path.parent().unwrap()).unwrap();
    let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.filter(|name| name != "lock.mdb").collect();
    names.sort();
    names
}

#[test]
fn changes_adds_and_deletes() {
    let Some(mut editor) = Editor::new("data.mdb") else { return };
    let mut copy =
        editor.change("insert", "Person", json!(null), &[("email", json!("new@example.com"))]);
    copy["from"] = json!("4");
    let answer = editor.apply(&[
        editor.change(
            "update",
            "Person",
            json!("3"),
            &[
                ("name", json!("Tiếng Việt")),
                ("age", json!("-7")),
                ("born", json!(null)),
                ("photo", json!("00 ff")),
                ("place", json!("[4, 0.5]")),
            ],
        ),
        editor.change("delete", "Person", json!("20"), &[]),
        copy,
        editor.change("insert", "Team", json!(null), &[("name", json!(""))]),
    ]);
    assert_eq!(answer["ids"], json!([["insertnull", "21"], ["insertnull", "3"]]));
    let people = editor.rows("Person");
    assert_eq!(people.len(), 20);
    assert_eq!(
        people[2],
        json!(["3", 3, "p3@example.com", "Tiếng Việt", -7, null, 2,
        {"hex": "00ff", "size": 2}, "[4.0,0.5]"])
    );
    let (mut copy, original) = (people[19].clone(), people[3].clone());
    assert_eq!(copy[2], "new@example.com");
    copy[0] = original[0].clone();
    copy[1] = original[1].clone();
    copy[2] = original[2].clone();
    assert_eq!(copy, original);
    assert_eq!(editor.rows("Team")[2], json!(["3", 3, ""]));
    assert_eq!(files(&editor.path), ["data.mdb"]);

    let backups = editor.backups();
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0]["changes"], 4);
    assert_eq!(
        fs::read(backups[0]["path"].as_str().unwrap()).unwrap(),
        fs::read(fixture("edit.mdb")).unwrap()
    );
}

#[test]
fn a_failure_changes_nothing() {
    let Some(editor) = Editor::new("data.mdb") else { return };
    let before = editor.rows("Person");
    let changes = [
        editor.change("delete", "Person", json!("1"), &[]),
        editor.change("update", "Person", json!("2"), &[("name", json!("x"))]),
        editor.change("update", "Person", json!("3"), &[("email", json!("p9@example.com"))]),
    ];
    let error = editor.client.fail(editor.request(&changes, json!({})));
    assert_eq!(error["message"], "Person.email must be unique, and another record has this value.");
    assert_eq!(error["change"], "update\"3\"");
    // A deleted value is free again.
    let error = editor.client.fail(editor.request(
        &[editor.change("update", "Person", json!("3"), &[("age", json!("x"))])],
        json!({}),
    ));
    assert_eq!(error["message"], "Enter a whole number from -2147483648 to 2147483647.");
    let opened = editor.client.call(json!({"cmd": "open", "path": editor.path}));
    let entity = editor.entity("Person");
    assert_eq!(editor.client.grid(&opened["session"], entity, json!([]), json!(null)), before);
    assert_eq!(editor.backups(), [] as [Value; 0]);
}

#[test]
fn reuses_values_of_deleted_records() {
    let Some(mut editor) = Editor::new("data.mdb") else { return };
    editor.apply(&[
        editor.change("update", "Person", json!("1"), &[("email", json!("p2@example.com"))]),
        editor.change("delete", "Person", json!("2"), &[]),
    ]);
    assert_eq!(editor.rows("Person")[0][2], "p2@example.com");
}

#[test]
fn never_deletes_silently() {
    let Some(mut editor) = Editor::new("data.mdb") else { return };
    let change = editor.change("update", "Device", json!("1"), &[("serial", json!("B2"))]);
    let error = editor.client.fail(editor.request(&[change], json!({})));
    assert!(
        error["message"].as_str().unwrap().starts_with("Another record has the same unique value")
    );
    editor.apply(&[editor.change("insert", "Device", json!("99"), &[("serial", json!("C3"))])]);
    assert_eq!(editor.rows("Device")[2], json!(["99", 99, "C3", null]));
}

#[test]
fn reports_conflicts() {
    let Some(editor) = Editor::new("data.mdb") else { return };
    let mut other =
        Editor { client: Client::new(), opened: Value::Null, path: editor.path.clone() };
    other.client.call(json!({"cmd": "set_library", "path": std::env::var("OBX_LIBRARY").unwrap()}));
    other.opened = other.client.call(json!({"cmd": "open", "path": editor.path}));
    other.apply(&[
        other.change("update", "Person", json!("5"), &[("name", json!("theirs"))]),
        other.change("delete", "Person", json!("6"), &[]),
    ]);
    let changes = [
        editor.change("update", "Person", json!("4"), &[("name", json!("mine"))]),
        editor.change("update", "Person", json!("5"), &[("name", json!("mine"))]),
        editor.change("delete", "Person", json!("6"), &[]),
    ];
    let answer = editor.client.call(editor.request(&changes, json!({})));
    assert_eq!(answer, json!({"conflicts": ["update\"5\"", "delete\"6\""]}));
    // Other records of a file that changed can still be written.
    let answer = editor.client.call(editor.request(&changes[..1], json!({})));
    assert_eq!(answer["verified"], true);
    let entity = editor.entity("Person");
    let rows = editor.client.grid(&answer["opened"]["session"], entity, json!([]), json!(null));
    assert_eq!((&rows[3][3], &rows[4][3], rows.len()), (&json!("mine"), &json!("theirs"), 19));
}

#[test]
fn describes_changes() {
    let editor = Editor::without_library("data.mdb");
    let answers = editor.check(&[
        editor.change("delete", "Team", json!("1"), &[]),
        editor.change(
            "update",
            "Person",
            json!("2"),
            &[("team", json!("1")), ("name", json!(null))],
        ),
        editor.change(
            "update",
            "Person",
            json!("3"),
            &[("team", json!("77")), ("age", json!("1.5"))],
        ),
        editor.change("insert", "Device", json!("5"), &[("note", json!("n"))]),
        editor.change("insert", "Person", json!("5"), &[]),
        editor.change("insert", "Ticket", json!(null), &[]),
        editor.change("update", "Person", json!("500"), &[]),
    ]);
    let (team, name, age) = (
        editor.column("Person", "team"),
        editor.column("Person", "name"),
        editor.column("Person", "age"),
    );
    assert_eq!(answers[0]["cells"], json!([{"column": 1, "before": "Red", "after": null}]));
    assert_eq!(
        answers[0]["warnings"],
        json!([{"kind": "references", "entity": "Person", "column": "team", "count": 7}])
    );
    assert_eq!(
        answers[1]["cells"],
        json!([{"column": name, "before": "Person 1", "after": null}, {"column": team, "before": 1, "after": 1}])
    );
    // The team is deleted by the first change.
    assert_eq!(
        answers[1]["warnings"],
        json!([{"kind": "missing_target", "column": "team", "id": "1"}])
    );
    assert_eq!(answers[2]["problem"]["column"], age);
    assert_eq!(answers[3]["warnings"], json!([{"kind": "empty_fields", "count": 1}]));
    assert_eq!(answers[4]["problem"]["message"], "ObjectBox assigns the IDs of this entity.");
    assert_eq!(answers[5]["problem"]["message"], "Records of Ticket cannot be changed.");
    assert_eq!(answers[6]["problem"]["message"], "This record does not exist.");
    let entities = editor.opened["entities"].as_array().unwrap();
    let locked: Vec<_> = entities.iter().map(|e| e["locked"].as_str()).collect();
    assert_eq!(locked, [None, None, None, Some("sync")]);
    let twice = editor.change("delete", "Team", json!("1"), &[]);
    let error =
        editor.client.fail(json!({"cmd": "check_changes", "session": editor.session(), "job": "c",
        "changes": [twice, twice]}));
    assert_eq!(error["message"], "The same record is changed twice.");
}

#[test]
fn saves_copies_and_files_with_other_names() {
    let Some(mut editor) = Editor::new("tablet.mdb") else { return };
    let before = fs::read(&editor.path).unwrap();
    let change = editor.change("update", "Team", json!("2"), &[("name", json!("Green"))]);
    let copy = editor.path.with_file_name("copy.mdb");
    let answer = editor
        .client
        .call(editor.request(std::slice::from_ref(&change), json!({"target": {"copy": copy}})));
    assert_eq!(answer["path"], json!(copy));
    assert_eq!(fs::read(&editor.path).unwrap(), before);
    let opened = editor.client.call(json!({"cmd": "open", "path": copy}));
    let rows =
        editor.client.grid(&opened["session"], editor.entity("Team"), json!([]), json!(null));
    assert_eq!(rows[1][2], "Green");

    let same =
        editor.request(std::slice::from_ref(&change), json!({"target": {"copy": editor.path}}));
    assert_eq!(editor.client.fail(same)["message"], "Choose another file name for the copy.");
    editor.apply(&[change]);
    assert_eq!(editor.rows("Team")[1][2], "Green");
    assert_eq!(files(&editor.path), ["copy.mdb", "tablet.mdb"]);
    assert_eq!(editor.backups().len(), 1);
}

#[test]
fn restores_and_prunes_backups() {
    let Some(mut editor) = Editor::new("data.mdb") else { return };
    for number in 0..7 {
        let name = json!(format!("Team {number}"));
        editor.apply(&[editor.change("update", "Team", json!("1"), &[("name", name)])]);
    }
    let backups = editor.backups();
    assert_eq!(backups.len(), 5);
    // The newest one was made before the last change.
    editor.client.call(json!({"cmd": "restore_backup", "id": backups[0]["id"]}));
    editor.opened = editor.client.call(json!({"cmd": "refresh", "session": editor.session()}));
    assert_eq!(editor.rows("Team")[0][2], "Team 5");
    let after = editor.backups();
    assert_eq!((after.len(), &after[0]["changes"]), (5, &json!(null)));
    editor.apply(&[editor.change("delete", "Team", json!("1"), &[])]);
    editor.client.call(json!({"cmd": "delete_backups"}));
    assert_eq!(editor.backups(), [] as [Value; 0]);
}

#[test]
fn asks_before_writing_to_a_file_in_use() {
    #[cfg(unix)]
    {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        let Some(editor) = Editor::new("data.mdb") else { return };
        let change = editor.change("delete", "Team", json!("1"), &[]);
        fs::write(editor.path.with_file_name("lock.mdb"), [0; 8192]).unwrap();
        let script = "import fcntl,sys\nf=open(sys.argv[1],'r+b')\nfcntl.lockf(f,fcntl.LOCK_SH,1)\nprint('ready',flush=True)\nsys.stdin.read()";
        let mut other = Command::new("python3")
            .args(["-c", script])
            .arg(editor.path.with_file_name("lock.mdb"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        BufReader::new(other.stdout.as_mut().unwrap()).read_line(&mut String::new()).unwrap();
        let answer = editor.client.call(editor.request(&[change], json!({})));
        assert_eq!(answer["inUse"]["pid"], other.id());
        assert_eq!(fs::read(&editor.path).unwrap(), fs::read(fixture("edit.mdb")).unwrap());
        drop(other.stdin.take());
        other.wait().unwrap();
    }
}

#[test]
#[cfg(unix)]
fn suggests_a_copy_of_protected_files() {
    use std::os::unix::fs::PermissionsExt;
    let Some(editor) = Editor::new("data.mdb") else { return };
    fs::set_permissions(&editor.path, fs::Permissions::from_mode(0o444)).unwrap();
    let change = editor.change("delete", "Team", json!("1"), &[]);
    let error = editor.client.fail(editor.request(&[change], json!({})));
    assert_eq!(error["message"], "This file is write-protected. Save the changes as a copy.");
}

#[test]
fn uses_the_included_library_until_the_user_chooses_another() {
    let Some(library) = std::env::var_os("OBX_LIBRARY") else {
        eprintln!("SKIPPED: set OBX_LIBRARY to the path of libobjectbox");
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let name = format!("{}objectbox{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let included = folder.path().join(name);
    fs::copy(&library, &included).unwrap();
    let mut editor = Editor::with(Client::with_library(folder.path()), "data.mdb");
    let state = editor.client.call(json!({"cmd": "library"}));
    assert_eq!((&state["path"], &state["included"]), (&Value::Null, &json!(true)));
    assert!(state["version"].is_string(), "{state}");
    editor.apply(&[editor.change("update", "Person", json!("4"), &[("name", json!("new"))])]);

    let other = editor.client.dir.path().join("other");
    fs::copy(&library, &other).unwrap();
    let state = editor.client.call(json!({"cmd": "set_library", "path": other}));
    assert_eq!(state["path"], json!(other));
    assert_eq!(editor.client.call(json!({"cmd": "library"})), state);
    let state = editor.client.call(json!({"cmd": "set_library", "path": null}));
    assert_eq!(state["path"], Value::Null);
    assert_eq!(editor.client.call(json!({"cmd": "library"})), state);
}

#[test]
fn needs_a_library_that_the_user_chose() {
    let editor = Editor::without_library("data.mdb");
    let change = editor.change("delete", "Team", json!("1"), &[]);
    let error = editor.client.fail(editor.request(&[change], json!({})));
    assert_eq!(error["message"], "Choose an ObjectBox library first.");
    let state = editor.client.call(json!({"cmd": "library"}));
    assert_eq!(state, json!({"path": null, "included": false}));
    let error = editor.client.fail(json!({"cmd": "set_library", "path": null}));
    assert_eq!(error["message"], "Choose an ObjectBox library first.");
    editor.client.fail(json!({"cmd": "set", "key": "library", "value": "/tmp/x"}));
    let error = editor.client.fail(json!({"cmd": "set_library", "path": editor.path}));
    assert!(error["message"].as_str().unwrap().starts_with("The library cannot be loaded"));
    assert_eq!(editor.client.call(json!({"cmd": "library"}))["path"], Value::Null);
    assert_eq!(fs::read(&editor.path).unwrap(), fs::read(fixture("edit.mdb")).unwrap());
}

#[test]
fn names_changes_to_records_that_are_different_after_loading_again() {
    let Some(editor) = Editor::new("data.mdb") else { return };
    let name = |text: &str| json!(text);
    let mut copy = editor.change("insert", "Person", json!(null), &[]);
    copy["from"] = json!("3");
    let pending = [
        editor.change("update", "Person", json!("1"), &[("name", name("A"))]),
        editor.change("update", "Person", json!("2"), &[("name", name("B"))]),
        editor.change("delete", "Person", json!("4"), &[]),
        copy,
        editor.change("insert", "Team", json!(null), &[]),
    ];
    // Another window changes the records 2 and 3 and deletes 4.
    let opened = editor.client.call(json!({"cmd": "open", "path": editor.path}));
    let mut request = editor.request(
        &[
            editor.change("update", "Person", json!("2"), &[("age", json!("99"))]),
            editor.change("update", "Person", json!("3"), &[("age", json!("99"))]),
            editor.change("delete", "Person", json!("4"), &[]),
        ],
        json!({}),
    );
    request["session"] = opened["session"].clone();
    editor.client.call(request);
    let request = json!({"cmd": "refresh", "session": editor.session(), "changes": pending});
    let answer = editor.client.call(request);
    assert_eq!(answer["outdated"], json!(["update\"2\"", "delete\"4\"", "insertnull"]));
    let request = json!({"cmd": "refresh", "session": answer["session"], "changes": pending[..2]});
    assert_eq!(editor.client.call(request)["outdated"], json!([]));
}

#[test]
fn backs_up_what_a_copy_replaces() {
    let Some(editor) = Editor::new("data.mdb") else { return };
    let change = editor.change("delete", "Team", json!("1"), &[]);
    for content in [fs::read(fixture("shop.mdb")).unwrap(), b"no database".to_vec()] {
        let target = editor.path.with_file_name("other.mdb");
        fs::write(&target, &content).unwrap();
        let more = json!({"target": {"copy": target}});
        let answer = editor.client.call(editor.request(std::slice::from_ref(&change), more));
        let backup = answer["backup"]["path"].as_str().unwrap();
        assert_eq!(fs::read(backup).unwrap(), content);
        assert_ne!(fs::read(&target).unwrap(), content);
    }
}

#[test]
fn restores_over_a_damaged_file() {
    let Some(mut editor) = Editor::new("data.mdb") else { return };
    let before = fs::read(&editor.path).unwrap();
    editor.apply(&[editor.change("delete", "Team", json!("1"), &[])]);
    let id = editor.backups()[0]["id"].clone();
    for damaged in [&b""[..], b"not a database any more"] {
        fs::write(&editor.path, damaged).unwrap();
        editor.client.call(json!({"cmd": "restore_backup", "id": id}));
        assert_eq!(fs::read(&editor.path).unwrap(), before);
        let kept = editor.backups()[0]["path"].as_str().unwrap().to_owned();
        assert_eq!(fs::read(kept).unwrap(), damaged);
    }
}

#[test]
fn never_changes_a_backup() {
    let Some(mut editor) = Editor::new("data.mdb") else { return };
    editor.apply(&[editor.change("delete", "Team", json!("1"), &[])]);
    let backup = PathBuf::from(editor.backups()[0]["path"].as_str().unwrap());
    let before = fs::read(&backup).unwrap();
    let opened = editor.client.call(json!({"cmd": "open", "path": backup}));
    let change = editor.change("delete", "Team", json!("2"), &[]);
    let mut request = editor.request(std::slice::from_ref(&change), json!({}));
    request["session"] = opened["session"].clone();
    let refused = "This is a backup. Save the changes as a copy.";
    assert_eq!(editor.client.fail(request.clone())["message"], refused);
    request["target"] = json!({"copy": backup.with_file_name("new.mdb")});
    assert_eq!(editor.client.fail(request.clone())["message"], refused);
    request["target"] = json!({"copy": editor.path.with_file_name("new.mdb")});
    editor.client.call(request);
    assert_eq!(fs::read(&backup).unwrap(), before);
}

#[test]
fn recognizes_another_file_with_the_same_number() {
    let Some(editor) = Editor::new("people.mdb") else { return };
    // The same size and transaction number, but another root of the data.
    let mut other = fs::read(&editor.path).unwrap();
    let at = other.windows(8).position(|w| w == [0xDE, 0xC0, 0xEF, 0xBE, 1, 0, 0, 0]).unwrap();
    other[at + 100] ^= 1;
    fs::write(&editor.path, &other).unwrap();
    let change = editor.change("delete", "Team", json!("1"), &[]);
    let error = editor.client.fail(editor.request(&[change], json!({})));
    assert_eq!(error["message"], "The file changed since it was opened. Reload it first.");
    assert_eq!(fs::read(&editor.path).unwrap(), other);
}

impl Editor {
    fn sql(&self, sql: &str) -> Value {
        json!({"cmd": "run_sql", "session": self.session(), "tab": "t", "job": "s", "sql": sql})
    }

    /// The changes of an UPDATE as the interface sends them back.
    fn changes(&self, answer: &Value) -> Vec<Value> {
        let updated = answer["updated"].as_array().unwrap().iter();
        let change = |one: &Value| {
            let set = one["set"].as_array().unwrap().iter();
            let set: Vec<_> = set.filter(|v| v[2] == false).map(|v| json!([v[0], v[1]])).collect();
            json!({"key": one["id"], "entity": one["entity"], "action": "update", "id": one["id"],
                "set": set})
        };
        updated.map(change).filter(|c| c["set"] != json!([])).collect()
    }
}

#[test]
fn an_update_in_sql_only_proposes_changes() {
    let editor = Editor::without_library("data.mdb");
    let before = fs::read(&editor.path).unwrap();
    let sql = "UPDATE Person SET name = 'New', age = age * 2.0, photo = x'0AFF', team = NULL,
        place = '[1, 2.5]' WHERE id = 1";
    let answer = editor.client.call(editor.sql(sql));
    let person = editor.entity("Person");
    let set =
        |name: &str, value: Value, same: bool| json!([editor.column("Person", name), value, same]);
    assert_eq!(
        answer["updated"],
        json!([{"entity": person, "id": "1", "set": [
            set("name", json!("New"), false),
            set("age", json!("40"), false),
            set("photo", json!("0aff"), false),
            set("team", json!(null), false),
            set("place", json!("[1, 2.5]"), false),
        ]}])
    );
    assert_eq!((&answer["rows"], &answer["columns"]), (&json!(1), &json!([])));

    // Values that the file has already are no change.
    let same = editor.client.call(editor.sql("UPDATE Person SET name = name, born = born"));
    assert_eq!(same["rows"], 0);
    assert_eq!(same["updated"].as_array().unwrap().len(), 20);
    assert!(editor.changes(&same).is_empty());

    assert_eq!(fs::read(&editor.path).unwrap(), before);
    let rows = editor.client.call(editor.sql("SELECT name FROM Person WHERE id = 1"));
    assert_eq!((&rows["rows"], rows.get("updated")), (&json!(1), None));
}

#[test]
fn an_update_in_sql_names_what_is_wrong() {
    let editor = Editor::without_library("data.mdb");
    for (sql, message) in [
        ("UPDATE Ticket SET title = 'x'", "Records of Ticket cannot be changed."),
        ("UPDATE Person SET id = 5", "id: This field cannot be edited."),
        ("UPDATE Person SET rowid = 5", "rowid: This field cannot be edited."),
        (
            "UPDATE Person SET age = 'old'",
            "age: Enter a whole number from -2147483648 to 2147483647.",
        ),
        (
            "UPDATE Person SET age = 1.5",
            "age: Enter a whole number from -2147483648 to 2147483647.",
        ),
        ("UPDATE Person SET photo = 'ab'", "photo: Write bytes as x'0aff'."),
        ("UPDATE Person SET name = x'00'", "name: Bytes do not fit into this field."),
        ("DELETE FROM Person", "only SELECT and UPDATE are possible here"),
        ("INSERT INTO Team(name) VALUES ('x')", "only SELECT and UPDATE are possible here"),
        ("SELECT nope FROM Person", "no such column: nope"),
        ("UPDATE Person SET nope = 1", "no such column: nope"),
    ] {
        assert_eq!(editor.client.fail(editor.sql(sql))["message"], message, "{sql}");
    }
    let error = editor.client.fail(editor.sql("UPDATE Person SET name = nope"));
    assert_eq!(error["offset"], 25, "{error}");
}

#[test]
fn applies_an_update_from_sql() {
    let Some(mut editor) = Editor::new("data.mdb") else { return };
    let sql = "UPDATE Person SET name = upper(name), age = age + 1 WHERE id <= 3";
    let changes = editor.changes(&editor.client.call(editor.sql(sql)));
    assert_eq!(changes.len(), 3);
    assert!(editor.check(&changes).iter().all(|answer| answer["problem"].is_null()));
    editor.apply(&changes);
    let sql = "SELECT group_concat(name || age, ',') FROM Person WHERE id <= 4";
    editor.client.call(editor.sql(sql));
    let rows = editor.client.call(json!({"cmd": "sql_rows", "session": editor.session(),
        "tab": "t", "start": 0, "end": 1}));
    assert_eq!(rows, json!([["PERSON 021,PERSON 122,PERSON 223,Person 323"]]));
}

#[test]
fn proposes_one_value_for_many_records() {
    let editor = Editor::without_library("data.mdb");
    let request = |entity: &str, column: &str, ids: Value, value: Value| {
        json!({"cmd": "set_value", "session": editor.session(), "job": "s",
            "entity": editor.entity(entity), "column": editor.column(entity, column),
            "ids": ids, "value": value})
    };
    // The first record has this age already.
    let answer = editor.client.call(request("Person", "age", json!(["1", "2"]), json!("20")));
    let (person, age) = (editor.entity("Person"), editor.column("Person", "age"));
    assert_eq!(
        answer,
        json!([
            {"entity": person, "id": "1", "set": [[age, "20", true]]},
            {"entity": person, "id": "2", "set": [[age, "20", false]]},
        ])
    );
    let answer = editor.client.call(request("Person", "name", json!(["2"]), json!(null)));
    assert_eq!(answer[0]["set"][0][1], json!(null));

    let many: Vec<_> = (0..10_001).map(|id| id.to_string()).collect();
    for (request, message) in [
        (
            request("Person", "age", json!(["1"]), json!("old")),
            "Enter a whole number from -2147483648 to 2147483647.",
        ),
        (request("Person", "id", json!(["1"]), json!("5")), "This field cannot be edited."),
        (request("Person", "age", json!(["999"]), json!("5")), "This record does not exist."),
        (request("Person", "age", json!(many), json!("5")), "Apply at most 10000 changes at once."),
        (request("Ticket", "title", json!([]), json!("x")), "Records of Ticket cannot be changed."),
    ] {
        assert_eq!(editor.client.fail(request)["message"], message);
    }
}
