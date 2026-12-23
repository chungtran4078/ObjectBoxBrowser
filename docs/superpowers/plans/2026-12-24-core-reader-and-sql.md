# Core Reader and SQL Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Two Rust crates that open an ObjectBox `data.mdb` file and answer read-only SQL queries on it, plus a small command line tool to use them.

**Architecture:** `obx-reader` reads LMDB pages through a memory map, takes the schema from the file itself and decodes single fields of FlatBuffers records. `obx-sql` exposes every entity as a SQLite virtual table on top of it, with lazily built lookup indexes for joins. Neither crate depends on Tauri.

**Tech Stack:** Rust 2024, `memmap2`, `rusqlite` 0.44 with bundled SQLite, `thiserror`. Python with the official `objectbox` package, only to generate test data.

**Spec:** [`docs/superpowers/specs/2026-12-24-objectbox-browser-design.md`](../specs/2026-12-24-objectbox-browser-design.md), sections 4, 5 and 11.

All code below was run before it was written down: the tests pass, and a real file with 151 entities and 16,625 values matched ObjectBox Admin without a difference.

## Global Constraints

- Git author is `Chung Tran <chungtran4078@gmail.com>`. It is already set in this repository.
- Code comments, commit messages and documents are in English.
- Never open a source database for writing. Never commit files from `data_test/`: they may contain customer data.
- Damaged input gives an error. It must not panic, hang or silently skip records.
- The ID property is not always called `id`. Use `Property::is_id` or SQLite's `rowid`.
- `obx-reader` and `obx-sql` must not depend on Tauri.
- Lookup indexes use at most 128 MB per open file. Each connection has a 32 MB page cache and sorts on disk.

## File Structure

| File | Responsibility |
|---|---|
| `tools/make_fixtures.py`, `fixtures/` | Small databases written by ObjectBox, with the expected rows as JSON |
| `crates/obx-reader/src/bytes.rs` | Bounds-checked reads |
| `crates/obx-reader/src/lmdb.rs` | LMDB pages and cursor |
| `crates/obx-reader/src/flat.rs` | FlatBuffers field access |
| `crates/obx-reader/src/schema.rs` | Entities and properties |
| `crates/obx-reader/src/records.rs` | Record keys and ID order |
| `crates/obx-reader/src/value.rs` | Field decoding |
| `crates/obx-sql/src/names.rs` | SQLite-safe names |
| `crates/obx-sql/src/index.rs` | Lookup indexes and their cache |
| `crates/obx-sql/src/table.rs` | The virtual table |
| `crates/obx-sql/src/lib.rs` | `SqlDatabase`, connections, read-only guard, cancellation |
| `crates/obx-sql/examples/obxq.rs` | Command line tool |
| `tools/make_large.py`, `tools/benchmark.py` | Speed and memory check |
| `tools/compare_admin.py` | Comparison with ObjectBox Admin |

---

### Task 1: Test databases

**Files:**
- Create: `tools/requirements.txt`, `tools/make_fixtures.py`, `rustfmt.toml`
- Modify: `.gitignore`
- Generated: `fixtures/types.mdb`, `fixtures/types.json`, `fixtures/shop.mdb`, `fixtures/shop.json`

**Interfaces:**
- Produces: `fixtures/<name>.json` as `{entity: [[value, ...], ...]}`, rows sorted by ID, values in property order. Vectors and bytes are arrays. `types` covers every type and IDs above 2^32. `shop` has 200 `Customer` and 3000 `Invoice` rows for joins, some with values on overflow pages. Both files contain the entities `Target`, `AllTypes`, `Customer`, `Invoice` and `Empty`, because they share one model.

- [ ] **Step 1: Write the generator**

Create `tools/requirements.txt`:

```text
objectbox==5.0.0
```

Create `tools/make_fixtures.py`:

```python
"""Generate the test databases in fixtures/ with the official ObjectBox library.

Each <name>.mdb gets a <name>.json with the expected rows, in property order.
"""

import json
import random
import shutil
import tempfile
from pathlib import Path

import numpy as np
import objectbox.model.properties as p
from objectbox import Entity, Store

OUT = Path(__file__).resolve().parent.parent / "fixtures"
WIDE_IDS = (1, 2, 2**31 + 5, 2**32 - 1, 2**32, 2**32 + 7, 2**40 + 1)


@Entity()
class Target:
    id = p.Id()
    name = p.String()


@Entity()
class AllTypes:
    id = p.Id(assignable=True)
    flag = p.Bool()
    i8 = p.Int8()
    i16 = p.Int16()
    i32 = p.Int32()
    i64 = p.Int64()
    f32 = p.Float32()
    f64 = p.Float64()
    day = p.Date(py_type=int)
    nano = p.DateNano(py_type=int)
    raw = p.Bytes()
    target_id = p.Relation(Target)
    text = p.String()
    flags = p.BoolVector()
    v16 = p.Int16Vector()
    v32 = p.Int32Vector()
    v64 = p.Int64Vector()
    vf = p.Float32Vector()
    vd = p.Float64Vector()


@Entity()
class Customer:
    id = p.Id()
    uuid = p.String()
    name = p.String()
    score = p.Float64()


@Entity()
class Invoice:
    id = p.Id()
    customer_uuid = p.String()
    qty = p.Int32()
    total = p.Float64()
    paid = p.Bool()
    created_at = p.Date(py_type=int)
    payload = p.String()


@Entity()
class Empty:
    id = p.Id()
    name = p.String()


def open_store(directory):
    # Without this, the library writes its model file next to this script.
    return Store(directory=directory, model_json_file=str(Path(directory) / "model.json"))


def save(name, store, directory, rows):
    store.close()
    shutil.copyfile(Path(directory) / "data.mdb", OUT / f"{name}.mdb")
    text = json.dumps(rows, ensure_ascii=False, separators=(",", ":"))
    (OUT / f"{name}.json").write_text(text, encoding="utf-8")


def make_types(directory):
    store = open_store(directory)
    target = store.box(Target).put(Target(name="target"))
    box, rows = store.box(AllTypes), []
    for i, oid in enumerate(WIDE_IDS):
        plain = dict(
            flag=i % 2 == 0, i8=-5, i16=-300, i32=-70000, i64=-(2**40) - i, f32=1.5, f64=2.25,
            day=1750000000123, nano=1750000000123456789, target_id=target,
            text="" if i == 1 else "Tiếng Việt ✓",
        )
        vectors = dict(
            flags=([True, False], np.bool_), v16=([-1, 2], np.int16), v32=([-3, 4], np.int32),
            v64=([-5, 2**40], np.int64), vf=([0.5, 1.5], np.float32), vd=([0.25], np.float64),
        )
        arrays = {k: np.array(v, dtype) for k, (v, dtype) in vectors.items()}
        box.put(AllTypes(id=oid, raw=b"\x00\x01\xff", **plain, **arrays))
        text = plain.pop("text")
        rows.append([oid, *list(plain.values())[:9], [0, 1, 255], target, text, *(v for v, _ in vectors.values())])
    # A record where everything optional is absent.
    box.put(AllTypes(id=3, **{k: None for k in ("text", "raw", "f64", "day", "vd")}))
    rows.append([3, False, 0, 0, 0, 0, 0.0, None, None, 0, None, 0, None, [], [], [], [], [], None])
    rows.sort()
    save("types", store, directory, {"Target": [[1, "target"]], "AllTypes": rows})


def make_shop(directory):
    rng = random.Random(7)
    store = open_store(directory)
    uuid = lambda: "%032x" % rng.getrandbits(128)
    customers = [
        [i + 1, uuid(), None if i % 10 == 9 else rng.choice(["An", "an", "Bình", "Chi"]), (i % 40) / 2]
        for i in range(200)
    ]
    store.box(Customer).put([Customer(uuid=u, name=n, score=s) for _, u, n, s in customers])
    invoices = []
    for i in range(3000):
        # Every 500th payload is long enough to need LMDB overflow pages.
        payload = json.dumps({"no": i, "pad": "x" * (9000 if i % 500 == 0 else 5)})
        owner = None if i % 13 == 0 else rng.choice(customers)[1]
        invoices.append([i + 1, owner, i % 9, (i % 1000) / 4, i % 3 == 0, 1750000000000 + i * 1000, payload])
    store.box(Invoice).put([
        Invoice(customer_uuid=c, qty=q, total=t, paid=b, created_at=d, payload=x)
        for _, c, q, t, b, d, x in invoices
    ])
    store.box(Empty)
    save("shop", store, directory, {"Customer": customers, "Invoice": invoices, "Empty": []})


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    for make in (make_types, make_shop):
        with tempfile.TemporaryDirectory() as directory:
            make(directory)
    print(*sorted(f"{f.name} {f.stat().st_size}" for f in OUT.iterdir()), sep="\n")
```

Create `rustfmt.toml`:

```toml
max_width = 100
use_small_heuristics = "Max"
```

Replace `.gitignore`:

```text
# macOS
.DS_Store

# Build output and local tools
/target/
/.venv/

# Local databases may contain real customer data
/data_test/
*.mdb
!/fixtures/*.mdb
```

- [ ] **Step 2: Generate the databases**

```bash
python3 -m venv .venv
.venv/bin/pip install -r tools/requirements.txt
.venv/bin/python tools/make_fixtures.py
```

Expected: four files are listed. `shop.mdb` has about 770 KB and `types.mdb` about 130 KB.

- [ ] **Step 3: Check that git sees the fixtures but no private data**

Run: `git status --short --untracked-files=all`
Expected: the files in `fixtures/` are listed, nothing from `data_test/` or `.venv/`.

- [ ] **Step 4: Commit**

```bash
git add .gitignore rustfmt.toml tools fixtures
git commit -m "test: add databases generated by ObjectBox" -m "Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>"
```

---

### Task 2: LMDB reader

**Files:**
- Create: `Cargo.toml`, `crates/obx-reader/Cargo.toml`, `crates/obx-reader/src/error.rs`, `crates/obx-reader/src/bytes.rs`, `crates/obx-reader/src/lmdb.rs`, `crates/obx-reader/src/lib.rs`
- Test: `crates/obx-reader/tests/lmdb.rs`

**Interfaces:**
- Consumes: `fixtures/shop.mdb`, `fixtures/types.mdb`
- Produces:
  - `enum Error { Io, NotADatabase, UnsupportedVersion(u32), Corrupt(&'static str) }` and `type Result<T>`
  - `lmdb::Env::open(&Path) -> Result<Env>`, `Env::txn_id(&self) -> u64`, `Env::cursor(&self) -> Cursor<'_>`
  - `Cursor::seek(&[u8])`, `seek_before(&[u8])`, `next()`, `prev()`, all `-> Result<()>`
  - `Cursor::key(&self) -> Result<Option<&[u8]>>`, `Cursor::value(&self) -> Result<&[u8]>`. Both borrow from the `Env`.

- [ ] **Step 1: Write the manifests and the failing test**

Create `Cargo.toml`:

```toml
[workspace]
resolver = "3"
members = ["crates/obx-reader"]

[workspace.package]
version = "0.1.0"
edition = "2024"
authors = ["Chung Tran <chungtran4078@gmail.com>"]
publish = false

# The tests decode a lot of data; a little optimization makes them several times faster.
[profile.dev]
opt-level = 1
```

Create `crates/obx-reader/Cargo.toml`:

```toml
[package]
name = "obx-reader"
version.workspace = true
edition.workspace = true
authors.workspace = true
publish.workspace = true

[dependencies]
memmap2 = "0.9.12"
serde = "1"
serde_json = "1.0.157"
thiserror = "2"

[dev-dependencies]
tempfile = "3"
```

Create `crates/obx-reader/tests/lmdb.rs`:

