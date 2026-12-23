//! Changes copies of a fixture through the official library, named by `OBX_LIBRARY`.
use obx_reader::{Database, Entity};
use obx_writer::{Error, Field, Library, Mode, Store, encode, fields, user_of};
use std::ffi::{CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn library() -> Option<&'static Library> {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    let load = || {
        let Some(path) = std::env::var_os("OBX_LIBRARY") else {
            eprintln!("SKIPPED: set OBX_LIBRARY to the path of libobjectbox");
            return None;
        };
        Some(Library::load(Path::new(&path)).unwrap())
    };
    LIBRARY.get_or_init(load).as_ref()
}

struct Copy {
    dir: tempfile::TempDir,
    before: Database,
}

impl Copy {
    fn new() -> Copy {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/edit.mdb");
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(&fixture, dir.path().join("data.mdb")).unwrap();
        Copy { dir, before: Database::open(fixture).unwrap() }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("data.mdb")
    }

    fn entity(&self, name: &str) -> &Entity {
        self.before.entities().iter().find(|e| e.name == name).unwrap()
    }

    /// A record of the fixture with other values for some properties.
    fn changed(&self, entity: &str, from: i64, changes: &[(&str, Field)]) -> Vec<u8> {
        let entity = self.entity(entity);
        let record = self.before.record(entity, from).unwrap().unwrap();
        let mut all = fields(entity, record).unwrap().unwrap();
        for (name, field) in changes {
            all[entity.properties.iter().position(|p| p.name == *name).unwrap()] = field.clone();
        }
        encode(entity, &all)
    }
}

fn text(text: &str) -> Field<'static> {
    Field::Text(text.as_bytes().to_vec().into())
}

fn int(value: i32) -> Field<'static> {
    Field::Scalar(value.to_le_bytes().to_vec().into())
}

fn long(value: i64) -> Field<'static> {
    Field::Scalar(value.to_le_bytes().to_vec().into())
}

#[repr(C)]
struct Ids {
    ids: *const u64,
    count: usize,
}

enum Condition<'a> {
    Text(&'a str),
    Int(i64),
    Near([f32; 2]),
}

/// Asks the library, which uses its indexes, as the user's app does.
fn find(store: &Store, entity: u32, property: &str, condition: Condition) -> Vec<u64> {
    let file = unsafe { libloading::Library::new(std::env::var_os("OBX_LIBRARY").unwrap()) };
    let file = file.unwrap();
    macro_rules! function {
        ($name:literal, fn($($argument:ty),*) -> $result:ty) => {
            *file.get::<unsafe extern "C" fn($($argument),*) -> $result>($name).unwrap()
        };
    }
    type Handle = *mut c_void;
    let name = CString::new(property).unwrap();
    unsafe {
        let property = function!(
            b"obx_store_entity_property_id",
            fn(Handle, u32, *const c_char) -> u32
        )(store.handle(), entity, name.as_ptr());
        assert_ne!(property, 0);
        let builder =
            function!(b"obx_query_builder", fn(Handle, u32) -> Handle)(store.handle(), entity);
        let added = match condition {
            Condition::Text(value) => {
                let value = CString::new(value).unwrap();
                let equals = function!(
                    b"obx_qb_equals_string",
                    fn(Handle, u32, *const c_char, bool) -> c_int
                );
                equals(builder, property, value.as_ptr(), true)
            }
            Condition::Int(value) => {
                function!(b"obx_qb_equals_int", fn(Handle, u32, i64) -> c_int)(
                    builder, property, value,
                )
            }
            Condition::Near(place) => {
                let near = function!(
                    b"obx_qb_nearest_neighbors_f32",
                    fn(Handle, u32, *const f32, usize) -> c_int
                );
                near(builder, property, place.as_ptr(), 1)
            }
        };
        assert_ne!(added, 0);
        let query = function!(b"obx_query", fn(Handle) -> Handle)(builder);
        let found = function!(b"obx_query_find_ids", fn(Handle) -> *mut Ids)(query);
        assert!(!found.is_null());
        let ids = match (*found).count {
            0 => Vec::new(),
            count => std::slice::from_raw_parts((*found).ids, count).to_vec(),
        };
        function!(b"obx_id_array_free", fn(*mut Ids) -> ())(found);
        function!(b"obx_query_close", fn(Handle) -> c_int)(query);
        function!(b"obx_qb_close", fn(Handle) -> c_int)(builder);
        ids
    }
}

