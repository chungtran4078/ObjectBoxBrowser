//! Sends the same requests as the interface.
#![allow(dead_code, reason = "each test file uses other parts")]
use obx_app::App;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Client {
    pub app: App,
    pub dir: tempfile::TempDir,
}

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(name)
}

pub fn expected(name: &str) -> Value {
    serde_json::from_slice(&fs::read(fixture(name)).unwrap()).unwrap()
}

impl Client {
    pub fn new() -> Client {
        Self::with_library(Path::new("/nowhere"))
    }

    /// `library` is the folder with the ObjectBox library that comes with the app.
    pub fn with_library(library: &Path) -> Client {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(&dir.path().join("data"), &dir.path().join("cache"), library).unwrap();
        Client { app, dir }
    }

    pub fn events(&self, request: Value) -> (Result<Value, Value>, Vec<Value>) {
        let events = Mutex::new(Vec::new());
        let result =
            self.app.call(&request.to_string(), &|event| events.lock().unwrap().push(event));
        let result = match result {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap()),
            Err(error) => Err(serde_json::to_value(error).unwrap()),
        };
        (result, events.into_inner().unwrap())
    }

    pub fn call(&self, request: Value) -> Value {
        self.events(request).0.unwrap()
    }

    pub fn fail(&self, request: Value) -> Value {
        self.events(request).0.unwrap_err()
    }

    /// Opens a copy of a fixture and returns the session and the path.
    pub fn open(&self, name: &str) -> (Value, PathBuf) {
        let path = self.dir.path().join(name);
        fs::copy(fixture(name), &path).unwrap();
        (self.call(json!({"cmd": "open", "path": path})), path)
    }

    pub fn grid(&self, session: &Value, entity: usize, filters: Value, sort: Value) -> Vec<Value> {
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

pub fn position(opened: &Value, entity: &str) -> usize {
    let entities = opened["entities"].as_array().unwrap();
    entities.iter().position(|e| e["name"] == entity).unwrap()
}