```rust
use obx_reader::{Error, lmdb::Env};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(name)
}

fn keys(env: &Env) -> Vec<Vec<u8>> {
    let mut cursor = env.cursor();
    cursor.seek(&[]).unwrap();
    let mut keys = Vec::new();
    while let Some(key) = cursor.key().unwrap() {
        keys.push(key.to_vec());
        cursor.next().unwrap();
    }
    keys
}

#[test]
fn walks_all_keys_in_order_and_back() {
    let env = Env::open(&fixture("shop.mdb")).unwrap();
    let keys = keys(&env);
    assert!(keys.len() > 3200);
    assert!(keys.is_sorted());
    assert!(env.txn_id() > 0);

    let mut cursor = env.cursor();
    cursor.seek_before(&[0xFF; 16]).unwrap();
    for key in keys.iter().rev() {
        assert_eq!(cursor.key().unwrap(), Some(&key[..]));
        cursor.prev().unwrap();
    }
    assert_eq!(cursor.key().unwrap(), None);
}

#[test]
fn seeks_to_every_key_and_its_neighbors() {
    let env = Env::open(&fixture("shop.mdb")).unwrap();
    let keys = keys(&env);
    let mut cursor = env.cursor();
    for (i, key) in keys.iter().enumerate() {
        cursor.seek(key).unwrap();
        assert_eq!(cursor.key().unwrap(), Some(&key[..]));
        cursor.seek(&[&key[..], &[0]].concat()).unwrap();
        assert_eq!(cursor.key().unwrap(), keys.get(i + 1).map(|k| &k[..]));
        cursor.seek_before(key).unwrap();
        assert_eq!(cursor.key().unwrap(), i.checked_sub(1).map(|i| &keys[i][..]));
    }
}

#[test]
fn rejects_other_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.mdb");
    let open = |content: &[u8]| {
        std::fs::write(&path, content).unwrap();
        Env::open(&path).err().unwrap()
    };
    assert!(matches!(open(b""), Error::NotADatabase));
    assert!(matches!(open(&[7; 20_000]), Error::NotADatabase));

    let mut newer = std::fs::read(fixture("types.mdb")).unwrap();
    newer[20] = 2;
    assert!(matches!(open(&newer), Error::UnsupportedVersion(2)));
}
```

- [ ] **Step 2: Run the test to see it fail**

Run: `cargo test -p obx-reader`
Expected: FAIL, the crate has no source file yet.

- [ ] **Step 3: Implement the reader**

Create `crates/obx-reader/src/error.rs`:

```rust
/// Everything that can go wrong while reading a database file.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("this is not an ObjectBox database")]
    NotADatabase,
    #[error("database version {0} is not supported")]
    UnsupportedVersion(u32),
    #[error("the database is damaged: {0}")]
    Corrupt(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;
```

Create `crates/obx-reader/src/bytes.rs`:

```rust
//! Bounds-checked little-endian reads. Corrupt offsets become errors, never panics.
use crate::{Error, Result};

pub(crate) fn array<const N: usize>(b: &[u8], at: usize) -> Result<[u8; N]> {
    at.checked_add(N)
        .and_then(|end| b.get(at..end))
        .and_then(|s| s.try_into().ok())
        .ok_or(Error::Corrupt("offset outside the data"))
}

pub(crate) fn slice(b: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    at.checked_add(len)
        .and_then(|end| b.get(at..end))
        .ok_or(Error::Corrupt("length outside the data"))
}

pub(crate) fn u16_at(b: &[u8], at: usize) -> Result<u16> {
    array(b, at).map(u16::from_le_bytes)
}

pub(crate) fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    array(b, at).map(u32::from_le_bytes)
}

pub(crate) fn u64_at(b: &[u8], at: usize) -> Result<u64> {
    array(b, at).map(u64::from_le_bytes)
}
```

Create `crates/obx-reader/src/lmdb.rs`:

```rust
//! Read-only access to LMDB files (data version 1) through a memory map.
use crate::bytes::{slice, u16_at, u32_at, u64_at};
use crate::{Error, Result};
use memmap2::Mmap;
use std::{fs::File, path::Path};

const MAGIC: u32 = 0xBEEF_C0DE;
const HEADER: usize = 16;
const NO_PAGE: u64 = u64::MAX;
const PAGE_BRANCH: u16 = 0x01;
const PAGE_LEAF: u16 = 0x02;
const PAGE_OVERFLOW: u16 = 0x04;
const NODE_OVERFLOW: u16 = 0x01;
const MAX_DEPTH: u16 = 32;

pub struct Env {
    map: Mmap,
    page_size: usize,
    root: u64,
    /// Levels of the tree. Going deeper means the file is damaged and may contain a cycle.
    depth: usize,
    txn_id: u64,
}

struct Node<'a> {
    low: u16,
    high: u16,
    flags: u16,
    key: &'a [u8],
    data_at: usize,
}

impl Env {
    pub fn open(path: &Path) -> Result<Env> {
        let file = File::open(path)?;
        if file.metadata()?.len() < 8192 {
            return Err(Error::NotADatabase);
        }
        // SAFETY: callers pass a private snapshot, so no other process truncates the file.
        let map = unsafe { Mmap::map(&file)? };
        if u32_at(&map, HEADER)? != MAGIC {
            return Err(Error::NotADatabase);
        }
        let version = u32_at(&map, HEADER + 4)?;
        if version != 1 {
            return Err(Error::UnsupportedVersion(version));
        }
        // LMDB keeps the page size in the otherwise unused pad field of the free-list database.
        let page_size = u32_at(&map, HEADER + 24)? as usize;
        if !page_size.is_power_of_two() || !(512..=65536).contains(&page_size) {
            return Err(Error::Corrupt("page size"));
        }
        let meta = |page: usize| -> Result<(u64, u64, u16)> {
            let at = page * page_size + HEADER;
            if u32_at(&map, at)? != MAGIC {
                return Err(Error::Corrupt("meta page"));
            }
            Ok((u64_at(&map, at + 128)?, u64_at(&map, at + 112)?, u16_at(&map, at + 78)?))
        };
        // Two meta pages alternate between commits; the newest valid one wins.
        let (txn_id, root, depth) =
            [meta(0), meta(1)].into_iter().flatten().max().ok_or(Error::Corrupt("meta page"))?;
        if depth > MAX_DEPTH {
            return Err(Error::Corrupt("tree depth"));
        }
        Ok(Env { map, page_size, root, depth: depth as usize, txn_id })
    }

    /// ID of the last committed transaction.
    pub fn txn_id(&self) -> u64 {
        self.txn_id
    }

    pub fn cursor(&self) -> Cursor<'_> {
        Cursor { env: self, stack: Vec::with_capacity(8) }
    }

    fn page_at(&self, number: u64) -> Result<usize> {
        usize::try_from(number)
            .ok()
            .and_then(|n| n.checked_mul(self.page_size))
            .ok_or(Error::Corrupt("page number"))
    }

    /// Returns the page, whether it is a leaf, and its number of nodes.
    fn page(&self, number: u64) -> Result<(&[u8], bool, usize)> {
        let page = slice(&self.map, self.page_at(number)?, self.page_size)?;
        let (flags, lower) = (u16_at(page, 10)?, u16_at(page, 12)? as usize);
        let nodes = lower.saturating_sub(HEADER) / 2;
        if flags & (PAGE_BRANCH | PAGE_LEAF) == 0 || lower > self.page_size || nodes == 0 {
            return Err(Error::Corrupt("page header"));
        }
        Ok((page, flags & PAGE_LEAF != 0, nodes))
    }
}

fn node(page: &[u8], index: usize) -> Result<Node<'_>> {
    let at = u16_at(page, HEADER + 2 * index)? as usize;
    let key_len = u16_at(page, at + 6)? as usize;
    Ok(Node {
        low: u16_at(page, at)?,
        high: u16_at(page, at + 2)?,
        flags: u16_at(page, at + 4)?,
        key: slice(page, at + 8, key_len)?,
        data_at: at + 8 + key_len,
    })
}

impl Node<'_> {
    fn child(&self) -> u64 {
        self.low as u64 | (self.high as u64) << 16 | (self.flags as u64) << 32
    }

    fn data_len(&self) -> usize {
        self.low as usize | (self.high as usize) << 16
    }
}

/// Position in the key order. An empty stack means "no entry".
pub struct Cursor<'a> {
    env: &'a Env,
    stack: Vec<(u64, usize)>,
}

impl<'a> Cursor<'a> {
    fn push(&mut self, page: u64, index: usize) -> Result<()> {
        if self.stack.len() >= self.env.depth {
            return Err(Error::Corrupt("tree depth"));
        }
        self.stack.push((page, index));
        Ok(())
    }

    /// Go down to the first or last entry below `page`.
    fn descend(&mut self, mut number: u64, last: bool) -> Result<()> {
        loop {
            let (page, leaf, nodes) = self.env.page(number)?;
            let index = if last { nodes - 1 } else { 0 };
            self.push(number, index)?;
            if leaf {
                return Ok(());
            }
            number = node(page, index)?.child();
        }
    }

    /// Move to the first entry with a key >= `key`.
    pub fn seek(&mut self, key: &[u8]) -> Result<()> {
        self.stack.clear();
        if self.env.root == NO_PAGE {
            return Ok(());
        }
        let mut number = self.env.root;
        loop {
            let (page, leaf, nodes) = self.env.page(number)?;
            // The first key of a branch page is implicit and lower than every other key.
            let (mut low, mut high) = (usize::from(!leaf), nodes);
            while low < high {
                let middle = (low + high) / 2;
                let found = node(page, middle)?.key;
                if found < key || (!leaf && found == key) {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            if !leaf {
                self.push(number, low - 1)?;
                number = node(page, low - 1)?.child();
            } else if low < nodes {
                return self.push(number, low);
            } else {
                self.push(number, nodes - 1)?;
                return self.next();
            }
        }
    }

    /// Move to the last entry with a key < `key`.
    pub fn seek_before(&mut self, key: &[u8]) -> Result<()> {
        self.seek(key)?;
        if !self.stack.is_empty() {
            self.prev()
        } else if self.env.root == NO_PAGE {
            Ok(())
        } else {
            self.descend(self.env.root, true)
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<()> {
        self.step(true)
    }

    pub fn prev(&mut self) -> Result<()> {
        self.step(false)
    }

    fn step(&mut self, forward: bool) -> Result<()> {
        while let Some((number, index)) = self.stack.pop() {
            let (page, leaf, nodes) = self.env.page(number)?;
            let target =
                if forward { Some(index + 1).filter(|i| *i < nodes) } else { index.checked_sub(1) };
            if let Some(index) = target {
                self.push(number, index)?;
                if leaf {
                    return Ok(());
                }
                return self.descend(node(page, index)?.child(), !forward);
            }
        }
        Ok(())
    }

    pub fn key(&self) -> Result<Option<&'a [u8]>> {
        let Some(&(number, index)) = self.stack.last() else {
            return Ok(None);
        };
        let env: &'a Env = self.env;
        Ok(Some(node(env.page(number)?.0, index)?.key))
    }

    /// The value at the cursor. Large values stay on disk until their bytes are read.
    pub fn value(&self) -> Result<&'a [u8]> {
        let env: &'a Env = self.env;
        let &(number, index) = self.stack.last().ok_or(Error::Corrupt("no entry"))?;
        let (page, _, _) = env.page(number)?;
        let node = node(page, index)?;
        if node.flags & NODE_OVERFLOW == 0 {
            return slice(page, node.data_at, node.data_len());
        }
        let at = env.page_at(u64_at(page, node.data_at)?)?;
        if u16_at(slice(&env.map, at, HEADER)?, 10)? & PAGE_OVERFLOW == 0 {
            return Err(Error::Corrupt("overflow page"));
        }
        slice(&env.map, at + HEADER, node.data_len())
    }
}
```

Create `crates/obx-reader/src/lib.rs`:

```rust
//! Reads ObjectBox database files without the ObjectBox library.
mod bytes;
mod error;
pub mod lmdb;

pub use error::{Error, Result};
```

- [ ] **Step 4: Run the test to see it pass**

Run: `cargo test -p obx-reader`
Expected: PASS, 3 tests in `lmdb.rs`.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock crates
git commit -m "feat: read LMDB files" -m "Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>"
```

---

### Task 3: Schema

**Files:**
- Create: `crates/obx-reader/src/flat.rs`, `crates/obx-reader/src/schema.rs`
- Modify: `crates/obx-reader/src/lib.rs`
- Test: `crates/obx-reader/tests/schema.rs`

**Interfaces:**
- Consumes: `lmdb::Env`, `Cursor` from Task 2
- Produces:
  - `Database::open(impl AsRef<Path>) -> Result<Database>`, `Database::entities(&self) -> &[Entity]`
  - `struct Entity { id: u32, name: String, properties: Vec<Property> }`
  - `struct Property { name: String, kind: PropertyType, flags: u32, slot: usize }` with `is_id()` and `is_unsigned()`
  - crate-internal `flat::Table` with `root`, `scalar::<N>(slot)`, `bytes(slot, width)`, `strings(slot)`, `tables(slot)`

- [ ] **Step 1: Write the failing test**

Create `crates/obx-reader/tests/schema.rs`:

```rust
use obx_reader::{Database, PropertyType};
use std::path::PathBuf;

fn open(name: &str) -> Database {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    Database::open(dir.join(name)).unwrap()
}

