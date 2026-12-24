# ObjectBox Browser: Design

- Date: 2026-12-24
- Author: Chung Tran <chungtran4078@gmail.com>
- Status: Approved on 2026-12-24

## 1. Goal

**ObjectBox Browser** is a desktop app that opens an ObjectBox `data.mdb` file and lets a developer browse and query it with SQL, in the spirit of DB Browser for SQLite. It replaces ObjectBox Admin for one job: looking at data.

It needs no Docker, no ObjectBox library, no generated model and no running app.

### Success criteria

Measured on an Apple M4 Pro with a file of about 700 MB:

| Criterion | Target |
|---|---|
| Open a file until the entity list is visible | under 1 s |
| First rows of an entity | under 100 ms |
| Filter or sort one entity (90k large or 700k small records) | under 3 s |
| Equality join of 700k x 90k records, written as plain SQL | under 5 s |
| App memory, excluding reclaimable file cache | under 300 MB |
| Decoded values | identical to ObjectBox Admin, except known display differences |

### Out of scope for v1

- Editing data. Added in v0.1.1, see [Edit Records](2026-12-24-edit-records-design.md).
- GraphQL, Tree, Users, Status and other Admin features.
- Pulling files from devices, emulators or simulators (planned for v2, see section 12).
- Decoding FlexBuffers properties (shown as hex) and navigating relations. To-one relation values are shown as plain IDs.
- Vector similarity search.

## 2. Evidence from the spike

A throwaway prototype validated the approach. Its code is not reused as is.

- **Correctness:** all 151 entities and 2,291 properties of a real file matched Admin's schema. Of 16,625 cells, 3 differed, all from Admin's formatting (base64 for bytes, doubles cut to 15 digits).
- **Robustness:** 600 corrupted copies caused no crash and no hang.
- **Speed (690 MB, 790k records):** open about 1 ms, filters 0.4 to 0.9 s with a cold cache and 0.02 to 0.3 s warm, peak memory 41 MB. This excludes any UI.
- **Joins:** 9 join shapes returned the same result as real SQLite tables. A text join over 700k records took 0.76 s. Without lookup indexes (section 5.3) the same query did not finish in 25 s.

## 3. Architecture

```
 source data.mdb
       | clone or copy (the source is written only in edit mode)
 snapshot file --mmap--> obx-reader --> obx-sql (SQLite virtual tables)
                                              |
                                     session (worker threads)
                                              | Tauri commands
                                        React UI
```

| Unit | Responsibility | Depends on |
|---|---|---|
| `crates/obx-reader` | LMDB pages, ObjectBox keys, embedded schema, field decoding | `memmap2` |
| `crates/obx-sql` | Virtual tables, lookup indexes, type mapping | `obx-reader`, `rusqlite` |
| `src-tauri` | Snapshots, sessions, cancellation, folder scan, export, history, commands | `obx-sql`, `tauri` |
| `ui` | Entity list, grid, detail panel, SQL editor | Tauri commands only |

The two crates have no Tauri dependency, so they can be tested from the command line. If the file format ever becomes unreadable, only `obx-reader` needs to be replaced.

Stack: Rust, Tauri 2, bundled SQLite, React with TypeScript and Vite, TanStack Virtual for the grid, CodeMirror 6 for SQL. Versions are pinned during planning.

## 4. Reading the file (`obx-reader`)

### 4.1 Snapshot

Browsing and queries never read the source file directly. Only a folder scan does, for the header and schema.

1. Clone the file into the app cache directory (instant on APFS), or copy it when cloning is unavailable.
2. For a plain copy, read both LMDB meta pages before and after. If the latest transaction changed meanwhile, retry up to 3 times, then fail with a clear message.
3. Delete the snapshot when the file is closed. On startup, delete leftovers that no running instance owns.

Snapshots may hold customer data, so the directory is readable by the current user only.

**Refresh** takes a new snapshot of the same path and reopens it, keeping the selected entity, filters and SQL text.

### 4.2 Format

| Item | Layout |
|---|---|
| Container | LMDB, data version 1. Page size comes from the meta page. The valid meta page with the highest transaction ID wins. |
| Schema | Key `00000000` + `n`. `n = 0` is store metadata, `n >= 1` is one FlatBuffer per entity. |
| Entity table | Fields: 1 ID, 3 name, 4 properties |
| Property table | Fields: 3 relation target entity ID, 4 index ID, 6 name, 7 type, 8 vtable offset in records, 9 flags |
| Record key | Big-endian `0x18000000 \| entityId << 2 \| w`, then the ID. `w = 0`: 4-byte ID. `w = 1`: 8-byte ID, used from 2^32 up. |
| Index entry | Prefix `0x20000000`. Not used. |