#[test]
fn keeps_indexes_up_to_date() {
    let Some(library) = library() else { return };
    let copy = Copy::new();
    let (person, team) = (copy.entity("Person").id, copy.entity("Team").id);
    let store = library.open(copy.dir.path(), None).unwrap();
    let mut change = store.write().unwrap();
    let place = Field::Vector(
        [90f32, 90.0].iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>().into(),
        4,
    );
    let record =
        copy.changed("Person", 3, &[("name", text("New")), ("age", int(99)), ("place", place)]);
    change.put(person, 3, &record, Mode::Update).unwrap();
    let id = change.new_id(person, None).unwrap();
    assert_eq!(id, 21);
    let record = copy.changed(
        "Person",
        1,
        &[("id", long(id)), ("email", text("n@example.com")), ("name", text("Added"))],
    );
    change.put(person, id, &record, Mode::Insert).unwrap();
    assert!(change.remove(person, 8).unwrap());
    assert!(!change.remove(person, 8).unwrap());
    assert!(change.remove(team, 1).unwrap());
    assert_eq!(change.count(person).unwrap(), 20);
    change.commit().unwrap();

    let name = |value| find(&store, person, "name", Condition::Text(value));
    assert_eq!(name("New"), [3]);
    assert_eq!(name("Person 2"), [13, 18]);
    assert_eq!(name("Added"), [21]);
    assert_eq!(find(&store, person, "age", Condition::Int(99)), [3]);
    assert_eq!(find(&store, person, "place", Condition::Near([89.0, 89.0])), [3]);
    assert_eq!(find(&store, person, "email", Condition::Text("p8@example.com")), [0u64; 0]);
    drop(store);

    let db = Database::open(copy.path()).unwrap();
    assert_eq!(db.count(copy.entity("Person")).unwrap(), 20);
    // Deleting a team clears the relations to it.
    let person = copy.entity("Person");
    let at = person.properties.iter().position(|p| p.name == "team").unwrap();
    let team_of = |id| {
        let record = db.record(person, id).unwrap().unwrap();
        fields(person, record).unwrap().unwrap()[at].clone()
    };
    assert_eq!(team_of(2), long(0));
    assert_eq!(team_of(6), long(2));
}

#[test]
fn undoes_everything_without_commit() {
    let Some(library) = library() else { return };
    let copy = Copy::new();
    let person = copy.entity("Person").id;
    let store = library.open(copy.dir.path(), None).unwrap();
    let mut change = store.write().unwrap();
    change.remove(person, 1).unwrap();
    let double = copy.changed("Person", 2, &[("email", text("p5@example.com"))]);
    let error = change.put(person, 2, &double, Mode::Update).unwrap_err();
    assert_eq!(error.code, Error::UNIQUE);
    assert!(error.message.contains("email"), "{error}");
    drop(change);
    drop(store);
    let db = Database::open(copy.path()).unwrap();
    let entity = copy.entity("Person");
    for id in 1..=20 {
        assert_eq!(db.record(entity, id).unwrap(), copy.before.record(entity, id).unwrap());
    }
}

#[test]
fn respects_the_rules_of_the_schema() {
    let Some(library) = library() else { return };
    let copy = Copy::new();
    let store = library.open(copy.dir.path(), None).unwrap();
    let mut change = store.write().unwrap();
    let device = copy.entity("Device").id;
    assert!(change.new_id(copy.entity("Person").id, Some(500)).is_err());
    assert_eq!(change.new_id(device, Some(1 << 40)).unwrap(), 1 << 40);
    // A property that replaces: the other record disappears without an error.
    let record = copy.changed("Device", 1, &[("serial", text("B2"))]);
    change.put(device, 1, &record, Mode::Update).unwrap();
    assert_eq!(change.count(device).unwrap(), 1);
    assert_eq!(change.get(device, 2).unwrap(), None);
    assert!(change.new_id(copy.entity("Ticket").id, None).is_err());
}

#[test]
fn notices_other_programs() {
    let copy = Copy::new();
    assert_eq!(user_of(&copy.path()), None);
    std::fs::write(copy.dir.path().join("lock.mdb"), [0; 100]).unwrap();
    assert_eq!(user_of(&copy.path()), None);
    #[cfg(unix)]
    {
        use std::io::{BufRead, BufReader};
        let script = "import fcntl,sys\nf=open(sys.argv[1],'r+b')\nfcntl.lockf(f,fcntl.LOCK_SH,1)\nprint('ready',flush=True)\nsys.stdin.read()";
        let mut other = std::process::Command::new("python3")
            .args(["-c", script])
            .arg(copy.dir.path().join("lock.mdb"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(other.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
        let user = user_of(&copy.path()).unwrap();
        assert_eq!(user.pid, Some(other.id()));
        assert!(user.name.unwrap().to_lowercase().contains("python"));
        drop(other.stdin.take());
        other.wait().unwrap();
        assert_eq!(user_of(&copy.path()), None);
    }
}

#[test]
fn refuses_other_files() {
    let error = Library::load(Path::new("/nowhere/libobjectbox")).err().unwrap();
    assert!(error.message.starts_with("The library cannot be loaded"));
}