#[test]
fn reads_entities_and_properties() {
    let db = open("types.mdb");
    let names: Vec<_> = db.entities().iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Target", "AllTypes", "Customer", "Invoice", "Empty"]);

    use PropertyType::*;
    let all = &db.entities()[1];
    let kinds: Vec<_> = all.properties.iter().map(|p| p.kind).collect();
    let expected = [
        Long,
        Bool,
        Byte,
        Short,
        Int,
        Long,
        Float,
        Double,
        Date,
        DateNano,
        ByteVector,
        Relation,
        String,
        BoolVector,
        ShortVector,
        IntVector,
        LongVector,
        FloatVector,
        DoubleVector,
    ];
    assert_eq!(kinds, expected);
    let ids: Vec<_> = all.properties.iter().filter(|p| p.is_id()).map(|p| &p.name[..]).collect();
    assert_eq!(ids, ["id"]);
}
```

- [ ] **Step 2: Run the test to see it fail**

Run: `cargo test -p obx-reader --test schema`
Expected: FAIL, `Database` and `PropertyType` do not exist.

- [ ] **Step 3: Implement the schema**

Create `crates/obx-reader/src/flat.rs`:

```rust
//! Reads single fields of FlatBuffers tables without decoding the rest.
use crate::Result;
use crate::bytes::{array, slice, u16_at, u32_at};
use crate::error::Error;

#[derive(Clone, Copy)]
pub(crate) struct Table<'a> {
    data: &'a [u8],
    at: usize,
    vtable: usize,
    vtable_len: usize,
}

impl<'a> Table<'a> {
    pub fn root(data: &'a [u8]) -> Result<Self> {
        Self::new(data, u32_at(data, 0)? as usize)
    }

    fn new(data: &'a [u8], at: usize) -> Result<Self> {
        let back = i32::from_le_bytes(array(data, at)?) as i64;
        let vtable =
            usize::try_from(at as i64 - back).map_err(|_| Error::Corrupt("record table"))?;
        let vtable_len = u16_at(data, vtable)? as usize;
        Ok(Table { data, at, vtable, vtable_len })
    }

    /// Position of the field at vtable offset `slot`, or None when it is absent.
    fn field(&self, slot: usize) -> Result<Option<usize>> {
        if slot + 2 > self.vtable_len {
            return Ok(None);
        }
        let offset = u16_at(self.data, self.vtable + slot)? as usize;
        Ok((offset != 0).then_some(self.at + offset))
    }

    pub fn scalar<const N: usize>(&self, slot: usize) -> Result<Option<[u8; N]>> {
        self.field(slot)?.map(|at| array(self.data, at)).transpose()
    }

    /// Start of the elements and their count.
    fn vector(&self, slot: usize) -> Result<Option<(usize, usize)>> {
        let Some(field) = self.field(slot)? else {
            return Ok(None);
        };
        let at = field + u32_at(self.data, field)? as usize;
        Ok(Some((at + 4, u32_at(self.data, at)? as usize)))
    }

    /// Raw bytes of a vector whose elements are `width` bytes wide.
    pub fn bytes(&self, slot: usize, width: usize) -> Result<Option<&'a [u8]>> {
        let Some((at, count)) = self.vector(slot)? else {
            return Ok(None);
        };
        slice(self.data, at, count.saturating_mul(width)).map(Some)
    }

    fn offsets(&self, slot: usize) -> Result<Option<Vec<usize>>> {
        let (Some((at, _)), Some(raw)) = (self.vector(slot)?, self.bytes(slot, 4)?) else {
            return Ok(None);
        };
        let offset = |(i, _)| Ok(at + i * 4 + u32_at(raw, i * 4)? as usize);
        raw.chunks_exact(4).enumerate().map(offset).collect::<Result<_>>().map(Some)
    }

    pub fn strings(&self, slot: usize) -> Result<Option<Vec<&'a [u8]>>> {
        let Some(offsets) = self.offsets(slot)? else {
            return Ok(None);
        };
        let text = |at| slice(self.data, at + 4, u32_at(self.data, at)? as usize);
        offsets.into_iter().map(text).collect::<Result<_>>().map(Some)
    }

    pub fn tables(&self, slot: usize) -> Result<Vec<Table<'a>>> {
        let offsets = self.offsets(slot)?.unwrap_or_default();
        offsets.into_iter().map(|at| Table::new(self.data, at)).collect()
    }
}
```

Create `crates/obx-reader/src/schema.rs`:

```rust
//! Entity definitions that ObjectBox stores inside every database.
use crate::flat::Table;
use crate::lmdb::Env;
use crate::{Error, Result};

const FLAG_ID: u32 = 1;
const FLAG_UNSIGNED: u32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyType {
    Bool,
    Byte,
    Short,
    Char,
    Int,
    Long,
    Float,
    Double,
    String,
    Date,
    Relation,
    DateNano,
    Flex,
    BoolVector,
    ByteVector,
    ShortVector,
    CharVector,
    IntVector,
    LongVector,
    FloatVector,
    DoubleVector,
    StringVector,
    DateVector,
    DateNanoVector,
    Unknown(u16),
}

