//! Finds out whether another program has a database open.
use std::fs::File;
use std::io::ErrorKind;
use std::path::Path;

/// Another program that uses a database.
#[derive(Debug, PartialEq)]
pub struct User {
    /// Unknown on Windows.
    pub pid: Option<u32>,
    pub name: Option<String>,
}

/// For the cases in which there is no way to tell. Better to say that a file is in use than to
/// write to it by mistake.
const UNKNOWN: User = User { pid: None, name: None };

/// None if nobody ever used the database here.
fn open(database: &Path) -> std::io::Result<Option<File>> {
    let lock = database.with_file_name("lock.mdb");
    match File::options().read(true).write(true).open(lock) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Every program that has a database open holds a lock on the `lock.mdb` next to it.
///
/// Do not call this while this process has the database open: closing the file here would release
/// the lock of the library.
#[cfg(unix)]
pub fn user_of(database: &Path) -> Option<User> {
    use std::os::fd::AsRawFd;
    let file = match open(database) {
        Ok(file) => file?,
        Err(_) => return Some(UNKNOWN),
    };
    // SAFETY: a plain structure for which zero is a valid value.
    let mut lock: libc::flock = unsafe { std::mem::zeroed() };
    lock.l_type = libc::F_WRLCK as _;
    lock.l_whence = libc::SEEK_SET as _;
    // SAFETY: only asks whether this lock would be possible.
    let answer = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETLK, &mut lock) };
    if answer != 0 {
        return Some(UNKNOWN);
    }
    if lock.l_type == libc::F_UNLCK as libc::c_short {
        return None;
    }
    let pid = u32::try_from(lock.l_pid).ok().filter(|pid| *pid > 0);
    Some(User { pid, name: pid.and_then(program) })
}

#[cfg(unix)]
fn program(pid: u32) -> Option<String> {
    let output = std::process::Command::new("ps")
        .args(["-o", "comm=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let name = path.rsplit('/').next().unwrap_or_default();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Windows has no way to ask, so this tries to take the lock for a moment.
#[cfg(windows)]
pub fn user_of(database: &Path) -> Option<User> {
    match open(database) {
        Ok(file) => file?.try_lock().is_err().then_some(UNKNOWN),
        Err(_) => Some(UNKNOWN),
    }
}
