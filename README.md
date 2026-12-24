<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/readme-dark.svg">
    <img src="assets/logo/readme-light.svg" width="520" alt="ObjectBox Browser">
  </picture>
</p>

<p align="center">View and query ObjectBox database files on macOS, Windows and Linux.</p>

![The records of an entity with one record open](docs/screenshot.jpg)

Open a `data.mdb` file and look at the data. No Docker, no ObjectBox library, no generated model and no running app are needed. Files are opened read-only, from a private copy, so the original never changes.

## Features

- **Browse:** entities with record counts, filters, sorting, and a panel that shows a record with its JSON formatted.
- **SQL:** read-only SQLite syntax with joins across entities, completion and cancellation.
- **History:** opened files and executed queries, with labels, saved queries and search. Reopening a file restores your tabs and filters.
- **Folder scan:** finds every ObjectBox database below a folder.
- **Export:** CSV and JSON, for all, filtered or selected rows and for query results.
- **Languages:** English, Tiếng Việt, 简体中文, Русский and 日本語. Light and dark, or as the system.
- **Large files:** made for hundreds of megabytes, see [performance](#performance).

The app makes no network requests. Histories stay on your computer and can be cleared or switched off.

## Install

Download the installer for your system from [Releases](https://github.com/chungtran4078/ObjectBoxBrowser/releases). The builds are not signed yet, so the first start needs an extra step on macOS and Windows:

- **macOS 13 or later:** move the app to Applications, then run `xattr -dr com.apple.quarantine "/Applications/ObjectBox Browser.app"`.
- **Windows:** in the SmartScreen dialog, choose "More info", then "Run anyway".
- **Linux:** use the `.deb` on Ubuntu 22.04, Debian 12 or later, the `.rpm` on Fedora.

## Use

Drop a file or a folder on the window, or pass it on the command line. Shortcuts use Cmd on macOS and Ctrl elsewhere.

| Key | Action |
|---|---|
| Cmd K | Go to an entity, file, saved query or action |
| Cmd Enter | Run the query, or only the selected part |
| Cmd T, Cmd W | New SQL tab, close tab |
| Cmd Y, Ctrl H | Query history |
| Cmd E | Export |
| Cmd R | Load the file again |
| Cmd , | Settings: language, light or dark |

Every entity is a table with the names of its properties. Dates are numbers in SQL: milliseconds since 1970, or nanoseconds for `DateNano`. Lists are JSON text.

```sql
SELECT c.name, count(*) AS invoices, datetime(max(i.createdAt) / 1000, 'unixepoch') AS latest
FROM Customer c
JOIN Invoice i ON i.customerUuid = c.uuid
GROUP BY c.name
```

## Performance

Measured in the real app on an Apple M4 Pro, with a 676 MB file of 700,000 small and 120,000 large records that was already in the file cache of macOS:

| Step | Time | RAM |
|---|---|---|
| Start of the app until rows are visible | 0.3 to 0.5 s | 280 MB |
| Open a file until rows are visible | 0.05 s | 280 MB |
| Jump to the last of 700,000 rows | 0.03 s | 250 MB |
| Sort 700,000 rows | 0.2 s | 300 MB |
| Filter 700,000 rows by text | 0.15 s | 300 MB |
| Search 120,000 JSON texts | 0.2 s | 300 MB |
| Join 700,000 with 120,000 rows and group them | 0.8 s | 290 MB |
| Leave the window alone for 15 seconds | | 160 MB |

RAM is measured right after each step and includes the three helper processes of the system's web view. The app itself uses 25 to 40 MB of it. Many actions within a few seconds can push the total to about 450 MB for a moment, until the web view cleans up. The size of the file hardly matters.

`tools/app_check.py` repeats this measurement.

## Develop

Needs Rust 1.93, Node.js 26, pnpm and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```bash
pnpm install
pnpm tauri dev      # run the app
cargo test          # reader, SQL and app logic
pnpm test           # interface helpers
pnpm tauri build    # build installers for this system
```

| Folder | Content |
|---|---|
| `crates/obx-reader` | Reads the LMDB pages and FlatBuffers records of ObjectBox |
| `crates/obx-sql` | Exposes entities as SQLite virtual tables |
| `crates/obx-app` | Sessions, histories, folder scan and export |
| `src-tauri` | Window and menu |
| `src` | Interface in React |
| `tools` | Test data, benchmarks and a comparison with ObjectBox Admin |
| `docs/superpowers` | Design and implementation plan |

To publish a version, set it in `Cargo.toml` and push a tag such as `v0.1.0`. GitHub Actions builds all installers and attaches them to a draft release.

## Limits

- Data cannot be edited.
- FlexBuffers properties are shown as bytes.
- The file format of ObjectBox is not documented. It was worked out from files of ObjectBox 5 and checked against ObjectBox Admin. Unknown layouts are rejected with an error.

## License

[MIT](LICENSE), by [Chung Tran](https://github.com/chungtran4078). Not affiliated with ObjectBox Ltd.