impl PropertyType {
    fn from_code(code: u16) -> Self {
        use PropertyType::*;
        match code {
            1 => Bool,
            2 => Byte,
            3 => Short,
            4 => Char,
            5 => Int,
            6 => Long,
            7 => Float,
            8 => Double,
            9 => String,
            10 => Date,
            11 => Relation,
            12 => DateNano,
            13 => Flex,
            22 => BoolVector,
            23 => ByteVector,
            24 => ShortVector,
            25 => CharVector,
            26 => IntVector,
            27 => LongVector,
            28 => FloatVector,
            29 => DoubleVector,
            30 => StringVector,
            31 => DateVector,
            32 => DateNanoVector,
            other => Unknown(other),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Property {
    pub name: String,
    pub kind: PropertyType,
    pub flags: u32,
    /// Offset of the field in the FlatBuffers vtable of a record.
    pub slot: usize,
}

impl Property {
    pub fn is_id(&self) -> bool {
        self.flags & FLAG_ID != 0
    }

    pub fn is_unsigned(&self) -> bool {
        self.flags & FLAG_UNSIGNED != 0
    }
}

#[derive(Clone, Debug)]
pub struct Entity {
    pub id: u32,
    pub name: String,
    pub properties: Vec<Property>,
}

/// Vtable offset of the n-th field of a FlatBuffers table.
const fn slot(field: usize) -> usize {
    4 + 2 * field
}

/// Entities live under the keys 0x00000000 | n. Entry 0 holds store metadata and is skipped.
pub(crate) fn read(env: &Env) -> Result<Vec<Entity>> {
    let mut cursor = env.cursor();
    cursor.seek(&1u64.to_be_bytes())?;
    let mut entities = Vec::new();
    while let Some(key) = cursor.key()? {
        if key.len() != 8 || !key.starts_with(&[0; 4]) {
            break;
        }
        entities.push(entity(Table::root(cursor.value()?)?)?);
        cursor.next()?;
    }
    if entities.is_empty() {
        return Err(Error::NotADatabase);
    }
    Ok(entities)
}

fn entity(table: Table) -> Result<Entity> {
    let id = table.scalar(slot(1))?.map(u32::from_le_bytes);
    Ok(Entity {
        // Entity IDs share 32 bits with a 3-bit key prefix and a 2-bit width tag.
        id: id.filter(|id| (1..1 << 24).contains(id)).ok_or(Error::Corrupt("entity ID"))?,
        name: text(&table, slot(3))?,
        properties: table.tables(slot(4))?.into_iter().map(property).collect::<Result<_>>()?,
    })
}

fn property(table: Table) -> Result<Property> {
    let position = table.scalar(slot(8))?.map(u16::from_le_bytes);
    Ok(Property {
        name: text(&table, slot(6))?,
        kind: PropertyType::from_code(table.scalar(slot(7))?.map_or(0, u16::from_le_bytes)),
        slot: position.ok_or(Error::Corrupt("property position"))? as usize,
        flags: table.scalar(slot(9))?.map_or(0, u32::from_le_bytes),
    })
}

fn text(table: &Table, slot: usize) -> Result<String> {
    let raw = table.bytes(slot, 1)?.ok_or(Error::Corrupt("missing name"))?;
    Ok(String::from_utf8_lossy(raw).into_owned())
}
```

Replace `crates/obx-reader/src/lib.rs`:

```rust
//! Reads ObjectBox database files without the ObjectBox library.
mod bytes;
mod error;
mod flat;
pub mod lmdb;
mod schema;

pub use error::{Error, Result};
pub use schema::{Entity, Property, PropertyType};

use std::path::Path;

pub struct Database {
    entities: Vec<Entity>,
}

impl Database {
    /// Opens a private copy of a `data.mdb` file. The file must not change while it is open.
    pub fn open(path: impl AsRef<Path>) -> Result<Database> {
        let env = lmdb::Env::open(path.as_ref())?;
        Ok(Database { entities: schema::read(&env)? })
    }

    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }
}
```

- [ ] **Step 4: Run the test to see it pass**

Run: `cargo test -p obx-reader`
Expected: PASS. A warning that `strings` is never used is fine: Task 4 uses it.

- [ ] **Step 5: Commit**

```bash
git add crates
git commit -m "feat: read the schema stored in the database" -m "Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>"
```

---

### Task 4: Records and values

**Files:**
- Create: `crates/obx-reader/src/records.rs`, `crates/obx-reader/src/value.rs`
- Modify: `crates/obx-reader/src/lib.rs`
- Test: `crates/obx-reader/tests/records.rs`, `crates/obx-reader/tests/damaged.rs`

**Interfaces:**
- Consumes: `Database`, `Entity`, `Property`, `flat::Table` from Task 3
- Produces:
  - `Database::records(&self, &Entity) -> Records<'_>`, `Database::count(&self, &Entity) -> Result<u64>`
  - `Records::seek(i64)`: first ID >= the given one. `Records::seek_back(i64)`: last ID <= the given one. `next()`, `prev()`.
  - `Records::id(&self) -> Result<Option<i64>>`: None past the end. `Records::data(&self) -> Result<&[u8]>`.
  - `decode(&Property, &[u8]) -> Result<Value<'_>>`
  - `enum Value<'a> { Null, Int(i64), Real(f64), Text(&'a [u8]), Blob(&'a [u8]), Json(String) }`

IDs from 2^32 up use a longer key. A reader that only knows the short form loses those records without an error, so the tests cover both forms.

- [ ] **Step 1: Write the failing tests**

Create `crates/obx-reader/tests/records.rs`:

```rust
use obx_reader::{Database, Entity, Value, decode};
use serde_json::{Value as Json, json};
use std::path::PathBuf;

const WIDE_IDS: [i64; 8] = [1, 2, 3, 2147483653, 4294967295, 4294967296, 4294967303, 1099511627777];

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(name)
}

fn entity<'a>(db: &'a Database, name: &str) -> &'a Entity {
    db.entities().iter().find(|e| e.name == name).unwrap()
}

/// Decoded values in the shape the fixture generator writes.
fn to_json(value: Value, expected: &Json) -> Json {
    match value {
        Value::Null => Json::Null,
        Value::Int(i) if expected.is_boolean() => json!(i == 1),
        Value::Int(i) => json!(i),
        Value::Real(f) => json!(f),
        Value::Text(b) => json!(std::str::from_utf8(b).unwrap()),
        Value::Blob(b) => json!(b),
        Value::Json(s) => serde_json::from_str(&s).unwrap(),
    }
}

#[test]
fn decodes_every_value_written_by_objectbox() {
    for name in ["types", "shop"] {
        let db = Database::open(fixture(&format!("{name}.mdb"))).unwrap();
        let text = std::fs::read_to_string(fixture(&format!("{name}.json"))).unwrap();
        let expected: serde_json::Map<String, Json> = serde_json::from_str(&text).unwrap();
        for (entity_name, rows) in &expected {
            let entity = entity(&db, entity_name);
            let mut records = db.records(entity);
            records.seek(0).unwrap();
            for row in rows.as_array().unwrap() {
                assert_eq!(records.id().unwrap(), row[0].as_i64());
                for (i, property) in entity.properties.iter().enumerate() {
                    let value = decode(property, records.data().unwrap()).unwrap();
                    assert_eq!(to_json(value, &row[i]), row[i], "{entity_name}.{}", property.name);
                }
                records.next().unwrap();
            }
            assert_eq!(records.id().unwrap(), None);
        }
    }
}

#[test]
fn unsigned_flag_changes_the_sign() {
    let db = Database::open(fixture("types.mdb")).unwrap();
    let all = entity(&db, "AllTypes");
    let mut records = db.records(all);
    records.seek(1).unwrap();
    let mut property = all.properties.iter().find(|p| p.name == "i32").unwrap().clone();
    assert_eq!(decode(&property, records.data().unwrap()).unwrap(), Value::Int(-70000));
    property.flags |= 8192;
    let unsigned = decode(&property, records.data().unwrap()).unwrap();
    assert_eq!(unsigned, Value::Int(4294897296));
}

#[test]
fn seeks_across_narrow_and_wide_ids() {
    let db = Database::open(fixture("types.mdb")).unwrap();
    let mut records = db.records(entity(&db, "AllTypes"));
    for probe in WIDE_IDS.iter().flat_map(|id| [id - 1, *id, id + 1]).chain([0, i64::MAX]) {
        records.seek(probe).unwrap();
        let after = WIDE_IDS.iter().copied().find(|id| *id >= probe);
        assert_eq!(records.id().unwrap(), after, "seek({probe})");
        records.seek_back(probe).unwrap();
        let before = WIDE_IDS.iter().rev().copied().find(|id| *id <= probe);
        assert_eq!(records.id().unwrap(), before, "seek_back({probe})");
    }
}

#[test]
fn counts_records() {
    let db = Database::open(fixture("shop.mdb")).unwrap();
    let counts: Vec<_> = db.entities().iter().map(|e| db.count(e).unwrap()).collect();
    assert_eq!(counts, [0, 0, 200, 3000, 0]);
}
```

Create `crates/obx-reader/tests/damaged.rs`:

```rust
//! Damaged files must give errors: no panic, no endless loop.
use obx_reader::{Database, Result, decode};
use std::path::{Path, PathBuf};

/// Small deterministic generator, so a failure can be repeated from its seed.
struct Rng(u64);

impl Rng {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

/// Returns false if the walk did not end within a generous number of steps.
fn read_everything(path: &Path) -> Result<bool> {
    let db = Database::open(path)?;
    for entity in db.entities() {
        let mut records = db.records(entity);
        // One damaged entity must not stop the others from being read.
        if records.seek(0).is_err() {
            continue;
        }
        let mut steps = 0;
        while let Ok(Some(_)) = records.id() {
            if let Ok(data) = records.data() {
                for property in &entity.properties {
                    let _ = decode(property, data);
                }
            }
            steps += 1;
            if steps > 1_000_000 {
                return Ok(false);
            }
            if records.next().is_err() {
                break;
            }
        }
    }
    Ok(true)
}

#[test]
fn survives_damaged_files() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("damaged.mdb");
    let (mut opened, mut rejected) = (0, 0);
    for (name, rounds) in [("types.mdb", 400), ("shop.mdb", 100)] {
        let original = std::fs::read(fixtures.join(name)).unwrap();
        for seed in 1..=rounds {
            let mut rng = Rng(u64::wrapping_mul(seed, 0x9E37_79B9_7F4A_7C15));
            let mut data = original.clone();
            if seed % 5 == 0 {
                data.truncate(rng.below(original.len()));
            }
            for _ in 0..[1, 20, 500][seed as usize % 3] {
                if !data.is_empty() {
                    let at = rng.below(data.len());
                    data[at] = rng.below(256) as u8;
                }
            }
            std::fs::write(&path, &data).unwrap();
            match read_everything(&path) {
                Ok(finished) => {
                    assert!(finished, "endless walk in {name}, seed {seed}");
                    opened += 1;
                }
                Err(_) => rejected += 1,
            }
        }
    }
    assert!(opened > 50 && rejected > 50, "opened {opened}, rejected {rejected}");
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -p obx-reader`
Expected: FAIL, `Value`, `decode` and `records` do not exist.

- [ ] **Step 3: Implement records and values**

Create `crates/obx-reader/src/records.rs`:

```rust
//! Walks the records of one entity in ID order.
use crate::lmdb::Cursor;
use crate::{Error, Result};

/// The two low bits of the key prefix give the ID width: 0 = 4 bytes, 1 = 8 bytes.
const WIDE: u32 = 1;

fn prefix(entity: u32) -> u32 {
    0x1800_0000 | entity << 2
}

fn key(entity: u32, id: i64) -> Vec<u8> {
    let id = id.max(0) as u64;
    match u32::try_from(id) {
        Ok(id) => [prefix(entity).to_be_bytes(), id.to_be_bytes()].concat(),
        Err(_) => {
            let mut key = (prefix(entity) | WIDE).to_be_bytes().to_vec();
            key.extend(id.to_be_bytes());
            key
        }
    }
}

pub struct Records<'a> {
    cursor: Cursor<'a>,
    entity: u32,
}

impl<'a> Records<'a> {
    pub(crate) fn new(cursor: Cursor<'a>, entity: u32) -> Self {
        Records { cursor, entity }
    }

    /// Move to the first record with an ID >= `id`.
    pub fn seek(&mut self, id: i64) -> Result<()> {
        self.cursor.seek(&key(self.entity, id))
    }

    /// Move to the last record with an ID <= `id`.
    pub fn seek_back(&mut self, id: i64) -> Result<()> {
        match id.checked_add(1) {
            Some(next) => self.cursor.seek_before(&key(self.entity, next)),
            None => self.cursor.seek_before(&prefix(self.entity + 1).to_be_bytes()),
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<()> {
        self.cursor.next()
    }

    pub fn prev(&mut self) -> Result<()> {
        self.cursor.prev()
    }

    /// ID of the current record, or None outside this entity's records.
    pub fn id(&self) -> Result<Option<i64>> {
        let Some(key) = self.cursor.key()? else {
            return Ok(None);
        };
        let Some((head, id)) = key.split_first_chunk::<4>() else {
            return Ok(None);
        };
        let head = u32::from_be_bytes(*head);
        if head & !3 != prefix(self.entity) {
            return Ok(None);
        }
        // An unknown layout must fail: skipping it would silently hide records.
        let unknown = Error::Corrupt("unknown record key");
        match (head & 3, id.len()) {
            (0, 4) => Ok(Some(u32::from_be_bytes(id.try_into().expect("4 bytes")) as i64)),
            (WIDE, 8) => {
                let id = u64::from_be_bytes(id.try_into().expect("8 bytes"));
                i64::try_from(id).map(Some).map_err(|_| unknown)
            }
            _ => Err(unknown),
        }
    }

    pub fn data(&self) -> Result<&'a [u8]> {
        self.cursor.value()
    }
}
```

Create `crates/obx-reader/src/value.rs`:

```rust
//! Converts one property of a record into a plain value.
use crate::Result;
use crate::flat::Table;
use crate::schema::{Property, PropertyType};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq)]
pub enum Value<'a> {
    Null,
    Int(i64),
    Real(f64),
    /// Normally UTF-8, but the bytes are passed on as stored.
    Text(&'a [u8]),
    Blob(&'a [u8]),
    /// Vectors and lists, as JSON text.
    Json(String),
}

pub fn decode<'a>(property: &Property, record: &'a [u8]) -> Result<Value<'a>> {
    use PropertyType::*;
    let table = Table::root(record)?;
    let slot = property.slot;

    macro_rules! int {
        ($signed:ty, $unsigned:ty) => {
            table.scalar(slot)?.map(|b| {
                Value::Int(if property.is_unsigned() {
                    <$unsigned>::from_le_bytes(b) as i64
                } else {
                    <$signed>::from_le_bytes(b) as i64
                })
            })
        };
    }
    macro_rules! list {
        ($item:ty) => {{
            const WIDTH: usize = size_of::<$item>();
            let item = |b: &[u8]| <$item>::from_le_bytes(b.try_into().expect("exact chunk"));
            let raw = table.bytes(slot, WIDTH)?;
            raw.map(|b| json(&b.chunks_exact(WIDTH).map(item).collect::<Vec<_>>()))
        }};
    }

    let value = match property.kind {
        Bool => table.scalar::<1>(slot)?.map(|b| Value::Int((b[0] != 0) as i64)),
        Byte => int!(i8, u8),
        Short => int!(i16, u16),
        Char => int!(u16, u16),
        Int => int!(i32, u32),
        Long | Date | DateNano | Relation => int!(i64, u64),
        Float => table.scalar(slot)?.map(|b| Value::Real(f32::from_le_bytes(b) as f64)),
        Double => table.scalar(slot)?.map(|b| Value::Real(f64::from_le_bytes(b))),
        String => table.bytes(slot, 1)?.map(Value::Text),
        BoolVector => {
            let raw = table.bytes(slot, 1)?;
            raw.map(|b| json(&b.iter().map(|x| *x != 0).collect::<Vec<_>>()))
        }
        ShortVector => list!(i16),
        CharVector => list!(u16),
        IntVector => list!(i32),
        LongVector | DateVector | DateNanoVector => list!(i64),
        FloatVector => list!(f32),
        DoubleVector => list!(f64),
        StringVector => table.strings(slot)?.map(|items| {
            let texts = items.iter().map(|b| std::string::String::from_utf8_lossy(b));
            json(&texts.collect::<Vec<_>>())
        }),
        ByteVector | Flex => table.bytes(slot, 1)?.map(Value::Blob),
        // The layout of future types is unknown, so their content is not guessed.
        Unknown(_) => None,
    };
    Ok(value.unwrap_or(Value::Null))
}

fn json<T: Serialize>(items: &[T]) -> Value<'static> {
    Value::Json(serde_json::to_string(items).expect("plain values serialize"))
}
```

Replace `crates/obx-reader/src/lib.rs`:

```rust
//! Reads ObjectBox database files without the ObjectBox library.
mod bytes;
mod error;
mod flat;
pub mod lmdb;
mod records;
mod schema;
mod value;

pub use error::{Error, Result};
pub use records::Records;
pub use schema::{Entity, Property, PropertyType};
pub use value::{Value, decode};

use std::path::Path;

pub struct Database {
    env: lmdb::Env,
    entities: Vec<Entity>,
}

impl Database {
    /// Opens a private copy of a `data.mdb` file. The file must not change while it is open.
    pub fn open(path: impl AsRef<Path>) -> Result<Database> {
        let env = lmdb::Env::open(path.as_ref())?;
        let entities = schema::read(&env)?;
        Ok(Database { env, entities })
    }

    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    pub fn records(&self, entity: &Entity) -> Records<'_> {
        Records::new(self.env.cursor(), entity.id)
    }

    /// Counts records by walking their keys. Record contents are not read.
    pub fn count(&self, entity: &Entity) -> Result<u64> {
        let mut records = self.records(entity);
        records.seek(0)?;
        let mut count = 0;
        while records.id()?.is_some() {
            count += 1;
            records.next()?;
        }
        Ok(count)
    }
}
```

- [ ] **Step 4: Run all checks**

Run: `cargo test -p obx-reader && cargo clippy -p obx-reader --all-targets -- -D warnings && cargo fmt --check`
Expected: PASS, 9 tests, no warnings.

- [ ] **Step 5: Commit**

```bash
git add crates
git commit -m "feat: read and decode records" -m "Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>"
```

---

### Task 5: Names and lookup indexes

**Files:**
- Create: `crates/obx-sql/Cargo.toml`, `crates/obx-sql/src/names.rs`, `crates/obx-sql/src/index.rs`, `crates/obx-sql/src/lib.rs`
- Modify: `Cargo.toml`
- Test: unit tests inside `names.rs` and `index.rs`

**Interfaces:**
- Consumes: `obx_reader::Value` from Task 4
- Produces, all crate-internal:
  - `names::unique(names) -> Vec<String>`, `names::quote(&str) -> String`
  - `type Index = Vec<(u64, i64)>`, sorted pairs of value hash and object ID
  - `index::hash(&Value) -> Option<u64>`: None for values that cannot be looked up
  - `Cache::new(budget_bytes)`, `Cache::get((entity, property), build) -> Result<Option<Arc<Index>>, E>`: None if the index is too big

- [ ] **Step 1: Add the crate with its unit tests**

Replace `Cargo.toml`:

```toml
[workspace]
resolver = "3"
members = ["crates/obx-reader", "crates/obx-sql"]

[workspace.package]
version = "0.1.0"
edition = "2024"
authors = ["Chung Tran <chungtran4078@gmail.com>"]
publish = false

# The tests decode a lot of data; a little optimization makes them several times faster.
[profile.dev]
opt-level = 1
```

Create `crates/obx-sql/Cargo.toml`:

```toml
[package]
name = "obx-sql"
version.workspace = true
edition.workspace = true
authors.workspace = true
publish.workspace = true

[dependencies]
obx-reader = { path = "../obx-reader" }
rusqlite = { version = "0.44.0", features = ["bundled", "hooks", "vtab"] }
thiserror = "2"

[dev-dependencies]
tempfile = "3"
```

Create `crates/obx-sql/src/lib.rs`:

```rust
//! Runs read-only SQL on ObjectBox database files.
mod index;
mod names;
```

Create `crates/obx-sql/src/names.rs`:

```rust
//! SQLite names ignore case, ObjectBox names do not.
use std::collections::HashSet;

/// Makes names usable as SQLite identifiers in one namespace. Later duplicates get a suffix.
pub(crate) fn unique<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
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

pub(crate) fn quote(name: &str) -> String {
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
```

Create `crates/obx-sql/src/index.rs`:

```rust
//! Lookup indexes for joins. SQLite builds automatic indexes for its own tables only.
use obx_reader::Value;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

/// Sorted (value hash, object ID) pairs. SQLite checks every match again, so hash collisions
/// only cost time.
pub(crate) type Index = Vec<(u64, i64)>;
/// (entity position, property position)
pub(crate) type Key = (usize, usize);

const ENTRY_BYTES: usize = size_of::<(u64, i64)>();

/// Integers and floats that SQLite treats as equal must get the same hash.
pub(crate) fn hash(value: &Value) -> Option<u64> {
    let mut hasher = DefaultHasher::new();
    match value {
        Value::Int(i) => (0u8, (*i as f64 + 0.0).to_bits()).hash(&mut hasher),
        Value::Real(f) => (0u8, (f + 0.0).to_bits()).hash(&mut hasher),
        Value::Text(t) => (1u8, t).hash(&mut hasher),
        _ => return None,
    }
    Some(hasher.finish())
}

#[derive(Clone)]
enum Entry {
    Ready(Arc<Index>),
    /// Remembered, so that a join does not try to build the index for every row.
    TooBig,
}

#[derive(Default)]
struct State {
    entries: HashMap<Key, (Entry, u64)>,
    building: HashMap<Key, Arc<Mutex<()>>>,
    clock: u64,
    bytes: usize,
}

/// Indexes shared by all connections of an open file, limited to a total size.
pub(crate) struct Cache {
    budget: usize,
    state: Mutex<State>,
}

impl Cache {
    pub fn new(budget: usize) -> Self {
        Cache { budget, state: Mutex::default() }
    }

    fn find(&self, key: Key) -> Option<Entry> {
        let mut state = self.state.lock().unwrap();
        state.clock += 1;
        let now = state.clock;
        let (entry, used) = state.entries.get_mut(&key)?;
        *used = now;
        Some(entry.clone())
    }

    /// Returns the index, or None if it cannot fit the budget. `build` gets the maximum number of
    /// entries and returns None when there are more.
    pub fn get<E>(
        &self,
        key: Key,
        build: impl FnOnce(usize) -> Result<Option<Index>, E>,
    ) -> Result<Option<Arc<Index>>, E> {
        let ready = |entry| match entry {
            Entry::Ready(index) => Some(index),
            Entry::TooBig => None,
        };
        if let Some(entry) = self.find(key) {
            return Ok(ready(entry));
        }
        // Two connections that need the same index wait for one build. Others are not blocked.
        let gate = self.state.lock().unwrap().building.entry(key).or_default().clone();
        let _building = gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = self.find(key) {
            return Ok(ready(entry));
        }
        let entry = match build(self.budget / ENTRY_BYTES)? {
            Some(mut index) => {
                index.sort_unstable();
                index.shrink_to_fit();
                Entry::Ready(Arc::new(index))
            }
            None => Entry::TooBig,
        };
        self.insert(key, entry.clone());
        Ok(ready(entry))
    }

    fn insert(&self, key: Key, entry: Entry) {
        let size = |entry: &Entry| match entry {
            Entry::Ready(index) => index.len() * ENTRY_BYTES,
            Entry::TooBig => 0,
        };
        let mut state = self.state.lock().unwrap();
        state.bytes += size(&entry);
        state.clock += 1;
        let now = state.clock;
        state.entries.insert(key, (entry, now));
        state.building.remove(&key);
        while state.bytes > self.budget {
            let candidates = state.entries.iter().filter(|(k, (e, _))| **k != key && size(e) > 0);
            let Some(oldest) = candidates.min_by_key(|(_, (_, used))| *used).map(|(k, _)| *k)
            else {
                break;
            };
            if let Some((entry, _)) = state.entries.remove(&oldest) {
                state.bytes -= size(&entry);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    fn build(entries: usize) -> impl FnOnce(usize) -> Result<Option<Index>, Infallible> {
        move |max| Ok((entries <= max).then(|| (0..entries as i64).map(|i| (0, i)).collect()))
    }

    #[test]
    fn equal_numbers_share_a_hash() {
        assert_eq!(hash(&Value::Int(3)), hash(&Value::Real(3.0)));
        assert_eq!(hash(&Value::Int(0)), hash(&Value::Real(-0.0)));
        assert_ne!(hash(&Value::Int(3)), hash(&Value::Text(b"3")));
        assert_eq!(hash(&Value::Null), None);
    }

    #[test]
    fn evicts_the_least_recently_used_index() {
        let cache = Cache::new(10 * ENTRY_BYTES);
        let never = |_| -> Result<_, Infallible> { panic!("must be cached") };
        cache.get((0, 0), build(4)).unwrap().unwrap();
        cache.get((0, 1), build(4)).unwrap().unwrap();
        cache.get((0, 0), never).unwrap().unwrap();
        cache.get((0, 2), build(4)).unwrap().unwrap();
        cache.get((0, 0), never).unwrap().unwrap();
        cache.get((0, 2), never).unwrap().unwrap();
        let mut rebuilt = false;
        let again = |max| {
            rebuilt = true;
            build(4)(max)
        };
        cache.get((0, 1), again).unwrap().unwrap();
        assert!(rebuilt);
    }

    #[test]
    fn remembers_indexes_that_do_not_fit() {
        let cache = Cache::new(10 * ENTRY_BYTES);
        assert!(cache.get((0, 0), build(11)).unwrap().is_none());
        let never = |_| -> Result<_, Infallible> { panic!("must be remembered") };
        assert!(cache.get((0, 0), never).unwrap().is_none());
    }
}
```

- [ ] **Step 2: Run the tests**

Run: `cargo test -p obx-sql`
Expected: PASS, 5 tests. Warnings about unused code are fine: Task 6 uses it.

- [ ] **Step 3: Check that the eviction test can fail**

Change `while state.bytes > self.budget` in `index.rs` to `while false`, run `cargo test -p obx-sql evicts`, and expect FAIL. Undo the change and expect PASS.

- [ ] **Step 4: Commit**

```bash
git add Cargo.toml Cargo.lock crates
git commit -m "feat: add lookup indexes with a memory limit" -m "Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>"
```

---

### Task 6: Virtual tables and connections

**Files:**
- Create: `crates/obx-sql/src/table.rs`
- Modify: `crates/obx-sql/src/lib.rs`
- Test: `crates/obx-sql/tests/common/mod.rs`, `crates/obx-sql/tests/queries.rs`, `crates/obx-sql/tests/connection.rs`

**Interfaces:**
- Consumes: everything `obx-reader` exports, `names` and `index` from Task 5
- Produces:
  - `SqlDatabase::open(path) -> Result<SqlDatabase>`, `with_index_budget(path, bytes)`, cheap to clone
  - `SqlDatabase::database(&self) -> &Database`, `tables(&self) -> &[TableNames]`, `connect(&self) -> Result<SqlConnection>`
  - `struct TableNames { name: String, columns: Vec<String> }`, in the order of `Database::entities`
  - `SqlConnection::prepare(&self, sql) -> Result<rusqlite::Statement<'_>>`, `used_slow_lookup(&self) -> bool`, `canceller(&self) -> Canceller`
  - `Canceller::cancel(&self)`, usable from another thread
  - `enum Error { Read, Sql, NotAQuery, SeveralStatements }`
  - re-exports `obx_reader` and `rusqlite`

How it works:
- `best_index` offers three plans: a single ID, an ID range in either direction, and a lookup by another column. Conditions are never marked as handled, so SQLite checks them again and a plan may return too many rows but never too few.
- A lookup is offered only for values that come from another table or a parameter. For a literal, a scan is as fast.
- The tests compare each query with ordinary SQLite tables that are filled from the JSON files, not through our reader.

- [ ] **Step 1: Write the failing tests**

Create `crates/obx-sql/tests/common/mod.rs`:

```rust
use obx_sql::rusqlite::{Connection, Statement, types::Value};
use std::path::PathBuf;

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures").join(name)
}

pub fn rows(statement: &mut Statement) -> obx_sql::rusqlite::Result<Vec<Vec<Value>>> {
    let columns = statement.column_count();
    let rows = statement.query_map([], |row| (0..columns).map(|i| row.get(i)).collect())?;
    rows.collect()
}

/// Ordinary SQLite tables with the rows that the fixture generator recorded. They do not depend
/// on our reader, so they show what the virtual tables must return.
#[allow(dead_code)]
pub fn plain_copy() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE Customer(id INTEGER, uuid TEXT, name TEXT, score REAL);
         CREATE TABLE Invoice(id INTEGER, customerUuid TEXT, qty INTEGER, total REAL,
                              paid INTEGER, createdAt INTEGER, payload TEXT);
         CREATE TABLE Empty(id INTEGER, name TEXT);",
    )
    .unwrap();
    let text = std::fs::read_to_string(fixture("shop.json")).unwrap();
    for (table, columns) in [("Customer", 4), ("Invoice", 7)] {
        let fields: Vec<_> = (0..columns).map(|i| format!("value ->> {i}")).collect();
        let sql = format!(
            "INSERT INTO {table} SELECT {} FROM json_each(?1, '$.{table}')",
            fields.join(", ")
        );
        conn.execute(&sql, [&text]).unwrap();
    }
    conn
}
```

Create `crates/obx-sql/tests/queries.rs`:

```rust
mod common;

use common::{fixture, plain_copy, rows};
use obx_sql::SqlDatabase;
use obx_sql::rusqlite::types::Value;

const QUERIES: &[&str] = &[
    // Scans, filters and sorting
    "SELECT * FROM Customer ORDER BY id",
    "SELECT * FROM Invoice ORDER BY id DESC",
    "SELECT count(*), sum(qty), sum(total) FROM Invoice",
    "SELECT count(*) FROM Empty",
    "SELECT id FROM Invoice WHERE payload LIKE '%\"no\": 1500,%'",
    "SELECT id, total FROM Invoice WHERE total > 200 ORDER BY total DESC, id LIMIT 20 OFFSET 5",
    "SELECT name, count(*) FROM Customer GROUP BY name ORDER BY name",
    "SELECT json_extract(payload, '$.no') FROM Invoice WHERE id = 501",
    // IDs
    "SELECT id FROM Invoice WHERE id = 7",
    "SELECT id FROM Invoice WHERE id = 7.0",
    "SELECT id FROM Invoice WHERE id = '7'",
    "SELECT id FROM Invoice WHERE id = 'x'",
    "SELECT id FROM Invoice WHERE id > 2990 ORDER BY id",
    "SELECT id FROM Invoice WHERE id >= 10 AND id < 15 ORDER BY id DESC",
    "SELECT id FROM Invoice WHERE id > 2.5 AND id < 5.5 ORDER BY id",
    "SELECT id FROM Invoice WHERE id < 0 OR id > 9999999999",
    "SELECT id FROM Invoice WHERE id BETWEEN 8 AND 3",
    "SELECT id FROM Invoice WHERE id = NULL",
    "SELECT id FROM Invoice WHERE id IN (5, 3, 99999) ORDER BY id",
    // Joins on every kind of column
    "SELECT c.name, count(*), sum(i.total) FROM Invoice i JOIN Customer c ON c.uuid = i.customerUuid \
     GROUP BY c.name ORDER BY 1",
    "SELECT count(*), count(i.id) FROM Customer c LEFT JOIN Invoice i ON i.customerUuid = c.uuid AND i.qty = 3",
    "SELECT count(*), sum(i.id) FROM Customer c JOIN Invoice i ON i.total = c.id",
    "SELECT count(*), sum(i.id) FROM Customer c JOIN Invoice i ON i.qty = c.score",
    "SELECT count(*), sum(i.id) FROM Customer c JOIN Invoice i ON i.paid = c.score",
    "SELECT count(*) FROM Customer a JOIN Customer b ON a.name = b.name",
    "SELECT count(*) FROM Customer a JOIN Customer b ON a.name = b.name COLLATE NOCASE",
    "SELECT count(*) FROM Customer c JOIN Invoice i ON i.customerUuid = c.id",
    "SELECT count(*) FROM Customer c JOIN Invoice i ON i.qty = c.name",
    "SELECT count(*) FROM Customer c JOIN Invoice i ON i.qty = CAST(c.score AS TEXT)",
    "SELECT sum((SELECT count(*) FROM Invoice i WHERE i.customerUuid = c.uuid)) FROM Customer c",
    "SELECT count(*) FROM Invoice WHERE customerUuid IN (SELECT uuid FROM Customer WHERE score > 10)",
    "SELECT count(*) FROM Invoice WHERE customerUuid NOT IN (SELECT uuid FROM Customer WHERE score > 10)",
    "SELECT count(*) FROM Invoice a JOIN Customer c ON c.uuid = a.customerUuid \
     JOIN Invoice b ON b.customerUuid = c.uuid WHERE a.id < 200",
];

#[test]
fn matches_ordinary_sqlite_tables() {
    let plain = plain_copy();
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let conn = db.connect().unwrap();
    for sql in QUERIES {
        let expected = rows(&mut plain.prepare(sql).unwrap()).unwrap();
        assert_eq!(rows(&mut conn.prepare(sql).unwrap()).unwrap(), expected, "{sql}");
        assert!(!conn.used_slow_lookup(), "{sql}");
    }
}

#[test]
fn bound_parameters_match_literals() {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let conn = db.connect().unwrap();
    let count = |sql: &str| conn.prepare(sql).unwrap().query_row(["An"], |r| r.get::<_, i64>(0));
    let expected: i64 = plain_copy()
        .query_row("SELECT count(*) FROM Customer WHERE name = 'An'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count("SELECT count(*) FROM Customer WHERE name = ?1").unwrap(), expected);
}

#[test]
fn joins_stay_correct_without_room_for_an_index() {
    let db = SqlDatabase::with_index_budget(fixture("shop.mdb"), 1024).unwrap();
    let conn = db.connect().unwrap();
    let sql = "SELECT count(*), sum(i.total) FROM Customer c JOIN Invoice i ON i.customerUuid = c.uuid \
               WHERE c.id < 20";
    let expected = rows(&mut plain_copy().prepare(sql).unwrap()).unwrap();
    assert_eq!(rows(&mut conn.prepare(sql).unwrap()).unwrap(), expected);
    assert!(conn.used_slow_lookup());
}

#[test]
fn maps_types_and_wide_ids() {
    let db = SqlDatabase::open(fixture("types.mdb")).unwrap();
    let conn = db.connect().unwrap();
    let query = |sql: &str| rows(&mut conn.prepare(sql).unwrap()).unwrap();
    assert_eq!(
        query("SELECT group_concat(id) FROM (SELECT id FROM AllTypes ORDER BY id DESC)")[0][0],
        Value::Text("1099511627777,4294967303,4294967296,4294967295,2147483653,3,2,1".into())
    );
    assert_eq!(query("SELECT text FROM AllTypes WHERE id = 1099511627777").len(), 1);

    let text = |s: &str| Value::Text(s.into());
    let expected = [
        Value::Integer(1),
        Value::Real(1.5),
        Value::Integer(1750000000123456789),
        Value::Blob(vec![0, 1, 255]),
        text("Tiếng Việt ✓"),
        text("[true,false]"),
        text("[-5,1099511627776]"),
        text("[0.5,1.5]"),
    ];
    assert_eq!(
        query("SELECT flag, f32, nano, raw, text, flags, v64, vf FROM AllTypes WHERE id = 1"),
        [expected]
    );
    assert_eq!(
        query("SELECT text IS NULL, f64 IS NULL, raw IS NULL FROM AllTypes WHERE id = 3"),
        [[Value::Integer(1), Value::Integer(1), Value::Integer(1)]]
    );
}
```

Create `crates/obx-sql/tests/connection.rs`:

```rust
mod common;

use common::{fixture, rows};
use obx_sql::rusqlite::{ErrorCode, types::Value};
use obx_sql::{Error, SqlDatabase};
use std::time::{Duration, Instant};

#[test]
fn rejects_everything_but_single_queries() {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let conn = db.connect().unwrap();
    for sql in [
        "",
        "-- only a comment",
        "DROP TABLE Customer",
        "CREATE TABLE t(a)",
        "CREATE TEMP TABLE t(a)",
        "ATTACH 'other.db' AS other",
        "PRAGMA temp_store = MEMORY",
        "BEGIN",
        "VACUUM INTO 'copy.db'",
    ] {
        let error = conn.prepare(sql).err().unwrap_or_else(|| panic!("allowed: {sql}"));
        assert!(matches!(error, Error::NotAQuery), "{sql}: {error}");
    }
    // Depending on the statement, SQLite itself or our check rejects it first.
    for sql in [
        "INSERT INTO Customer(uuid) VALUES ('x')",
        "UPDATE Customer SET name = 'x'",
        "DELETE FROM Customer",
    ] {
        assert!(conn.prepare(sql).is_err(), "allowed: {sql}");
    }
    let extension = conn.prepare("SELECT load_extension('x')").err().unwrap();
    assert!(extension.to_string().contains("not authorized"));
    let two = conn.prepare("SELECT 1; SELECT 2").err().unwrap();
    assert!(matches!(two, Error::SeveralStatements));
    let typo = conn.prepare("SELECT nope FROM Customer").err().unwrap();
    assert!(typo.to_string().contains("no such column: nope"));
}

#[test]
fn accepts_ordinary_queries() {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let conn = db.connect().unwrap();
    for sql in [
        "SELECT 1;",
        "SELECT 1; -- done",
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 9) SELECT * FROM n",
        "SELECT name, row_number() OVER (ORDER BY score) FROM Customer",
        "SELECT datetime(createdAt / 1000, 'unixepoch') FROM Invoice",
        "EXPLAIN QUERY PLAN SELECT * FROM Customer",
        "VALUES (1), (2)",
    ] {
        rows(&mut conn.prepare(sql).unwrap()).unwrap();
    }
}

#[test]
fn cancels_a_running_query_and_recovers() {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let conn = db.connect().unwrap();
    let canceller = conn.canceller();
    let started = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            canceller.cancel();
        });
        // Billions of combinations: this only ends if it is cancelled.
        let sql =
            "SELECT count(*) FROM Invoice a, Invoice b, Invoice c WHERE a.qty + b.qty + c.qty < 0";
        let error = rows(&mut conn.prepare(sql).unwrap()).unwrap_err();
        assert_eq!(error.sqlite_error_code(), Some(ErrorCode::OperationInterrupted));
    });
    assert!(started.elapsed() < Duration::from_secs(5));

    let count = rows(&mut conn.prepare("SELECT count(*) FROM Customer").unwrap()).unwrap();
    assert_eq!(count, [[Value::Integer(200)]]);
}

#[test]
fn connections_work_in_parallel() {
    let db = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let sql = "SELECT count(*) FROM Customer c JOIN Invoice i ON i.customerUuid = c.uuid";
    let run = || rows(&mut db.connect().unwrap().prepare(sql).unwrap()).unwrap();
    let expected = run();
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8).map(|_| scope.spawn(run)).collect();
        for thread in threads {
            assert_eq!(thread.join().unwrap(), expected);
        }
    });
}

#[test]
fn names_the_damaged_entity_and_keeps_the_others() {
    let intact = SqlDatabase::open(fixture("shop.mdb")).unwrap();
    let entities = intact.database().entities();
    let customer = entities.iter().find(|e| e.name == "Customer").unwrap().id;

    // Small records follow their key directly. Point the first one outside the file.
    let mut data = std::fs::read(fixture("shop.mdb")).unwrap();
    let key = [(0x1800_0000 | customer << 2).to_be_bytes(), 1u32.to_be_bytes()].concat();
    let found: Vec<_> = (0..data.len() - 12).filter(|i| data[*i..].starts_with(&key)).collect();
    assert!(!found.is_empty());
    for at in found {
        data[at + 8..at + 12].fill(0xFF);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("damaged.mdb");
    std::fs::write(&path, data).unwrap();

    let conn = SqlDatabase::open(&path).unwrap().connect().unwrap();
    let error = rows(&mut conn.prepare("SELECT * FROM Customer").unwrap()).unwrap_err();
    assert!(error.to_string().contains("Customer: the database is damaged"), "{error}");
    let invoices = rows(&mut conn.prepare("SELECT count(total) FROM Invoice").unwrap()).unwrap();
    assert_eq!(invoices, [[Value::Integer(3000)]]);
}
```

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -p obx-sql`
Expected: FAIL, `SqlDatabase` does not exist.

- [ ] **Step 3: Implement the table and the connection**

Create `crates/obx-sql/src/table.rs`:

```rust
//! The SQLite virtual table that reads ObjectBox records on demand.
use crate::index::{Index, hash};
use crate::names::quote;
use crate::{Activity, Shared};
use obx_reader::{PropertyType, Records, Value, decode};
use rusqlite::ffi::{self, SQLITE_INTERRUPT, sqlite3_vtab, sqlite3_vtab_cursor};
use rusqlite::types::{Null, ValueRef};
use rusqlite::vtab::{
    Context, CreateVTab, Filters, IndexConstraintOp, IndexInfo, Module, VTab, VTabConnection,
    VTabCursor, VTabKind,
};
use rusqlite::{Connection, Error, Result};
use std::borrow::Cow;
use std::ffi::{CStr, CString, c_int};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

const MODULE_NAME: &CStr = c"objectbox";

/// What the module needs to create tables on one connection.
#[derive(Clone)]
pub(crate) struct Aux {
    pub shared: Arc<Shared>,
    pub activity: Arc<Activity>,
}

/// Creates one virtual table per entity.
pub(crate) fn attach(conn: &Connection, aux: &Aux) -> Result<()> {
    const MODULE: Module<Table> = Module::read_only_module();
    conn.create_module(MODULE_NAME, &MODULE, Some(aux.clone()))?;
    for (position, table) in aux.shared.tables.iter().enumerate() {
        let name = quote(&table.name);
        conn.execute_batch(&format!(
            "CREATE VIRTUAL TABLE temp.{name} USING objectbox({position})"
        ))?;
    }
    Ok(())
}

fn declared_type(kind: PropertyType) -> &'static str {
    use PropertyType::*;
    match kind {
        Bool | Byte | Short | Char | Int | Long | Date | DateNano | Relation => "INTEGER",
        Float | Double => "REAL",
        ByteVector | Flex | Unknown(_) => "BLOB",
        _ => "TEXT",
    }
}

/// How a column takes part in lookups. Vectors and bytes do not.
fn is_scalar(kind: PropertyType) -> bool {
    kind == PropertyType::String || matches!(declared_type(kind), "INTEGER" | "REAL")
}

/// Query plan bits, passed from `best_index` to `filter`.
mod plan {
    use std::ffi::c_int;
    pub const EQUAL: c_int = 1;
    pub const LOWER: c_int = 2;
    pub const UPPER: c_int = 4;
    pub const DESCENDING: c_int = 8;
    pub const LOOKUP: c_int = 16;
    /// The column of a lookup is stored above the flags.
    pub const COLUMN_SHIFT: c_int = 8;
}

#[repr(C)]
pub(crate) struct Table {
    base: sqlite3_vtab,
    aux: Aux,
    position: usize,
    id_column: Option<c_int>,
}

// SAFETY: SQLite serializes all calls on a connection, and `base` is only used by SQLite.
unsafe impl Send for Table {}

// SAFETY: `base` is the first field and the struct is `repr(C)`.
unsafe impl VTab for Table {
    type Aux = Aux;
    type Cursor<'a> = TableCursor<'a>;

