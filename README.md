<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/readme-dark.svg">
    <img src="assets/logo/readme-light.svg" width="520" alt="ObjectBox Browser">
  </picture>
</p>

<p align="center">View, query and edit ObjectBox database files on macOS, Windows and Linux.</p>

![The records of an entity with one record open](docs/screenshot.jpg)

Open a `data.mdb` file, look at the data, and change it with a double-click. No Docker, no generated model and no running app are needed. The app works on a private copy, so the original does not change until you review your changes and apply them.

## Features

- **Browse:** entities with record counts, filters, sorting, and a panel that shows a record with its JSON formatted.
- **SQL:** SQLite syntax with joins across entities, completion and cancellation. `UPDATE` proposes changes, which you review like any other.
- **History:** opened files and executed queries, with labels, saved queries and search. Reopening a file restores your tabs and filters.
- **Editing:** double-click a value to change it, add and delete records. Changes are reviewed first, and the file is backed up. See [edit records](#edit-records).
- **Folder scan:** finds every ObjectBox database below a folder.
- **Export:** CSV and JSON, for all, filtered or selected rows and for query results.
- **Languages:** English, Tiếng Việt, 简体中文, Русский and 日本語. Light and dark, or as the system.
- **New versions:** a note next to the settings links to the download page. Nothing is downloaded or installed on its own.
- **Large files:** made for hundreds of megabytes, see [performance](#performance).

The app makes one kind of network request: once a day, it asks GitHub for the number of the newest version. It sends nothing about your files, and you can switch this off in the settings. Histories stay on your computer and can be cleared or switched off.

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
| Double-click | Switch on editing and change this value |
| Delete | Delete the selected records, or the one clicked last. On macOS also the backspace key |
| Right-click | Set one value for all selected records, update with SQL, or delete |
| Enter, Cmd Z | While editing: change the value clicked last, take back the last change |
| Cmd , | Settings: language, light or dark, check for updates, backups, ObjectBox library |

Every entity is a table with the names of its properties. Dates are numbers in SQL: milliseconds since 1970, or nanoseconds for `DateNano`. Lists are JSON text.

```sql
SELECT c.name, count(*) AS invoices, datetime(max(i.createdAt) / 1000, 'unixepoch') AS latest
FROM Customer c
JOIN Invoice i ON i.customerUuid = c.uuid
GROUP BY c.name
```

`UPDATE` is the only statement that changes something. It does not write to the file: the records it would change are added to the other changes, see below. To start from a finished statement, right-click a value and choose "Update with SQL".

```sql
UPDATE Customer
SET name = trim(name)
WHERE name LIKE ' %'
```

## Edit records

1. Double-click a value in the table. This switches on editing for the open file, and the top bar changes its color.
2. Change values, add records, or delete and duplicate selected ones. The Delete key and the menu on right-click also delete, and `UPDATE` in an SQL tab changes many records at once. To give many records the same value, tick them, right-click a value and choose "Edit selected". An entity without records has the button "Add record".
3. Choose "Review" to see every change, then "Apply". Nothing is written before that.
4. "Editing" in the top bar switches editing off again.

- **ObjectBox library:** changes are written by ObjectBox's own library, so that indexes, unique values and relations stay correct. Version 5.3.2 comes with the app. To use another one, download version 4 or 5 from [objectbox-c](https://github.com/objectbox/objectbox-c/releases) and choose the file `libobjectbox` in the settings. Viewing, queries and export do not use it.
- **Backups:** the file is copied before every change. The newest 5 copies per file are kept and can be restored from the settings.
- **Files in use:** close the app that has the file open first, or write the changes to a copy.
- **Conflicts:** if a record was changed in the file in the meantime, nothing is written until you have loaded the file again.
- **Emulators:** a file on an Android emulator or a device has to be copied to this computer and back.
- **Read-only:** entities with ObjectBox Sync or time series IDs, Flex properties, and links between many records on both sides.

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

Needs Rust 1.93, Node.js 26, pnpm, Python 3 and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```bash
pnpm install
pnpm tauri dev      # run the app
cargo test          # reader, SQL and app logic
pnpm test           # interface helpers
pnpm tauri build    # build installers for this system
```

`pnpm tauri dev` and `pnpm tauri build` first run `tools/get_objectbox.py`. It downloads the ObjectBox library from ObjectBox's release page, checks it and puts it into `src-tauri/objectbox`. It is not part of this repository.

After a change of dependencies, run `python3 tools/make_licenses.py` and commit the result.

| Folder | Content |
|---|---|
| `crates/obx-reader` | Reads the LMDB pages and FlatBuffers records of ObjectBox |
| `crates/obx-sql` | Exposes entities as SQLite virtual tables |
| `crates/obx-writer` | Writes records with the ObjectBox library |
| `crates/obx-app` | Sessions, histories, folder scan, export, and checks and backups for editing |
| `src-tauri` | Window and menu |
| `src` | Interface in React |
| `tools` | Test data, benchmarks, the list of licenses and a comparison with ObjectBox Admin |
| `docs/superpowers` | Design and implementation plan |

To publish a version, set it in `Cargo.toml` and push a tag such as `v0.1.0`. GitHub Actions builds all installers and attaches them to a draft release.

## Limits

- Editing was tested with ObjectBox 4.0 and 5.3. Keep your own copy of important files.
- FlexBuffers properties are shown as bytes.
- The file format of ObjectBox is not documented. It was worked out from files of ObjectBox 5 and checked against ObjectBox Admin. Unknown layouts are rejected with an error.

## License

[MIT](LICENSE), by [Chung Tran](https://github.com/chungtran4078). Not affiliated with ObjectBox Ltd.

The installers also contain the ObjectBox library. It is not open source: the [ObjectBox Binary License](https://objectbox.io/0209-ob-binary-license/) applies to it, not the MIT License.

The app contains other open source software. [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) has its licenses. It comes with every installer. To read it in the app, open "About ObjectBox Browser" in the menu bar and choose "Show licenses".
