//! The functions of `objectbox.h` that are needed here, loaded from a file at run time.
use crate::{Error, Result};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::Path;

pub(crate) type Handle = *mut c_void;

macro_rules! functions {
    ($($name:ident: fn($($argument:ty),*) $(-> $result:ty)?;)*) => {
        #[allow(non_snake_case)]
        pub struct Library {
            release: (i32, i32, i32),
            $(pub(crate) $name: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
        }

        impl Library {
            fn functions(file: &libloading::Library) -> Result<Library> {
                let missing = |_| Error::new("This file is not an ObjectBox library.");
                // SAFETY: the types below are those in `objectbox.h`. They are the same in 4.x and 5.x.
                unsafe {
                    Ok(Library {
                        release: (0, 0, 0),
                        $($name: *file
                            .get(concat!("obx_", stringify!($name), "\0").as_bytes())
                            .map_err(missing)?,)*
                    })
                }
            }
        }
    };
}

functions! {
    version: fn(*mut c_int, *mut c_int, *mut c_int);
    last_error_code: fn() -> c_int;
    last_error_message: fn() -> *const c_char;
    opt: fn() -> Handle;
    opt_directory: fn(Handle, *const c_char) -> c_int;
    opt_max_db_size_in_kb: fn(Handle, u64);
    store_open: fn(Handle) -> Handle;
    store_close: fn(Handle) -> c_int;
    txn_write: fn(Handle) -> Handle;
    txn_success: fn(Handle) -> c_int;
    txn_close: fn(Handle) -> c_int;
    cursor: fn(Handle, u32) -> Handle;
    cursor_close: fn(Handle) -> c_int;
    cursor_id_for_put: fn(Handle, u64) -> u64;
    cursor_put4: fn(Handle, u64, *const c_void, usize, c_int) -> c_int;
    cursor_get: fn(Handle, u64, *mut *const c_void, *mut usize) -> c_int;
    cursor_remove: fn(Handle, u64) -> c_int;
    cursor_count: fn(Handle, *mut u64) -> c_int;
}

/// Major versions whose functions and files were tested.
const SUPPORTED: std::ops::RangeInclusive<i32> = 4..=5;

impl Library {
    /// Loads the library. This runs its code, so it must be the included file or one that the user
    /// chose.
    pub fn load(path: &Path) -> Result<Library> {
        // SAFETY: the user trusts this file. Nothing safer is possible with a foreign library.
        let file = unsafe { libloading::Library::new(path) }
            .map_err(|error| Error::new(format!("The library cannot be loaded: {error}")))?;
        let mut library = Library::functions(&file)?;
        // The library starts threads, so it must stay in memory until the app ends.
        std::mem::forget(file);
        let (mut major, mut minor, mut patch) = (0, 0, 0);
        // SAFETY: three valid places for the results.
        unsafe { (library.version)(&mut major, &mut minor, &mut patch) };
        library.release = (major, minor, patch);
        if !SUPPORTED.contains(&major) {
            return Err(Error::new(format!(
                "Version {} of the ObjectBox library is not supported. Use version 4 or 5.",
                library.release()
            )));
        }
        Ok(library)
    }

    pub fn release(&self) -> String {
        let (major, minor, patch) = self.release;
        format!("{major}.{minor}.{patch}")
    }

    /// The last error of this thread.
    pub(crate) fn error(&self) -> Error {
        // SAFETY: the message is a C string that stays valid until the next call.
        let message = unsafe { (self.last_error_message)() };
        let message = if message.is_null() {
            "Unknown error of the ObjectBox library".to_owned()
        } else {
            unsafe { CStr::from_ptr(message) }.to_string_lossy().into_owned()
        };
        Error { code: unsafe { (self.last_error_code)() }, message }
    }

    pub(crate) fn check(&self, code: c_int) -> Result<()> {
        if code == 0 { Ok(()) } else { Err(self.error()) }
    }

    pub(crate) fn handle(&self, handle: Handle) -> Result<Handle> {
        if handle.is_null() { Err(self.error()) } else { Ok(handle) }
    }
}