    fn connect(
        _: &mut VTabConnection,
        aux: Option<&Aux>,
        _module: &str,
        _database: &str,
        _table: &str,
        args: &[&str],
    ) -> Result<(Cow<'static, CStr>, Self)> {
        let aux = aux.expect("the module is registered with its data").clone();
        let position = args.first().and_then(|a| a.trim().parse::<usize>().ok());
        let position = position
            .filter(|p| *p < aux.shared.tables.len())
            .ok_or_else(|| Error::ModuleError("unknown entity".into()))?;
        let properties = &aux.shared.db.entities()[position].properties;
        let columns = aux.shared.tables[position].columns.iter().zip(properties);
        let columns: Vec<_> =
            columns.map(|(name, p)| format!("{} {}", quote(name), declared_type(p.kind))).collect();
        let sql = CString::new(format!("CREATE TABLE x({})", columns.join(",")))?;
        let id_column = properties.iter().position(|p| p.is_id()).map(|i| i as c_int);
        Ok((Cow::Owned(sql), Table { base: sqlite3_vtab::default(), aux, position, id_column }))
    }

    fn best_index(&self, info: &mut IndexInfo) -> Result<bool> {
        use IndexConstraintOp::*;
        let is_id = |column: c_int| column == -1 || Some(column) == self.id_column;
        let (mut equal, mut lower, mut upper, mut lookup) = (None, None, None, None);
        for (i, constraint) in info.constraints().enumerate() {
            if !constraint.is_usable() {
                continue;
            }
            let column = constraint.column();
            match constraint.operator() {
                SQLITE_INDEX_CONSTRAINT_EQ if is_id(column) => equal = Some(i),
                SQLITE_INDEX_CONSTRAINT_GT | SQLITE_INDEX_CONSTRAINT_GE if is_id(column) => {
                    lower = Some(i);
                }
                SQLITE_INDEX_CONSTRAINT_LT | SQLITE_INDEX_CONSTRAINT_LE if is_id(column) => {
                    upper = Some(i);
                }
                // A literal is cheaper to scan for than to build an index for.
                SQLITE_INDEX_CONSTRAINT_EQ
                    if is_scalar(self.kind(column))
                        && info.rhs_value(i)?.is_none()
                        && info.collation(i)? == "BINARY" =>
                {
                    lookup = Some((i, column));
                }
                _ => {}
            }
        }

        // `omit` stays unset: SQLite checks every condition again, so a plan may return too many
        // rows but never too few.
        let mut arguments = 0;
        let mut pass = |info: &mut IndexInfo, constraint: usize| {
            arguments += 1;
            info.constraint_usage(constraint).set_argv_index(arguments);
        };
        if let Some(i) = equal {
            pass(info, i);
            info.set_estimated_cost(10.0);
            info.set_estimated_rows(1);
            info.set_idx_num(plan::EQUAL);
            return Ok(true);
        }
        if let Some((i, column)) = lookup {
            pass(info, i);
            info.set_estimated_cost(20.0);
            info.set_estimated_rows(5);
            info.set_idx_num(plan::LOOKUP | column << plan::COLUMN_SHIFT);
            return Ok(true);
        }

        let (mut bits, mut rows) = (0, 1_000_000.0);
        for (bound, bit) in [(lower, plan::LOWER), (upper, plan::UPPER)] {
            if let Some(i) = bound {
                pass(info, i);
                bits |= bit;
                rows /= 4.0;
            }
        }
        let order = info.order_bys().next().map(|o| (o.column(), o.is_order_by_desc()));
        if let (1, Some((column, descending))) = (info.num_of_order_by(), order)
            && is_id(column)
        {
            bits |= if descending { plan::DESCENDING } else { 0 };
            info.set_order_by_consumed(true);
        }
        info.set_estimated_cost(rows * 2.0);
        info.set_estimated_rows(rows as i64);
        info.set_idx_num(bits);
        Ok(true)
    }

