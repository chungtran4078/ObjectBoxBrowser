//! A database that is open for writing.
use crate::library::{Handle, Library};
use crate::{Error, Result};
use std::collections::HashMap;
use std::ffi::{CString, c_int};
use std::path::Path;

/// The library returns this if a record does not exist. It is not a failure.
const NOT_FOUND: c_int = 404;

pub struct Store<'a> {
    library: &'a Library,
    handle: Handle,
}

#[derive(Clone, Copy)]
pub enum Mode {
    Insert = 2,
    Update = 3,
}

impl Library {
    /// Opens the `data.mdb` in a folder with the schema that it contains. `max_kb` replaces the
    /// usual size limit of 1 GB.
    pub fn open(&self, folder: &Path, max_kb: Option<u64>) -> Result<Store<'_>> {
        let folder = folder.to_str().and_then(|text| CString::new(text).ok());
        let folder = folder.ok_or_else(|| Error::new("The path contains unusual characters."))?;
        // SAFETY: `store_open` frees the options, also after an error.
        unsafe {
            let options = self.handle((self.opt)())?;
            self.check((self.opt_directory)(options, folder.as_ptr()))?;
            if let Some(max_kb) = max_kb {
                (self.opt_max_db_size_in_kb)(options, max_kb);
            }
            let handle = self.handle((self.store_open)(options))?;
            Ok(Store { library: self, handle })
        }
    }
}

impl Store<'_> {
    /// Waits for other writers. Until the transaction ends, nobody else can write.
    pub fn write(&self) -> Result<Transaction<'_>> {
        // SAFETY: the store is open as long as it is borrowed.
        let handle = self.library.handle(unsafe { (self.library.txn_write)(self.handle) })?;
        Ok(Transaction { library: self.library, handle, cursors: HashMap::new() })
    }

    /// For tests that call other functions of the library.
    #[doc(hidden)]
    pub fn handle(&self) -> *mut std::ffi::c_void {
        self.handle
    }
}

impl Drop for Store<'_> {
    fn drop(&mut self) {
        // SAFETY: transactions borrow the store, so none is left.
        unsafe { (self.library.store_close)(self.handle) };
    }
}

/// Undone when dropped without `commit`.
pub struct Transaction<'a> {
    library: &'a Library,
    handle: Handle,
    /// By entity ID.
    cursors: HashMap<u32, Handle>,
}

impl Transaction<'_> {
    fn cursor(&mut self, entity: u32) -> Result<Handle> {
        if let Some(cursor) = self.cursors.get(&entity) {
            return Ok(*cursor);
        }
        // SAFETY: the transaction is open.
        let cursor = unsafe { (self.library.cursor)(self.handle, entity) };
        let cursor = self.library.handle(cursor)?;
        self.cursors.insert(entity, cursor);
        Ok(cursor)
    }

    /// The record as it is stored now, including earlier changes of this transaction.
    pub fn get(&mut self, entity: u32, id: i64) -> Result<Option<Vec<u8>>> {
        let cursor = self.cursor(entity)?;
        let (mut data, mut size) = (std::ptr::null(), 0);
        // SAFETY: the bytes are valid until the next change, and they are copied right away.
        unsafe {
            match (self.library.cursor_get)(cursor, id as u64, &mut data, &mut size) {
                NOT_FOUND => Ok(None),
                code => {
                    self.library.check(code)?;
                    Ok(Some(std::slice::from_raw_parts(data.cast::<u8>(), size).to_vec()))
                }
            }
        }
    }

    pub fn count(&mut self, entity: u32) -> Result<u64> {
        let cursor = self.cursor(entity)?;
        let mut count = 0;
        // SAFETY: a valid cursor and a valid place for the result.
        self.library.check(unsafe { (self.library.cursor_count)(cursor, &mut count) })?;
        Ok(count)
    }

    /// The ID for a new record. `wanted` is refused if the entity assigns IDs itself.
    pub fn new_id(&mut self, entity: u32, wanted: Option<i64>) -> Result<i64> {
        let cursor = self.cursor(entity)?;
        // SAFETY: a valid cursor.
        let id = unsafe { (self.library.cursor_id_for_put)(cursor, wanted.unwrap_or(0) as u64) };
        if id == 0 { Err(self.library.error()) } else { Ok(id as i64) }
    }

    /// Stores a record. The library does **not** check whether `data` is a valid record with this
    /// ID, so the caller must have done that.
    pub fn put(&mut self, entity: u32, id: i64, data: &[u8], mode: Mode) -> Result<()> {
        let cursor = self.cursor(entity)?;
        let (bytes, size) = (data.as_ptr().cast(), data.len());
        // SAFETY: the library copies `size` bytes.
        self.library.check(unsafe {
            (self.library.cursor_put4)(cursor, id as u64, bytes, size, mode as c_int)
        })
    }

    /// Returns false if the record does not exist.
    pub fn remove(&mut self, entity: u32, id: i64) -> Result<bool> {
        let cursor = self.cursor(entity)?;
        // SAFETY: a valid cursor.
        match unsafe { (self.library.cursor_remove)(cursor, id as u64) } {
            NOT_FOUND => Ok(false),
            code => self.library.check(code).map(|()| true),
        }
    }

    pub fn commit(mut self) -> Result<()> {
        self.close_cursors();
        let handle = std::mem::replace(&mut self.handle, std::ptr::null_mut());
        // SAFETY: this also closes the transaction. `drop` sees a null pointer, which is allowed.
        self.library.check(unsafe { (self.library.txn_success)(handle) })
    }

    fn close_cursors(&mut self) {
        for (_, cursor) in self.cursors.drain() {
            // SAFETY: cursors must be closed before their transaction.
            unsafe { (self.library.cursor_close)(cursor) };
        }
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        self.close_cursors();
        // SAFETY: closing a write transaction undoes it. Null is allowed.
        unsafe { (self.library.txn_close)(self.handle) };
    }
}
