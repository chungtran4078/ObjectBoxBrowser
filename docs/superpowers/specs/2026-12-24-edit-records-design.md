# Edit Records: Design

- Date: 2026-12-24
- Author: Chung Tran <chungtran4078@gmail.com>
- Status: Approved. Built for v0.1.1, with the differences in section 14
- Extends: [ObjectBox Browser: Design](2026-12-24-objectbox-browser-design.md)

## 1. Goal

Let a developer add, change and delete records of a `data.mdb` file on this computer, without breaking the database or losing data by accident.

The app stays a viewer by default. Editing is switched on per file, changes are collected and reviewed first, and only the official ObjectBox library writes to the file.

### Success criteria

| Criterion | Target |
|---|---|
| Files opened without edit mode | Never written to, as today |
| After applying changes | Queries on indexed and unique properties in the real app return the right records |
| A change fails | Nothing is written, and the message names the record and the reason |
| The record changed in the file after it was opened | Reported as a conflict, never overwritten |
| Fields that were not edited | Same value as before, including types the app cannot display |
| Before every write to an existing file | A backup exists |

### Out of scope

- Writing to an Android emulator or to a device. The user copies the file with `adb`. Files of the iOS Simulator are on the Mac's disk, so they are in scope.
- `INSERT`, `UPDATE` and `DELETE` in the SQL tab. SQL stays read-only. (`UPDATE` was added later, see section 14.)
- Changing the schema, or creating a database.
- Entities that use ObjectBox Sync or time series IDs.
- Editing Flex properties and many-to-many links.
- Changing one column of many records at once.

## 2. Evidence

Tried on 2026-12-24 with temporary databases, `libobjectbox` 5.3.2 and macOS. The code was thrown away.

| Question | Result |
|---|---|
| Can the library open a file without the model? | Yes. It uses the schema stored in the file. |
| Are indexes kept up to date? | Yes. After an update, an app with the model found the record by its new string and number, and no longer by the old ones. |
| Are unique values enforced? | Yes, with error 10201 that names the property. |
| Can several changes be undone together? | Yes. After a failed third change, the first two were gone too. |
| Does the library check the record bytes? | **No.** It stored random bytes and a record with the wrong ID without an error. The random record made the entity unreadable. |
| What happens to to-one relations when the target is deleted? | ObjectBox sets them to 0, so **other records change too**. |
| Can a new record have any ID? | No. Without the self-assignable flag, an ID beyond the sequence is refused. |
| Entities with Sync enabled? | The library without Sync refuses to write them. |
| Is a clone made while holding the write transaction consistent? | Yes, before and during the changes. |
| Can we tell that another program has the file open? | Yes on macOS, from the lock on `lock.mdb`, with the process ID. |
| Can we write while another process has the file open? | Yes in one test between two Mac processes. The other process saw the new data at its next query. |

Not tested yet: a real app in the iOS Simulator, files from ObjectBox versions before 5, Windows, Linux, vector indexes and many-to-many links. Section 10 covers them.

## 3. Approach

| Option | Verdict |
|---|---|
| **Official library writes, own reader reads** | Chosen. Indexes, unique checks and relations are handled by the code that defines them. |
| Own LMDB writer in Rust | Rejected. The index format and its string hash are unknown. A mistake would give wrong query results in the user's app without any error. |
| Library for reading and writing | Rejected. Viewing would then need the library, and gains nothing. |

### 3.1 Where the library comes from

**The app ships the library**, version 5.3.2, since 2026-12-25. Before that, users had to get it themselves.