    fn open(&self) -> Result<TableCursor<'_>> {
        let db = &self.aux.shared.db;
        Ok(TableCursor {
            base: sqlite3_vtab_cursor::default(),
            table: self,
            records: db.records(&db.entities()[self.position]),
            id: None,
            range: Range::default(),
            lookup: None,
            index: None,
        })
    }
}

impl CreateVTab for Table {
    const KIND: VTabKind = VTabKind::Default;
}

impl Table {
    /// Names the entity, so that the user knows which data is affected.
    fn failed(&self, error: obx_reader::Error) -> Error {
        let name = &self.aux.shared.tables[self.position].name;
        Error::ModuleError(format!("{name}: {error}"))
    }

    fn kind(&self, column: c_int) -> PropertyType {
        self.aux.shared.db.entities()[self.position].properties[column as usize].kind
    }

    fn index(&self, column: usize) -> Result<Option<Arc<Index>>> {
        let (shared, activity) = (&self.aux.shared, &self.aux.activity);
        shared.indexes.get((self.position, column), |max_entries| {
            let entity = &shared.db.entities()[self.position];
            let property = &entity.properties[column];
            let mut records = shared.db.records(entity);
            let mut index = Index::new();
            records.seek(0).map_err(|e| self.failed(e))?;
            while let Some(id) = records.id().map_err(|e| self.failed(e))? {
                // sqlite3_interrupt cannot stop this loop, so it has its own check.
                if activity.cancelled.load(Relaxed) {
                    return Err(Error::SqliteFailure(ffi::Error::new(SQLITE_INTERRUPT), None));
                }
                let value = decode(property, records.data().map_err(|e| self.failed(e))?)
                    .map_err(|e| self.failed(e))?;
                if let Some(hash) = hash(&value) {
                    if index.len() == max_entries {
                        return Ok(None);
                    }
                    index.push((hash, id));
                }
                records.next().map_err(|e| self.failed(e))?;
            }
            Ok(Some(index))
        })
    }
}

