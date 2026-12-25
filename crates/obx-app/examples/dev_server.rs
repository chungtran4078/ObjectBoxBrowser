//! Serves the app logic over HTTP, so that the interface can be developed in a browser:
//! `cargo run --release --example dev_server -- <data dir> [port]` next to `pnpm dev`.
//! Listens on this computer only.
use obx_app::App;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use tiny_http::{Header, Method, Response, Server, StatusCode};

/// Turns messages into a body that is sent while the request still runs.
struct Lines {
    receiver: Receiver<Vec<u8>>,
    rest: std::io::Cursor<Vec<u8>>,
}

impl Read for Lines {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let count = self.rest.read(buffer)?;
            if count > 0 {
                return Ok(count);
            }
            match self.receiver.recv() {
                Ok(next) => self.rest = std::io::Cursor::new(next),
                Err(_) => return Ok(0),
            }
        }
    }
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("usage: dev_server <data dir> [port]"));
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/objectbox");
    let library = obx_app::library_in(&library);
    let app = App::new(&dir.join("data"), &dir.join("cache"), &library).expect("start");
    let app = Arc::new(app);
    let port = std::env::args().nth(2).unwrap_or_else(|| "1421".to_owned());
    let address = format!("127.0.0.1:{port}");
    let server = Server::http(&address).expect("the port is free");
    println!("listening on http://{address}");
    let _ = std::io::stdout().flush();
    for mut request in server.incoming_requests() {
        // The page proxies its requests, so anything with another origin is not ours.
        let foreign = request.headers().iter().any(|h| {
            h.field.equiv("Origin") && !h.value.as_str().starts_with("http://localhost:1420")
        });
        if foreign || *request.method() != Method::Post {
            let _ = request.respond(Response::empty(403));
            continue;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            let mut body = String::new();
            if request.as_reader().read_to_string(&mut body).is_err() {
                return;
            }
            let (sender, receiver) = channel();
            let work = std::thread::spawn(move || {
                let send = |value: Value| {
                    let _ = sender.send(format!("{value}\n").into_bytes());
                };
                match app.call(&body, &|event| send(json!({ "event": event }))) {
                    Ok(text) => {
                        let _ = sender.send(format!("{{\"ok\":{text}}}\n").into_bytes());
                    }
                    Err(error) => send(json!({ "error": error })),
                }
            });
            let header = Header::from_bytes("Content-Type", "application/x-ndjson").unwrap();
            let body = Lines { receiver, rest: Default::default() };
            let response = Response::new(StatusCode(200), vec![header], body, None, None);
            let _ = request.respond(response.with_chunked_threshold(0));
            let _ = work.join();
        });
    }
}