An unknown `w` or key length is an error, never a skipped record. The spike showed that missing the 8-byte form silently hides data.

### 4.3 Safety

Every offset is bounds-checked and tree depth is limited. Corrupt input yields an error naming the entity, and other entities stay usable. A file without the LMDB signature or with an unsupported data version is rejected at open.

## 5. SQL layer (`obx-sql`)

### 5.1 Tables

Each entity becomes one read-only virtual table with the entity's name and property names. SQLite names are case-insensitive, so names that clash get a suffix such as `_2`, and the UI shows the mapping.

### 5.2 Type mapping

| ObjectBox type | SQL value | Grid display |
|---|---|---|
| Bool | 0 or 1 | `true` / `false` |
| Byte, Short, Char, Int, Long, Relation | INTEGER, honoring the unsigned flag | number |
| Unsigned Long above 2^63 - 1 | INTEGER, wraps to negative | unsigned number |
| Float, Double | REAL | number |
| String | TEXT | text |
| Date | INTEGER, milliseconds | local time, with a UTC toggle |
| DateNano | INTEGER, nanoseconds | local time, with a UTC toggle |
| Numeric vectors, string list | TEXT holding JSON | JSON |
| Byte vector, Flex, unknown types | BLOB | hex and size |
| Absent field | NULL | dimmed `NULL` |

SQL results always contain raw values, so queries stay predictable. In the SQL tab, a column that maps directly to a Date property is displayed as a date.

### 5.3 Query planning

- **By ID:** equality, ranges and ascending or descending order use the B+tree directly.
- **Joins and correlated lookups on other columns:** SQLite does not build automatic indexes for virtual tables, so the table offers its own. On the first lookup it scans the entity once and builds a sorted list of `(value hash, ID)` pairs, 16 bytes per record. SQLite re-checks every match, so hash collisions are harmless.
- **Comparison with a literal:** a plain scan. No index is built.
- **Grid equality filters:** they use bound values, so they may build a lookup index. That costs about one scan and speeds up later filters on the column.
- **Type or collation mismatch:** a plain scan, leaving conversions to SQLite.

Lookup indexes are cached per open file, up to 128 MB in total, with the least recently used evicted first. An index that would exceed the budget alone is not built. The query then runs as a scan and the UI warns that it may be slow.

SQLite writes large sorts and temporary results to disk, with a 32 MB cache per connection.

### 5.4 Read-only guarantee

- Only one statement at a time, and only if SQLite reports it as read-only.
- An authorizer rejects `ATTACH`, `DETACH` and all `PRAGMA` statements.
- Extension loading stays disabled.

## 6. Sessions and cancellation (`src-tauri`)

An open file is a session. It holds the snapshot, the schema, shared lookup indexes, and one SQLite connection for the grid and for each SQL tab. Requests run on background threads, so a slow SQL query never blocks browsing.

All logic lives in the crate `obx-app`, which has a single entry point, `App::call`, that takes a JSON request. The Tauri shell only passes requests on. The same entry point serves the tests and a development server for running the interface in a browser.

Each running query has an ID. Cancelling interrupts SQLite and sets a flag that index builds check regularly. Starting a new grid query cancels the previous one.

The requests are listed in `Request` in `crates/obx-app/src/lib.rs`.

Integers outside JavaScript's safe range are sent as strings, so large IDs and nanosecond dates keep every digit.

## 7. Scrolling large results

**Entity grid.** The first 200 rows are shown immediately. In the background the query collects only the matching IDs in order, at 8 bytes per record. That list gives the row count and lets the scrollbar jump anywhere. Visible rows are then fetched by ID.

**SQL tab.** Results have no guaranteed ID, so rows are read in order and kept. The app keeps at most 100,000 rows or 64 MB, whichever comes first, and then says so. They are read right away, so the row count is known. Export has no such limit.

**Drawing.** The grid draws only the visible rows and scrolls them itself. The usual approach, a scrolling element as high as all rows, made WebKit use 1.5 GB of graphics memory while scrolling through 700,000 rows.

**Long values.** Grid cells carry at most 300 characters, or the folded key list for JSON, plus the full size. The full value loads only when opened in the detail panel. For SQL results, this re-runs the statement up to that row, but only if a value was shortened.