/// Inclusive ID range of a scan.
#[derive(Default)]
struct Range {
    low: i64,
    high: i64,
    descending: bool,
}

struct Lookup {
    index: Arc<Index>,
    hash: u64,
    position: usize,
}

#[repr(C)]
pub(crate) struct TableCursor<'a> {
    base: sqlite3_vtab_cursor,
    table: &'a Table,
    records: Records<'a>,
    /// Current record, None at the end.
    id: Option<i64>,
    range: Range,
    lookup: Option<Lookup>,
    /// Kept between calls, because a join calls `filter` once per outer row.
    index: Option<(usize, Option<Arc<Index>>)>,
}

impl TableCursor<'_> {
    fn load(&mut self) -> Result<()> {
        if let Some(lookup) = &self.lookup {
            let entry = lookup.index.get(lookup.position).filter(|e| e.0 == lookup.hash);
            self.id = entry.map(|e| e.1);
            if let Some(id) = self.id {
                self.records.seek(id).map_err(|e| self.table.failed(e))?;
            }
        } else {
            let id = self.records.id().map_err(|e| self.table.failed(e))?;
            self.id = id.filter(|id| (self.range.low..=self.range.high).contains(id));
        }
        Ok(())
    }

    /// Starts a lookup. Returns false if this value has to be searched by scanning.
    fn start_lookup(&mut self, column: usize, value: ValueRef) -> Result<bool> {
        let text = self.table.kind(column as c_int) == PropertyType::String;
        // Only equal storage classes are looked up. Conversions are left to SQLite.
        let key = match value {
            ValueRef::Text(t) if text => Value::Text(t),
            ValueRef::Integer(i) if !text => Value::Int(i),
            ValueRef::Real(f) if !text => Value::Real(f),
            _ => return Ok(false),
        };
        if self.index.as_ref().is_none_or(|(cached, _)| *cached != column) {
            self.index = Some((column, self.table.index(column)?));
        }
        let Some((_, Some(index))) = &self.index else {
            self.table.aux.activity.slow_lookup.store(true, Relaxed);
            return Ok(false);
        };
        let hash = hash(&key).expect("text and numbers have a hash");
        let position = index.partition_point(|entry| entry.0 < hash);
        self.lookup = Some(Lookup { index: index.clone(), hash, position });
        Ok(true)
    }
}

// SAFETY: `base` is the first field and the struct is `repr(C)`.
unsafe impl VTabCursor for TableCursor<'_> {
    fn filter(&mut self, bits: c_int, _: Option<&CStr>, args: &Filters<'_>) -> Result<()> {
        self.id = None;
        self.lookup = None;
        self.range = Range { low: 0, high: i64::MAX, descending: bits & plan::DESCENDING != 0 };
        let mut args = args.iter();

        if bits & plan::LOOKUP != 0 {
            let value = args.next().expect("a lookup has one argument");
            if value == ValueRef::Null {
                return Ok(());
            }
            if self.start_lookup((bits >> plan::COLUMN_SHIFT) as usize, value)? {
                return self.load();
            }
        } else {
            // Bounds that are not integers are ignored here and checked by SQLite.
            let mut bound = |bit| {
                let value = if bits & bit != 0 { args.next() } else { None };
                value.and_then(|v| if let ValueRef::Integer(i) = v { Some(i) } else { None })
            };
            if let Some(id) = bound(plan::EQUAL) {
                (self.range.low, self.range.high) = (id, id);
            }
            if let Some(id) = bound(plan::LOWER) {
                self.range.low = id;
            }
            if let Some(id) = bound(plan::UPPER) {
                self.range.high = id;
            }
        }

        if self.range.high < 0 {
            return Ok(());
        }
        if self.range.descending {
            self.records.seek_back(self.range.high).map_err(|e| self.table.failed(e))?;
        } else {
            self.records.seek(self.range.low).map_err(|e| self.table.failed(e))?;
        }
        self.load()
    }

    fn next(&mut self) -> Result<()> {
        if let Some(lookup) = &mut self.lookup {
            lookup.position += 1;
        } else if self.range.descending {
            self.records.prev().map_err(|e| self.table.failed(e))?;
        } else {
            self.records.next().map_err(|e| self.table.failed(e))?;
        }
        self.load()
    }

    fn eof(&self) -> bool {
        self.id.is_none()
    }

    fn column(&self, ctx: &mut Context, column: c_int) -> Result<()> {
        // The ID comes from the key, which avoids reading the record.
        if Some(column) == self.table.id_column {
            return ctx.set_result(self.id);
        }
        let entity = &self.table.aux.shared.db.entities()[self.table.position];
        let record = self.records.data().map_err(|e| self.table.failed(e))?;
        match decode(&entity.properties[column as usize], record)
            .map_err(|e| self.table.failed(e))?
        {
            Value::Null => ctx.set_result(Null),
            Value::Int(i) => ctx.set_result(i),
            Value::Real(f) => ctx.set_result(f),
            Value::Text(t) => ctx.set_result(ValueRef::Text(t)),
            Value::Blob(b) => ctx.set_result(ValueRef::Blob(b)),
            Value::Json(s) => ctx.set_result(s),
        }
    }

    fn rowid(&self) -> Result<i64> {
        Ok(self.id.unwrap_or_default())
    }
}
```

Replace `crates/obx-sql/src/lib.rs`:

```rust
//! Runs read-only SQL on ObjectBox database files.
mod index;
mod names;
mod table;

pub use obx_reader;
pub use rusqlite;

use obx_reader::Database;
use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::{Batch, Connection, ErrorCode, InterruptHandle, Statement};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Memory for lookup indexes per open file.
const INDEX_BUDGET: usize = 128 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Read(#[from] obx_reader::Error),
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error("only queries that read data are allowed")]
    NotAQuery,
    #[error("run one statement at a time")]
    SeveralStatements,
}

pub type Result<T> = std::result::Result<T, Error>;

/// SQL names of an entity. Same order as `Database::entities` and `Entity::properties`.
#[derive(Clone, Debug)]
pub struct TableNames {
    pub name: String,
    pub columns: Vec<String>,
}

pub(crate) struct Shared {
    db: Database,
    tables: Vec<TableNames>,
    indexes: index::Cache,
}

/// Signals between a running query and the thread that watches it.
#[derive(Default)]
pub(crate) struct Activity {
    cancelled: AtomicBool,
    slow_lookup: AtomicBool,
}

/// An open file. Connections made from it share the lookup indexes.
#[derive(Clone)]
pub struct SqlDatabase {
    shared: Arc<Shared>,
}

impl SqlDatabase {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::with_index_budget(path, INDEX_BUDGET)
    }

    pub fn with_index_budget(path: impl AsRef<Path>, bytes: usize) -> Result<Self> {
        let db = Database::open(path)?;
        let names = names::unique(db.entities().iter().map(|e| e.name.as_str()));
        let columns = db
            .entities()
            .iter()
            .map(|e| names::unique(e.properties.iter().map(|p| p.name.as_str())));
        let tables =
            names.into_iter().zip(columns).map(|(name, columns)| TableNames { name, columns });
        let tables = tables.collect();
        Ok(SqlDatabase {
            shared: Arc::new(Shared { db, tables, indexes: index::Cache::new(bytes) }),
        })
    }

    pub fn database(&self) -> &Database {
        &self.shared.db
    }

    pub fn tables(&self) -> &[TableNames] {
        &self.shared.tables
    }

    /// Creates a connection. Each thread that runs queries needs its own.
    pub fn connect(&self) -> Result<SqlConnection> {
        let mut conn = Connection::open_in_memory()?;
        // Large sorts go to disk instead of memory.
        conn.execute_batch("PRAGMA temp_store = FILE; PRAGMA cache_size = -32000;")?;
        let activity = Arc::new(Activity::default());
        table::attach(
            &conn,
            &table::Aux { shared: self.shared.clone(), activity: activity.clone() },
        )?;
        conn.authorizer(Some(authorize))?;
        Ok(SqlConnection { conn, activity })
    }
}

/// Allows what plain queries need and nothing else.
fn authorize(context: AuthContext<'_>) -> Authorization {
    match context.action {
        AuthAction::Select | AuthAction::Read { .. } | AuthAction::Recursive => {
            Authorization::Allow
        }
        AuthAction::Function { function_name } if function_name != "load_extension" => {
            Authorization::Allow
        }
        _ => Authorization::Deny,
    }
}

