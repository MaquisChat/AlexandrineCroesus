//! One holder at a time (docs/design.md section 9.2; plan section 6, item 4).
//!
//! `<root>/vault.lock` is held for as long as a session is open. `<root>.swap.lock`, beside the
//! root, is held while a staged folder is swapped in or an interrupted swap is repaired, and
//! while an unlock checks the folder. Both are operating-system locks on an open file
//! (`File::try_lock`), so they end when the file is closed, also when the program crashes; a
//! busy lock is `Error::InUse` at once, never a wait.
//!
//! A lock file is opened with `create(true)`, never truncated and never deleted by this
//! module: a program that opened it just before a deletion would lock a file nobody else can
//! find any more. A `vault.lock` goes only with a whole folder that the swap or its repair
//! deletes, under the swap lock.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

use super::VaultPaths;
use crate::error::{Error, Result};

/// `<root>/vault.lock`, held for a session's life. Dropping it frees the vault.
#[derive(Debug)]
pub(crate) struct VaultLock {
    _file: File,
}

impl VaultLock {
    /// Takes `<root>/vault.lock`, creating the file if needed. `InUse` while another holder
    /// has it; `NotFound` when the root folder is missing.
    pub(crate) fn acquire(paths: &VaultPaths) -> Result<Self> {
        Ok(Self {
            _file: lock(&paths.lock_file())?,
        })
    }
}

/// `<root>.swap.lock`, beside the root, held while a folder is swapped in or repaired.
#[derive(Debug)]
pub(crate) struct SwapLock {
    _file: File,
}

impl SwapLock {
    /// Takes `<root>.swap.lock`, creating the file if needed. `InUse` while another holder has
    /// it; `NotFound` when the folder that holds the root is missing (it is never created).
    pub(crate) fn acquire(paths: &VaultPaths) -> Result<Self> {
        Ok(Self {
            _file: lock(&paths.sibling(".swap.lock"))?,
        })
    }
}

/// Opens `path` for writing, creating it with mode `0o600` on Unix but never truncating it,
/// and takes the exclusive lock without waiting. Only once the lock is held is the mode of a
/// file that was already there set to `0o600`, so a refused program changes nothing.
fn lock(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(super::fsutil::FILE_MODE);
    }
    let file = options.open(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => Error::NotFound,
        kind => Error::Io {
            op: "open_lock",
            kind,
        },
    })?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(Error::InUse),
        Err(TryLockError::Error(e)) => {
            return Err(Error::Io {
                op: "lock",
                kind: e.kind(),
            });
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(super::fsutil::FILE_MODE))
            .map_err(|e| Error::Io {
                op: "set_permissions",
                kind: e.kind(),
            })?;
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use crate::vault::VaultPaths;

    #[test]
    fn second_vault_lock_is_refused_until_the_first_is_dropped() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        let paths = VaultPaths::new(&root);
        std::fs::create_dir(&root).unwrap();
        let a = VaultLock::acquire(&paths).unwrap();
        assert!(matches!(VaultLock::acquire(&paths), Err(Error::InUse)));
        drop(a);
        VaultLock::acquire(&paths).unwrap();
    }

    #[test]
    fn lock_file_is_kept_and_made_private_once_held() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        let paths = VaultPaths::new(&root);
        std::fs::create_dir(&root).unwrap();
        std::fs::write(paths.lock_file(), b"x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode =
                |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            std::fs::set_permissions(paths.lock_file(), std::fs::Permissions::from_mode(0o644))
                .unwrap();
            let held = VaultLock::acquire(&paths).unwrap();
            assert_eq!(mode(&paths.lock_file()), 0o600);
            std::fs::set_permissions(paths.lock_file(), std::fs::Permissions::from_mode(0o644))
                .unwrap();
            assert!(matches!(VaultLock::acquire(&paths), Err(Error::InUse)));
            assert_eq!(
                mode(&paths.lock_file()),
                0o644,
                "a refused program changes nothing"
            );
            drop(held);
            let _swap = SwapLock::acquire(&paths).unwrap();
            assert_eq!(mode(&paths.sibling(".swap.lock")), 0o600);
        }
        drop(VaultLock::acquire(&paths).unwrap());
        assert_eq!(std::fs::read(paths.lock_file()).unwrap(), b"x");
    }

    #[test]
    fn swap_lock_needs_the_parent_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = VaultPaths::new(tmp.path().join("missing").join("vault"));
        assert!(matches!(SwapLock::acquire(&paths), Err(Error::NotFound)));
    }
}