It is under the [ObjectBox Binary License](https://objectbox.io/0209-ob-binary-license/), not under an open source license. The license allows using the library "in creating Applications" (2a) and speaks of applications with which it "is bundled or packaged" (10). The README of [objectbox-c](https://github.com/objectbox/objectbox-c) asks to include its third-party notices when an application is distributed with it. What stays open: the license excludes competitors, and ObjectBox alone decides who is one. It can also be changed or ended. Written permission from ObjectBox would settle this.

What follows from the license:

- The file is used unchanged and stays a separate file. macOS gets the universal one for both chips.
- `THIRD_PARTY_LICENSES.txt` names the license and contains the third-party notices.
- The library is not in the repository. `tools/get_objectbox.py` downloads it from ObjectBox's release page when the app is built, with a fixed version and checksum. The app itself never downloads it.

Users can choose another library of version 4.x or 5.x in the settings, for example an older one for an older app:

1. The dialog shows which library is used, and links to the ObjectBox download page.
2. Loading a library runs its code, so only the included one is loaded without a choice of the user.
3. The path is stored in the settings. If the file is missing later, the dialog appears and offers the included library.

The automated tests of section 10 pass with 4.0.2 and 5.3.2. Other major versions are refused with a message. Libraries with Sync are accepted, but synced entities stay read-only.

## 4. Architecture

```
 grid and record panel --> change set (interface)
                                | check_changes / apply_changes
                           obx-app: edit.rs
                      checks, backup, conflicts, result
                                |
                           obx-writer --loads at run time--> libobjectbox
                                |
                          source data.mdb --> new snapshot --> obx-reader
```

| Unit | Responsibility |
|---|---|
| `crates/obx-writer` (new) | Loads the library with `libloading`, wraps the few C functions needed, and encodes records with the `flatbuffers` crate. The only crate that can write to a database. |
| `crates/obx-reader` | Also reads the entity flags (field 11), the relation target (field 3), and the raw bytes of a field |
| `crates/obx-app/src/edit.rs` (new) | Parses input, checks the change set, and runs the steps in section 6 |
| `crates/obx-app/src/backup.rs` (new) | Makes, lists, restores and deletes backups |
| `src` | Edit mode, pending changes and the review dialog |

Viewing does not depend on `obx-writer`. The library is loaded only when changes are applied.

### 4.1 Requests

| Request | Purpose |
|---|---|
| `library`, `set_library` | Path, version and state of the library |
| `check_changes` | Check a change set and return problems, warnings and old and new values. Writes nothing. |
| `apply_changes` | Run section 6, with progress events |
| `backups`, `restore_backup`, `delete_backup`, `delete_backups` | Section 7 |

A change set is a list of:

```json
{ "key": "c1", "entity": 3, "action": "update", "id": "42", "set": [[5, "new text"], [7, null]] }
{ "key": "c2", "entity": 3, "action": "insert", "id": null, "from": "42", "set": [[5, "text"]] }
{ "key": "c3", "entity": 3, "action": "delete", "id": "43", "set": [] }
```

`set` has pairs of a column position and a value. `from` names the record that a new one is a copy of. The interface turns dates into numbers, because it knows the time zone that is shown. Values are always text or `null`, and Rust parses them by property type, so large integers never pass through a JavaScript number. A change set holds at most 10,000 changes.

## 5. What can be edited

| Type | Input |
|---|---|
| Bool | true, false |
| Byte, Short, Char, Int, Long | Whole number within the range of the type, honoring the unsigned flag |
| Float, Double | Finite number |
| String | Any text. Empty text and `NULL` are different values. |
| Date, DateNano | Date and time in the zone shown in the grid, or the raw number |
| Relation | ID of the target record. 0 means none. A missing target is a warning. |
| Numeric vectors, string list | JSON array |
| Byte vector | Hex |
| Flex | Read-only, kept as it is |
| ID | Read-only. For a new record it can be typed only if the property has the self-assignable flag. |

Any field except the ID can be set to `NULL`, which leaves it out of the record. ObjectBox does not store whether the app's code accepts `NULL`, so new records show `NULL` for every field that was not filled in, and the review dialog says that the app may read it as 0 or empty.

**Read-only entities.** Shown with a lock icon and the reason:

- Sync is enabled (entity flag 2).
- The ID has a companion property (property flag 16384), as used by time series.

**Unknown property types.** Records of such an entity can be deleted but not updated, because the unknown field cannot be copied safely.

### 5.1 Encoding an update

A FlatBuffers record cannot be changed in place when a text gets longer, so the whole record is rebuilt:

1. Copy every field that was not edited as raw bytes.
2. Write the edited fields from the parsed input.
3. Decode the result with `obx-reader` and compare every field with the intended value. Any difference stops the whole operation.

Step 3 is required, because the library accepts damaged records.

Data of properties that were removed from the schema is dropped, as it is when the app itself saves the record.

## 6. Applying changes

### 6.1 To the open file

1. **Prepare.** Parse, encode and check all changes. Check that the folder is writable and has space for the backup.
2. **Look for other users of the file.** If another program has it open, show its name and ask again (section 6.3). This happens before the library opens the file, because closing `lock.mdb` in our process would release the library's own lock.
3. **Open** the store without a model, and start a write transaction. No other program can write from here on. The library creates `lock.mdb` next to the file if it is missing, and it stays there, as after any use by ObjectBox.
4. **Look for conflicts.** Compare the definition of each affected entity, and the stored bytes of each record to update or delete, with the snapshot the user was looking at. Any difference cancels the operation and lists the records.
5. **Back up** `data.mdb` as a clone, or as a copy where cloning is unavailable. The write transaction keeps it consistent.
6. **Write** deletes, then updates, then inserts, so that a deleted unique value can be used again.
7. **Stop at the first error** and roll back. The message names the entity, the record and the reason.
8. **Commit** and close the store.
9. **Verify.** Take a new snapshot, read every changed record with `obx-reader` and compare it. A difference is shown together with the location of the backup.
10. **Show** the new snapshot, keeping the entity, filters and sort order, and select the first changed record.

It can be cancelled until step 8. Two operations on the same file never run at once.

**Unique properties that replace.** With property flag 32768, saving a record silently deletes another one with the same value. The number of records is compared before and after each such write. An unexpected number rolls everything back and explains why.

**Size limit.** ObjectBox opens files up to 1 GB unless the app sets another limit. The default is kept, so that a file does not grow beyond what the app can open. For a file above 900 MB, the limit is its size plus 10%.

### 6.2 To a copy, and files with another name

The library can only open a file named `data.mdb` in a folder. So "Save as a copy" and files with other names work on a temporary folder next to the target:

1. Clone the snapshot into the folder as `data.mdb`.
2. Run steps 3 to 9 there. There is no other user, so no conflict can occur.
3. Rename the result to the target name.

When the target is the open file itself, its transaction number and size are compared once more right before renaming, and it is backed up. A cancelled or failed run leaves the target as it was.

After "Save as a copy", the app offers to open the copy. The changes stay pending in the original.

### 6.3 When an app is using the file

Writing is allowed after a second confirmation, for apps in the iOS Simulator and desktop apps. LMDB is made for several processes, and one test confirmed it. The dialog says that:

- The app sees the changes at its next query. Its live queries, such as `query.watch()`, are not notified.
- The app may overwrite the changes with older objects it holds in memory.
- Closing the app first is safer.

Where the check is not possible, the warning is always shown.

**Condition for release:** the test with a real Flutter app in the iOS Simulator (section 10) must pass. If it does not, editing a file in use is blocked instead.

## 7. Backups

- Kept in `backups` in the app data folder, readable by the current user only. They can contain customer data.
- The newest 5 per file are kept. An operation that was cancelled or rolled back deletes its own backup. One that fails verification keeps it.
- File history has "Backups" for each file: date, size, and the number of changes that followed. A backup can be opened like any file, shown in Finder, restored or deleted.
- **Restore** is refused while another program has the file open. It backs up the current state first, then replaces the file in one step.
- Settings show the total size and can delete all backups.

## 8. Interface

**Edit mode.** A double-click on a cell switches it on for the open file and edits that cell. An entity without records has the button "Add record" instead. The command palette can switch it on too. It is always off when a file is opened. With edit mode on, the bar has a clearly different color and the button "Editing", which switches it off.

**Grid**

- Double-click edits a cell, and with edit mode on also Enter. A single click opens the record panel after 0.3 s, because the panel could cover the cell before the second click. Enter keeps the value, Escape drops it. Long text and JSON open in the record panel instead.
- Invalid input stays in the editor, with the reason below it.
- The toolbar gets "Add record", "Duplicate" and "Delete". Delete works on the selected rows. Duplicate copies all fields except the ID.
- New records are listed above the grid until they are applied, because their place in the sort order is not known.
- Changed cells, new and deleted records are marked with a color and an icon or strikethrough, never by color alone.

**Record panel.** Each editable field has an edit button and a "Set to NULL" button. JSON is checked while typing, but invalid JSON is allowed in a text property, with a note.

**Pending bar.** Shown below the grid while there are changes: "3 changed, 1 new, 2 deleted", with "Discard" and "Review". Cmd+Z takes back the last pending change. Filters, sorting, SQL and export keep using the data in the file, and the bar says so.

**Review dialog**

- Old and new value of each change, grouped by entity.
- Warnings: missing relation targets, `NULL` fields in new records, and for deletes how many records in which entities refer to the record and will lose that reference.
- Target: "This file" or "Save as a copy…".
- "Apply 6 changes" is not the default button when something is deleted.

Refreshing, closing the file or quitting with pending changes asks first. Pending changes are not saved to disk.

All texts exist in the five languages of the app, and new Rust messages get translations in `src/i18n/errors.ts`.

## 9. Errors

| Situation | Behavior |
|---|---|
| Library missing, wrong version or not loadable | Explain, open the library dialog, keep the changes |
| Folder not writable | Offer "Save as a copy" |
| Not enough space for the backup | Show the space needed. Nothing is written without a backup. |
| Unique value already used | Name the property and the record that was being saved |
| Conflict | List the records. "Reload" takes a new snapshot and keeps the changes that still fit. |
| Database full | Roll back and explain the limit |
| Verification fails | Show the records and offer to restore the backup |
| Crash during writing | LMDB keeps the last committed state |

In all cases except success, the pending changes stay.

## 10. Testing

**Fixtures.** `tools/make_fixtures.py` gets a database with string and number indexes, unique properties with both conflict rules, to-one and many-to-many relations, a vector index and a synced entity.

**Automated**

- *Encoder:* rebuild every record of all fixtures without changes and with each field changed, then compare all fields. Reject values out of range.
- *Writer:* add, change and delete, then query by index **through the library** and compare with a full scan.
- *Rollback:* fail at every position of a change set. The file content must be the same as before.
- *Conflicts:* change a record, delete a record and change the schema between opening and applying.
- *Backups:* pruning, restore, and a full disk.
- *Interface:* change set, undo, validation messages, and prompts for unsaved changes.
- *No writes without edit mode:* the checksum of the source stays the same after every other request.

Tests that need the library use the path in `OBX_LIBRARY`, and report that they were skipped if it is not set. CI gets the library with `tools/get_objectbox.py` and always runs them.

**By hand before the release**

1. A Flutter app in the iOS Simulator: edit while it is closed, while it is open and idle, and while it writes all the time.
2. The same with a file copied to an Android emulator and back.
3. Files written by ObjectBox 2, 3 and 4: edit, then open them with an app that still uses that version.
4. Vector search and many-to-many links after changing and deleting records.
5. Editing on Windows and Linux.

If a case fails, that kind of file or entity becomes read-only in the first release.

## 11. Changes to existing rules

The project now promises that nothing writes to a user's database. When this feature is built, these places change:

- `CLAUDE.md`: "Read-only unless edit mode is on. Only `obx-writer` may write to a user's database, and only from `apply_changes` and `restore_backup`."
- `README.md`: the introduction and the limitation "Data cannot be edited".
- The first design: "Out of scope for v1" and the architecture diagram.

Restoring a backup replaces the whole file and does not use the library. It is the only other way a source file is written.

## 12. Delivery

1. **Writer:** `obx-writer`, fixtures and tests. No visible change.
2. **Apply:** checks, conflicts, backups and requests in `obx-app`.
3. **Interface:** edit mode, pending changes, review dialog, library dialog and backups.
4. **Release check:** the tests by hand in section 10, then the documents in section 11.

## 13. Risks

| Risk | Mitigation |
|---|---|
| ObjectBox objects to the included library | Remove `objectbox/` from the resources in `tauri.conf.json`. The dialog then asks for a file again. |
| A newer library changes the file so that an older app cannot open it | Test 3 in section 10, and backups |
| The library crashes and takes the app down | The transaction protects the file. Move the writer to its own process if it happens in practice. |
| Users edit a file while their app overwrites it | Warning, conflict check, backup |
| Backups fill the disk | 5 per file, size shown in Settings. On macOS, clones share space with the original. |

## 14. State of v0.1.1

**Tested:** the automated tests of section 10 and `tools/app_check.py` in the real window, on macOS with ObjectBox 4.0.2 and 5.3.2.

**Not tested yet:** the tests by hand 1 to 4 of section 10. CI runs the automated tests on Windows and Linux.

**Different from the design**

| Section | Built |
|---|---|
| 6.3 | A file that another program has open is not written to, because the condition for release is not met: there was no iOS Simulator to test with. The user can close the program or write to a copy. The request keeps `force`, so only `src/Review.tsx` changes once the test has passed. |
| 6.1 | After applying, the grid stays where it was. The first changed record is not selected. |
| 7 | All backups are in one list in the settings, not in the menu of each file. |
| 8 | Long text and JSON are edited in a larger field at the cell, not in the record panel. |
| 8 | Loading the file again, also after restoring a backup, keeps the pending changes, so it does not ask. It compares the records, says how many are different now, and marks their changes in the review. |
| 2 | Added: `UPDATE` in the SQL tab, which also changes one column of many records at once. SQLite works out the new values on the snapshot, and they become pending changes. The connection for it can only collect them, at most 10,000 records, and refuses `INSERT`, `DELETE` and new IDs. |
| 8 | Added: the Delete key, and a menu on right-click that deletes a record or opens an `UPDATE` with its current value. For ticked rows it also sets one value for all of them (`set_value`). |
| 6.2, 7 | Added: a file that a copy replaces is backed up too, a damaged file can be replaced by its backup, and a backup itself cannot be changed. |