pub struct SqlConnection {
    conn: Connection,
    activity: Arc<Activity>,
}

impl SqlConnection {
    /// Prepares a single read-only statement and clears an earlier cancellation.
    pub fn prepare(&self, sql: &str) -> Result<Statement<'_>> {
        self.activity.cancelled.store(false, Relaxed);
        self.activity.slow_lookup.store(false, Relaxed);
        let mut batch = Batch::new(&self.conn, sql);
        let first = batch.next().map_err(|error| match error.sqlite_error_code() {
            Some(ErrorCode::AuthorizationForStatementDenied) => Error::NotAQuery,
            _ => Error::Sql(error),
        });
        let statement = first?.ok_or(Error::NotAQuery)?;
        if !matches!(batch.next(), Ok(None)) {
            return Err(Error::SeveralStatements);
        }
        if !statement.readonly() || statement.column_count() == 0 {
            return Err(Error::NotAQuery);
        }
        Ok(statement)
    }

    /// True if the last query had to scan a table for every lookup and may have been slow.
    pub fn used_slow_lookup(&self) -> bool {
        self.activity.slow_lookup.load(Relaxed)
    }

    /// A handle that stops the running query from another thread.
    pub fn canceller(&self) -> Canceller {
        Canceller { interrupt: self.conn.get_interrupt_handle(), activity: self.activity.clone() }
    }
}

pub struct Canceller {
    interrupt: InterruptHandle,
    activity: Arc<Activity>,
}

impl Canceller {
    pub fn cancel(&self) {
        self.activity.cancelled.store(true, Relaxed);
        self.interrupt.interrupt();
    }
}
```

- [ ] **Step 4: Run all checks**

Run: `cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check`
Expected: PASS, 23 tests, no warnings.

- [ ] **Step 5: Commit**

```bash
git add crates
git commit -m "feat: query entities with SQL" -m "Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>"
```

---

### Task 7: Command line tool and checks on real data

**Files:**
- Create: `crates/obx-sql/examples/obxq.rs`, `tools/make_large.py`, `tools/benchmark.py`, `tools/compare_admin.py`

**Interfaces:**
- Consumes: `SqlDatabase`, `SqlConnection` from Task 6
- Produces: `obxq <data.mdb> tables | <sql>...`. Rows go to stdout separated by tabs, timing and row counts to stderr.

- [ ] **Step 1: Write the tool**

Create `crates/obx-sql/examples/obxq.rs`:

```rust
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
```

- [ ] **Step 2: Try it**

```bash
cargo build --release --example obxq
target/release/examples/obxq fixtures/shop.mdb tables "SELECT name, count(*) FROM Customer GROUP BY name"
```

Expected: `Customer 200`, `Invoice 3000`, three empty entities, then five name groups including `NULL`.

- [ ] **Step 3: Write the benchmark**

Create `tools/make_large.py`:

```python
"""Generate a database of about 700 MB for performance checks: make_large.py <directory>."""

import json
import random
import sys
import uuid
from pathlib import Path

from objectbox import Bool, Date, Entity, Float64, Id, Index, Int32, Store, String

TASKS, ITEMS, BATCH = 120_000, 700_000, 10_000
START = 1_750_000_000_000
ACTIONS = ("SaveSettings", "CreateOrder", "SyncCatalog", "CloseDay", "Refund")


@Entity()
class Task:
    id = Id()
    uuid = String(index=Index())
    action = String()
    status = Int32()
    headers = String()
    request = String()
    created_at = Date(py_type=int)


@Entity()
class Item:
    id = Id()
    task_uuid = String()
    name = String()
    price = Float64()
    qty = Int32()
    done = Bool()


def put(box, count, make):
    for first in range(0, count, BATCH):
        box.put([make(i) for i in range(first, min(count, first + BATCH))])


def main():
    rng = random.Random(7)
    new_uuid = lambda: str(uuid.UUID(int=rng.getrandbits(128), version=4))
    uuids = [new_uuid() for _ in range(TASKS)]
    headers = json.dumps({"X-Client": "POS", "X-HASH": "h" * 600})
    requests = [
        json.dumps({"uuid": new_uuid(), "items": [{"sku": new_uuid(), "n": i} for i in range(55)]})
        for _ in range(300)
    ]
    directory = Path(sys.argv[1])
    directory.mkdir(parents=True, exist_ok=True)
    model = str(directory / "model.json")
    store = Store(directory=str(directory), model_json_file=model, max_db_size_in_kb=4 * 1024 * 1024)
    put(store.box(Task), TASKS, lambda i: Task(
        uuid=uuids[i], action=ACTIONS[i % 5], status=200 if i % 97 else 500, headers=headers,
        request=requests[i % 300], created_at=START + i * 1000,
    ))
    put(store.box(Item), ITEMS, lambda i: Item(
        task_uuid=uuids[i * 7919 % TASKS], name=f"Món số {i % 5000}", price=(i % 1000) / 4,
        qty=i % 9, done=i % 3 == 0,
    ))
    store.close()


if __name__ == "__main__":
    main()
```

Create `tools/benchmark.py`:

```python
"""Check speed and memory on a large database: benchmark.py <data.mdb>. macOS only.

Each query runs on a fresh clone (cold file cache) and once more (warm).
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OBXQ = ROOT / "target/release/examples/obxq"
MAX_COLD_MS, MAX_MEMORY_MB = 5000, 100
QUERIES = {
    "open": "SELECT 1",
    "first rows": "SELECT id, action, substr(request, 1, 300) FROM Task ORDER BY id LIMIT 100",
    "last rows": "SELECT id, action, substr(request, 1, 300) FROM Task ORDER BY id DESC LIMIT 100",
    "filter": "SELECT count(*) FROM Task WHERE action = 'Refund'",
    "search text": "SELECT count(*) FROM Task WHERE request LIKE '%not there%'",
    "sort 700k": "SELECT count(*) FROM (SELECT * FROM Item ORDER BY price DESC, name LIMIT -1 OFFSET 0)",
    "group 700k": "SELECT count(*) FROM (SELECT name, sum(price) FROM Item GROUP BY name)",
    "join": "SELECT t.action, count(*), sum(i.price) FROM Item i "
    "JOIN Task t ON t.uuid = i.taskUuid GROUP BY 1",
}


def run(path, sql):
    command = ["/usr/bin/time", "-l", str(OBXQ), str(path), sql]
    result = subprocess.run(command, capture_output=True, text=True, timeout=60)
    if result.returncode:
        sys.exit(result.stderr)
    times = [float(t) for t in re.findall(r"([\d.]+) ms", result.stderr)]
    memory = int(re.search(r"(\d+)\s+peak memory footprint", result.stderr)[1])
    return sum(times), memory / 2**20


def main():
    failed = False
    print(f"{'query':12} {'cold ms':>9} {'warm ms':>9} {'MB':>7}")
    with tempfile.TemporaryDirectory(dir=Path(sys.argv[1]).parent) as directory:
        for number, (name, sql) in enumerate(QUERIES.items()):
            clone = Path(directory) / f"{number}.mdb"
            subprocess.run(["cp", "-c", sys.argv[1], clone], check=True)
            (cold, memory), (warm, _) = run(clone, sql), run(clone, sql)
            failed |= cold > MAX_COLD_MS or memory > MAX_MEMORY_MB
            print(f"{name:12} {cold:9.1f} {warm:9.1f} {memory:7.1f}")
    sys.exit("too slow or too much memory" if failed else 0)


if __name__ == "__main__":
    main()
```

- [ ] **Step 4: Run the benchmark**

```bash
.venv/bin/python tools/make_large.py target/large
python3 tools/benchmark.py target/large/data.mdb
```

Expected: the file has about 680 MB. All queries stay below 5 s with a cold cache and below 100 MB of memory. Reference values from an Apple M4 Pro, cold: open 3 ms, filter 0.8 s, sort 1.8 s, join 1.8 s, at most 40 MB.

- [ ] **Step 5: Write the comparison with ObjectBox Admin**

Create `tools/compare_admin.py`:

```python
"""Compare every value with the official ObjectBox Admin: compare_admin.py <data.mdb>.

Needs Docker. Works on a copy inside its own container; the file itself is only read.
"""

import base64
import json
import math
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OBXQ = ROOT / "target/release/examples/obxq"
CONTAINER, PORT = "obx-browser-compare", 18099
BYTES, FLEX, VECTORS = 23, 13, {22, *range(24, 33)}


def docker(*args):
    subprocess.run(["docker", *args], check=True, capture_output=True)


def request(path, token=None, data=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(f"http://127.0.0.1:{PORT}/api/{path}", data=data, headers=headers)
    with urllib.request.urlopen(req, timeout=30) as response:
        return json.load(response)


def connect():
    for _ in range(40):
        try:
            return request("v2/sessions", data=b"{}")
        except OSError:
            time.sleep(0.5)
    sys.exit("ObjectBox Admin did not start")


def column(prop):
    name = '"' + prop["name"].replace('"', '""') + '"'
    if prop["type"] in (BYTES, FLEX):
        return f"hex({name})"
    return f"json({name})" if prop["type"] in VECTORS else name


def our_rows(path, entities):
    queries = [
        f'SELECT json_array({", ".join(map(column, e["properties"]))}) FROM "{e["name"]}" ORDER BY rowid'
        for e in entities
    ]
    result = subprocess.run([OBXQ, path, *queries], capture_output=True, text=True, check=True)
    lines = iter(result.stdout.splitlines())
    counts = [int(line.split()[0]) for line in result.stderr.splitlines() if " rows, " in line]
    return [[json.loads(next(lines)) for _ in range(count)] for count in counts]


def same(kind, theirs, ours):
    if kind in (BYTES, FLEX):
        return base64.b64decode(theirs or "").hex().upper() == (ours or "")
    if isinstance(theirs, float) or isinstance(ours, float):
        # Admin prints 15 significant digits.
        return None not in (theirs, ours) and math.isclose(theirs, ours, rel_tol=1e-14)
    return theirs == ours


def main():
    path = sys.argv[1]
    try:
        docker("create", "--name", CONTAINER, "-u", "0:0", "-p", f"127.0.0.1:{PORT}:8081",
               "objectboxio/admin:latest")
        docker("cp", path, f"{CONTAINER}:/db/data.mdb")
        docker("start", CONTAINER)
        token = connect()
        entities = request("schema", token)["data"]["entityTypes"]
        cells, different = 0, []
        for entity, ours in zip(entities, our_rows(path, entities), strict=True):
            query = f"query?entity_name={entity['name']}&offset=0&limit=1000000"
            theirs = request(query, token)["data"]["objects"]
            if len(ours) != len(theirs):
                different.append(f"{entity['name']}: {len(theirs)} rows in Admin, {len(ours)} here")
            for row, (a, b) in enumerate(zip(theirs, ours)):
                for prop, x, y in zip(entity["properties"], a, b, strict=True):
                    cells += 1
                    if not same(prop["type"], x, y):
                        different.append(f"{entity['name']}.{prop['name']} row {row}")
        print(f"{len(entities)} entities, {cells} values, {len(different)} different")
        print(*different[:20], sep="\n")
        sys.exit(bool(different))
    finally:
        subprocess.run(["docker", "rm", "-f", CONTAINER], capture_output=True)


if __name__ == "__main__":
    main()
```

- [ ] **Step 6: Compare real data**

Docker must be running.

```bash
python3 tools/compare_admin.py fixtures/shop.mdb
python3 tools/compare_admin.py data_test/data.mdb
```

Expected: `5 entities, 21800 values, 0 different` and `151 entities, 16625 values, 0 different`. Do not use `types.mdb` here: Admin answers with invalid JSON for its vector types, and Task 4 already checks that file.

- [ ] **Step 7: Commit**

```bash
git add crates tools
git commit -m "feat: add command line tool, benchmark and Admin comparison" -m "Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>"
```

---

## Next plans

This plan covers delivery steps 1 and 2 of the spec. The rest follows in two plans, written when this one is done, because they build on its final interfaces.

| Plan | Spec sections | Result |
|---|---|---|
| 2. Browse | 4.1, 6, 7, 8 without SQL tab, 8.1, 8.2, 8.4, 8.5, 9, 10 | App with file history, folder scan, entity list, grid, filters, detail panel and export. App memory is measured at the end. |
| 3. Query and package | 8 SQL tab and quick search, 8.3, 12 | SQL tabs with completion, query history, macOS build |

Not covered here on purpose: snapshots (4.1) belong to the app, so `Database::open` expects a private copy. The grid must fetch by ID and use the ID property's name from the schema.
