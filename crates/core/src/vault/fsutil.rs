//! Private, flushed file and folder operations.
//!
//! On Unix every folder these functions make or find gets mode `0o700` and every file `0o600`.
//! Errors name the operation and the kind of failure, never the path.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// Mode of every folder the vault makes (Unix).
#[cfg(unix)]
const DIR_MODE: u32 = 0o700;
/// Mode of every file the vault writes (Unix).
#[cfg(unix)]
pub(crate) const FILE_MODE: u32 = 0o600;

fn io_error(op: &'static str) -> impl FnOnce(io::Error) -> Error {
    move |e| Error::Io { op, kind: e.kind() }
}

/// Creates `path` and any missing parents (`create_dir_all`), each with mode `0o700`; a folder
/// already at `path` is given mode `0o700`.
// Used outside tests from task 1.6b on (through `swap::install`); remove this when clippy
// reports it unfulfilled.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "first used outside tests by task 1.6b")
)]
pub(crate) fn create_private_dir(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        builder.mode(DIR_MODE);
        builder.create(path).map_err(io_error("create_dir"))?;
        fs::set_permissions(path, fs::Permissions::from_mode(DIR_MODE))
            .map_err(io_error("set_permissions"))?;
    }
    #[cfg(not(unix))]
    builder.create(path).map_err(io_error("create_dir"))?;
    Ok(())
}

/// Creates or truncates `path` with mode `0o600`, writes `bytes` and flushes them to disk.
/// A file already at `path` is given mode `0o600` before anything is written to it.
pub(crate) fn write_private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(FILE_MODE);
    }
    let mut file = options.open(path).map_err(io_error("open"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(FILE_MODE))
            .map_err(io_error("set_permissions"))?;
    }
    file.write_all(bytes).map_err(io_error("write"))?;
    file.sync_all().map_err(io_error("sync"))
}

/// Reads `from` whole and writes it to `to` with `write_private_file`.
pub(crate) fn copy_private_file(from: &Path, to: &Path) -> Result<()> {
    let bytes = fs::read(from).map_err(io_error("read"))?;
    write_private_file(to, &bytes)
}

/// The folder that holds `path`: `path.parent()`, or `.` when that is `None` or empty
/// (a bare name such as `mac-vault` has the parent `""`, which cannot be opened).
pub(crate) fn parent_of(path: &Path) -> PathBuf {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// Flushes a folder's entries to disk, so a rename or a new file in it survives power loss.
pub(crate) fn sync_dir(path: &Path) -> Result<()> {
    File::open(path)
        .map_err(io_error("open_dir"))?
        .sync_all()
        .map_err(io_error("sync_dir"))
}

/// Deletes `dir` so that an interruption at any point leaves `<dir>/<marker>` in place until
/// nothing else is left in `dir`: (1) every entry but the marker is deleted (a link is deleted
/// itself, never what it points to); (2) `dir` is flushed; (3) the marker is deleted, if it is
/// there; (4) `dir` itself; (5) its parent is flushed. A repair that finds the marker can
/// therefore always start the deletion again.
pub(crate) fn remove_tree_marker_last(dir: &Path, marker: &str) -> Result<()> {
    for entry in fs::read_dir(dir).map_err(io_error("read_dir"))? {
        let entry = entry.map_err(io_error("read_dir"))?;
        if entry.file_name() == marker {
            continue;
        }
        let path = entry.path();
        if entry.file_type().map_err(io_error("file_type"))?.is_dir() {
            fs::remove_dir_all(&path).map_err(io_error("remove_dir"))?;
        } else {
            fs::remove_file(&path).map_err(io_error("remove_file"))?;
        }
    }
    sync_dir(dir)?;
    match fs::remove_file(dir.join(marker)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(io_error("remove_file")(e)),
        _ => {}
    }
    fs::remove_dir(dir).map_err(io_error("remove_dir"))?;
    sync_dir(&parent_of(dir))
}
