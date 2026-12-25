# ObjectBox Browser

Desktop app (Tauri 2) to view, query and edit ObjectBox `data.mdb` files. Read-only unless edit mode is on, which a double-click on a cell starts: only `obx-writer` may write to a user's database, and only from `apply_changes`. `restore_backup` is the one other request that replaces a user's file. The design and the file format are in `docs/superpowers/specs/2026-12-24-objectbox-browser-design.md`, the design of editing in `2026-12-24-edit-records-design.md` next to it.

## Commands

```bash
pnpm install
pnpm tauri dev                     # the app
pnpm test                          # interface tests (vitest)
pnpm build                         # type check and bundle the interface
cargo test                         # all Rust tests
cargo test -p obx-app scans_folders  # one test
cargo fmt --check && cargo clippy --all-targets -- -D warnings
```

Writing needs the official ObjectBox library. `tools/get_objectbox.py` downloads it into `src-tauri/objectbox`, from where it becomes part of the app, and prints its path. `pnpm tauri dev` and `build` run it. It is not open source, so do not commit it. Tests that write are skipped unless `OBX_LIBRARY` names a `libobjectbox` of version 4 or 5. Run them after every change to `obx-writer`, `edit.rs` or `backup.rs`:

```bash
OBX_LIBRARY="$(python3 tools/get_objectbox.py)" cargo test -p obx-writer -p obx-app
```

CI runs all of these on macOS, Windows and Linux.

To work on the interface in a normal browser, run these two and open http://localhost:1420:

```bash
cargo run --release -p obx-app --example dev_server -- /tmp/obx-dev   # app logic on port 1421
pnpm dev
```

To check the real window (it opens a file and uses every main feature, and measures time and memory):

```bash
pnpm tauri build --no-bundle --features automation
python3 tools/app_check.py target/release/objectbox-browser fixtures/shop.mdb tools/app_check_small.json
```

It also edits a copy of the file, with the library that comes with the app or the one in `OBX_LIBRARY`, and closes the window with unsaved changes.

`tools/make_large.py` makes a file of several hundred MB for `app_check_large.json`.

## Structure

- `crates/obx-reader`: LMDB pages and FlatBuffers records. Every offset is checked, because files can be damaged.
- `crates/obx-sql`: entities as SQLite virtual tables, lookup indexes for joins, and the guard that allows only reading statements. `update.rs` has a second kind of connection that also works out an `UPDATE`, but only collects its result.
- `crates/obx-writer`: loads the ObjectBox library at run time and writes records with it. The only crate that writes to a database.
- `crates/obx-app`: everything else that is not drawing: sessions, private copies of files, histories, folder scan, export. One entry point, `App::call`, takes a JSON request; the requests are the enum `Request` in `lib.rs`. It knows nothing about Tauri.
- `src-tauri`: window, menu bar and a few system functions. Keep logic out of it.
- `src`: React interface. `api.ts` has the types of the requests, `platform.ts` everything that needs the window system.

A new request needs: a variant in `Request`, its arm in `App::call`, a test in `crates/obx-app/tests/app.rs`, and its types in `src/api.ts`.

## Things that are easy to get wrong

- **IDs and integers** can exceed what JavaScript represents exactly. They cross to the interface as `{"num": "…"}` or as text. Do not use `Number()` on them.
- **The ID property** is not always called `id`. Use `Property::is_id` or `rowid`.
- **The library does not check records.** It stores damaged bytes and wrong IDs without an error. Read every record back with `obx-reader` before it is written.
- **`lock.mdb`:** closing it in our process releases the locks that the library holds on it. Look for other users of a file only before the library opens it.
- **`UPDATE` in SQL never writes.** Its result becomes pending changes like those made by hand, see `obx-app/src/update.rs` and `addUpdates` in `src/edits.ts`. It works on the file, not on the pending changes.
- **Loading a file again** with pending changes hides conflicts, because the new state becomes the one to compare with. `refresh` therefore gets the changes and names those to records that differ.
- **Requests run in parallel,** so answers can arrive in another order. Keep an ID and its values in one state, or a button may act on another record than the one shown.
- **Positions of entities and columns** can differ after a file is loaded again. Pending changes therefore use names, see `src/edits.ts`.
- **Record keys** have two forms, for IDs below and from 2^32 on. `fixtures/` covers both.
- **The grid** draws only visible rows and scrolls them itself. An element as high as all rows makes WebKit use over 1 GB of memory.
- **Slow work** takes a job name and must stay cancellable. Events of a job can arrive late, so `call()` drops those after the answer. The answer must therefore contain the complete result.
- **Versions:** the minor versions of the Tauri packages in `package.json` and `Cargo.lock` must match, and `react` must equal `react-dom`. `tauri-plugin-dialog` and `tauri-plugin-fs` are held back because later versions need Rust 1.94.
- **Licenses:** after a change of dependencies, or of the ObjectBox library, run `python3 tools/make_licenses.py` and commit `THIRD_PARTY_LICENSES.txt`. CI fails if it is old. `tauri.macos.conf.json` removes `licenseFile`, so that the macOS installer opens without a license window.
- **Icons** in `src-tauri/icons` come from `assets/logo/icons`. Do not run `tauri icon`, it would overwrite them.
- **Windows paths:** `fs::canonicalize` adds the prefix `\\?\`. Use the path that the app returns.

## Texts and languages

The interface is in English, Vietnamese, Chinese, Russian and Japanese.

- No fixed texts in components. Add a key to `src/i18n/en.ts` and to the four other files; the type check fails if one is missing. Then use `t.key`.
- Read `t` while drawing. Do not keep its texts in state or constants, or they stay in the old language. Components in `memo` also need `useContext(LanguageContext)`.
- Texts with numbers are functions, because the word can change with the number.
- Rust messages are in English. A message that users can see needs its translation in `src/i18n/errors.ts`; a test finds missing ones.
- The menu bar gets its texts from the interface, from `menu` in the same files.

## Conventions

- Code, comments, commit messages and documents are in English, with plain words. Comments explain why, not what.
- Commits: `feat:`, `fix:`, `docs:`, … The author is Chung Tran <chungtran4078@gmail.com>, alone. Do not add `Co-Authored-By` or other mentions of Claude.
- `data_test/` holds private data. Never commit it, change it, or copy names or values from it into code, tests or documents. Use `fixtures/`, made by `tools/make_fixtures.py`.
- The app makes no network requests, except the one in `src/updates.ts` that asks GitHub for the newest version. The CSP in `tauri.conf.json` allows no other address. Do not add more.

## Release

Set `version` in `Cargo.toml`, then push a tag with the same version, such as `v0.1.0`. `.github/workflows/release.yml` builds the installers and attaches them to a draft release, which is published by hand on GitHub. Publishing it is what makes installed apps tell their users about the version. Tags must have the form `v1.2.3`, or the apps ignore them.