## 8. User interface

Clickable mockup with synthetic data: [2026-12-24-ui-mockup.html](2026-12-24-ui-mockup.html). It sets the visual direction; this section defines the behavior.

**Layout.** Rounded panels float on a neutral background: entities on the left, a central panel with Data and SQL tabs, and a right panel for record details or query history. The top bar holds the open file, reload, quick search and History.

- **Open:** drag and drop, file dialog, file history (section 8.1) or folder scan (section 8.2).
- **Quick search (Cmd+K):** jump to an entity, saved query, recent file or export action.
- **Entity list:** search, record counts, empty entities hidden by default. In the sample file this cuts 151 entries to 43.
- **Grid:** one line per record with a type icon per column. Columns can be sorted, resized, reordered and hidden. The layout is remembered per entity.
- **JSON cells:** a string that holds a JSON object or array is shown as its top-level keys and size, such as `order_code` `items 5` `device` 303 B. Only visible rows are parsed. Values over 1 MB show their first characters instead.
- **Filters:** added from the toolbar or a column menu and shown as removable chips. Conditions depend on the type: contains, equals, not equals, greater, less, before, after, is null, is not null. Filters combine with AND. "Open as SQL" copies the current view into a SQL tab.
- **Row selection:** checkboxes select rows for export.
- **Detail panel:** all fields of a record. JSON is formatted, collapsible and searchable. Any value, or the whole record as JSON, can be copied.
- **SQL tab:** completion for tables, columns and SQL functions, run with Cmd+Enter, error position, query time, query history (section 8.3).
- **Export:** CSV and JSON (section 8.4).
- **About:** a menu entry and dialog with the version, author, license and a link to the GitHub repository.
- **Appearance:** amber accent (`#f2a62a`) with teal details, both taken from the logo in `assets/logo`, follows the system light or dark theme. The interface language is English.

### 8.1 File history

The start screen lists previously opened files, newest first. Quick search finds them too.

- Most ObjectBox files are named `data.mdb`, so each entry shows its parent folder, full path, size and last opened time. The user can give a file a label, such as "Store 12 tablet".
- Entries can be pinned, searched, revealed in Finder or removed. Removing an entry never touches the file.
- Reopening restores the last selected entity, filters and open SQL tabs.
- A file that has been moved or deleted stays in the list, marked as missing, with a "Locate" action that keeps its label and query history.
- The list keeps the 100 most recent files. Pinned and labeled files are never dropped.

### 8.2 Folder scan

"Scan folder" finds every ObjectBox database inside a folder and its subfolders. Results appear while the scan runs, and it can be stopped at any time.

- Every `*.mdb` file is a candidate, so renamed copies are found too. A file is listed only if it has the LMDB signature and a readable ObjectBox schema. Microsoft Access files, which share the extension, are left out.
- The check reads only the header and schema pages of the source file. No snapshot is made until the file is opened.
- Each result shows its path inside the folder, entity count, size and modified time. Results can be searched. Opening one adds it to the file history.
- Scanned folders and their results are remembered and shown under "Folders". "Scan again" refreshes one folder. Nothing is scanned automatically.
- Symbolic links are not followed, and `.git` and `node_modules` are skipped. Folders without read permission are skipped and counted, with their paths on request.
- Dropping a folder opens its `data.mdb` directly if it has one at the top level. Otherwise the folder is scanned.

### 8.3 Query history

Every statement run in a SQL tab is recorded, including failed and cancelled ones. A side panel, opened from the History button or with Cmd+Y, shows them newest first.

- Each entry shows the SQL text, file, time, duration, row count and status. Results are never stored.
- The panel shows the current file by default and can switch to all files. Text search covers the SQL and saved names.
- Clicking an entry previews it. It can be opened in a new SQL tab, run again or copied. Opening never runs it.
- An entry can be starred and named, which makes it a saved query.
- Running the same statement again on the same file updates the existing entry and its run count instead of adding another.
- The history keeps the 2,000 most recent entries. Starred entries are never dropped.
- Grid filters are not recorded. "Open as SQL" followed by a run is.

### 8.4 Export

Export is available for the grid, for selected rows and for SQL results. A dialog shows the options with a live preview of the first 3 rows.

