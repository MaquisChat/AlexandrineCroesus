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

/// `create_private_dir`, then each folder it had to create flushed into the folder that holds
/// it, outermost first, so that a new folder survives a power loss together with what is later
/// flushed inside it. Returns the folders it created, outermost first; a folder already at
/// `path` gives none and is only given mode `0o700`.
pub(crate) fn create_private_dir_flushed(path: &Path) -> Result<Vec<PathBuf>> {
    let mut missing = Vec::new();
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() || is_present(ancestor)? {
            break;
        }
        missing.push(ancestor.to_path_buf());
    }
    missing.reverse();
    create_private_dir(path)?;
    for folder in &missing {
        sync_dir(&parent_of(folder))?;
    }
    Ok(missing)
}

/// Something (a folder, a file or a link) is at `path`; a path through a file is nothing.
fn is_present(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(false)
        }
        Err(e) => Err(io_error("stat")(e)),
    }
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
/// therefore always start the deletion again. A `dir` that is itself a symbolic link is
/// removed as a link, and what it points to is never read (security review, findings F19 and
/// F26).
pub(crate) fn remove_tree_marker_last(dir: &Path, marker: &str) -> Result<()> {
    if fs::symlink_metadata(dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
        fs::remove_file(dir).map_err(io_error("remove_file"))?;
        return sync_dir(&parent_of(dir));
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::testkit::assert_private;

    // Added by the review of tasks 1.1b to 1.9 (note 0010): a backup destination that `write`
    // creates is flushed into the folder that holds it, and so is each missing folder above it.
    // A flush cannot be seen from a test; the list of folders flushed can.
    #[test]
    fn each_new_folder_is_flushed_into_the_folder_that_holds_it() {
        let tmp = tempfile::tempdir().unwrap();
        let outer = tmp.path().join("a");
        let deep = outer.join("b");
        assert_eq!(
            create_private_dir_flushed(&deep).unwrap(),
            [outer.clone(), deep.clone()]
        );
        assert_private(&outer);
        assert!(create_private_dir_flushed(&deep).unwrap().is_empty());
        assert!(create_private_dir_flushed(tmp.path()).unwrap().is_empty());
    }

    // Added by the stage 1 security review (findings F19 and F26): a folder to delete that is
    // a symbolic link is the link alone; what it points to is never read or emptied.
    #[cfg(unix)]
    #[test]
    fn a_link_to_delete_is_removed_and_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("g"), b"kept").unwrap();
        std::fs::write(target.join("COMPLETE"), b"").unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        remove_tree_marker_last(&link, "COMPLETE").unwrap();
        assert!(std::fs::symlink_metadata(&link).is_err());
        assert_eq!(std::fs::read(target.join("g")).unwrap(), b"kept");
        assert!(target.join("COMPLETE").exists());
    }
}