| Option | CSV | JSON |
|---|---|---|
| Rows | All or filtered rows, or the selection | Same |
| Columns | Visible or all | Same |
| Dates | ISO 8601 in UTC, or the raw number | Same |
| Format | Comma, semicolon or tab; column names in the first row; UTF-8 with BOM so Excel shows Vietnamese correctly | One array (`.json`) or one object per line (`.jsonl`) |
| JSON text fields | Kept as text | Turned into objects, or kept as text. Invalid JSON always stays text. |
| NULL | Empty, while an empty string is written as `""` | `null` |
| Bytes | Base64 | Base64 |
| Large integers | All digits | Numbers with all digits |

- Values are exported in full, never the shortened text shown in the grid.
- Rows are streamed to a temporary file next to the target, then renamed, so a cancelled or failed export leaves no partial file. Progress is shown and the export can be cancelled.
- "Copy" puts the same output on the clipboard, up to 10 MB.
- The last used options are remembered.

### 8.5 Storage

Both histories, scanned folders, export options and the per-entity layouts live in one SQLite file, `app.sqlite`, in the app data directory. It is separate from the read-only query connections, so user SQL cannot reach it. If it is damaged, the app renames it, starts with an empty one and tells the user. Opening data files must never depend on it.

## 9. Privacy

The app has no telemetry and makes one kind of network request: at start, at most once a day, it asks the GitHub API for the newest release. The request contains nothing about files or queries, and the settings can switch it off. The menu can also ask at any time. The app only links to the download page and installs nothing. File and query history stay on the machine, readable by the current user only. SQL text can contain customer data, so each history can be cleared from the menu, and recording can be switched off. Logs never contain record values.

## 10. Errors

| Situation | Behavior |
|---|---|
| Not an ObjectBox or LMDB file | Explain and stay on the start screen |
| Unsupported version | Show the version found |
| Source file missing on Refresh | Keep the current snapshot open and say so |
| Not enough disk space for a copy | Show the space needed |
| Corrupt record or page | Fail that query, name the entity, keep the session |
| Folder scan finds nothing, or a folder disappears | Say so and keep the folder in the list |
| Export target not writable or disk full | Show the reason and keep the options for another try |
| Invalid SQL | Show SQLite's message at its position in the editor |
| Panic in a worker | Report the error and restart the worker |

## 11. Testing

- **Fixtures:** small databases generated by a script with the official ObjectBox Python package. They cover every type, null and empty values, 64-bit IDs, records on overflow pages, empty entities and clashing names. They contain synthetic data and are committed. `.gitignore` gets an exception for the fixtures folder.
- **Reader:** compare each fixture with the expected values written by the generator. Run corrupted copies through the reader.
- **SQL:** run the same queries on virtual tables and on plain SQLite copies, and require identical rows. Cover joins, collations, type mismatches and NULLs.
- **Admin comparison:** a manual script that compares a file with ObjectBox Admin, run when supporting a new ObjectBox version. Real customer files are used locally only.
- **App:** command tests for cancellation, refresh, limits and both histories, including pruning, missing files and a damaged `app.sqlite`. Folder scans run on a tree with renamed copies, Access files, links and unreadable folders. Exports are parsed back and compared with the source values. UI tests for filters, scrolling and JSON display.
- **Performance:** a local benchmark on a generated 700 MB file, checked against section 1.

## 12. Delivery

1. **Reader:** `obx-reader` with fixtures and tests.
2. **SQL:** `obx-sql` with lookup indexes and comparison tests.
3. **Browse:** the app with open, file history, folder scan, entity list, grid, filters, detail panel and grid export. This is the first usable version.
4. **Query:** SQL tab, completion, quick search, query history and SQL result export.
5. **Package:** release builds for all three platforms, then performance and memory checks of the whole app.

Releases are built by GitHub Actions for macOS (Apple silicon and Intel), Windows and Linux. Development and interactive testing happen on macOS; the other platforms are covered by the automated tests in CI. The builds are not signed, so macOS and Windows show a warning on first start.

**v2 candidates:** pull from an Android device through `adb`, open iOS Simulator containers, decode FlexBuffers, link to-one relations to their target record, browse many-to-many relations. Relation links wait because the sample file has no Relation properties: its entities refer to each other by UUID strings, which joins already cover.

## 13. Risks

| Risk | Mitigation |
|---|---|
| The file format is undocumented and may change | Reject unknown layouts loudly, rerun the Admin comparison per ObjectBox version, keep the reader replaceable |
| Files from older ObjectBox versions differ | Test early with files from the app versions in use |
| Webview memory exceeds the budget | Measure during step 3, before building the SQL tab |
| Slower disks | Every scan shows progress and can be cancelled |
