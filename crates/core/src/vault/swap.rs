//! The staged folder swap and the repair of an interrupted one (docs/plan.md section 6,
//! item 3).
//!
//! Create, restore and rotation build the new vault in `<root>.rotating` (N) and put it in
//! place of `<root>` (R) with `install`, holding `<root>.swap.lock`. The old folder is renamed
//! to `<root>.old` (O) first; renaming O away, to `<root>.trash` (T) or to where it is kept, is
//! the commit. Interrupted before the commit, the repair rolls back to the old folder; after
//! it, only cleanup remains. The repair reads nothing but which of these folders exist and
//! whether R holds the marker `COMPLETE`, which N receives before it is moved.

use std::fs;
use std::io;
use std::path::Path;

use super::documents::is_document_file_name;
use super::fault;
use super::fsutil::{
    create_private_dir, parent_of, remove_tree_marker_last, sync_dir, write_private_file,
};
use super::header;
use super::lockfile::{SwapLock, VaultLock};
use super::{VaultKind, VaultPaths};
use crate::error::{Error, Result};

/// The empty file that marks a staged folder as whole. In R it means "not yet cleaned up".
pub(crate) const MARKER: &str = "COMPLETE";

/// A folder holding nothing but these names counts as empty: the lock file an unlock may have
/// left, and the file the Mac's Finder leaves in folders it has shown.
pub(crate) const IGNORED: [&str; 2] = ["vault.lock", ".DS_Store"];

/// The suffixes of N, O and T.
pub(crate) const NEW: &str = ".rotating";
pub(crate) const OLD: &str = ".old";
pub(crate) const TRASH: &str = ".trash";

/// What a repair did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repair {
    /// Nothing was interrupted (a left-over `vault.json.new` may have been removed).
    Nothing,
    /// A staged folder that was never put in place was deleted; the vault is as before.
    DiscardedUnfinished,
    /// A swap stopped before its commit was undone; the vault is as before it.
    RolledBack,
    /// A swap had committed; what it left behind was removed. The vault is the new one.
    FinishedCleanup,
}

/// `vault.json`, `vault.json.prev` or `croesus.db` is present in `root`.
pub(crate) fn holds_vault(root: &Path) -> bool {
    let paths = VaultPaths::new(root);
    [paths.header(), paths.header_prev(), paths.database()]
        .iter()
        .any(|path| fs::symlink_metadata(path).is_ok())
}

/// `root` is absent, or a folder holding nothing but `IGNORED` names. Something other than a
/// folder at `root` is not empty.
pub(crate) fn is_empty_or_absent(root: &Path) -> Result<bool> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotADirectory => return Ok(false),
        Err(e) => return Err(io_error("read_dir", e)),
    };
    for entry in entries {
        let name = entry.map_err(|e| io_error("read_dir", e))?.file_name();
        if !IGNORED.iter().any(|ignored| name == *ignored) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `FolderUnusable` when the swap cannot use the root's name, otherwise `Ok(())`. Every
/// function that takes a vault's root calls it first. In order:
/// - `reason: "name"`: the root's last part is not a name (`.`, `..`, `/` or nothing), so that
///   `<root>.rotating` and the other names would lie inside the vault, and a rename of the root
///   through it fails (security review, findings F25 and F30). Only the path is read;
/// - `reason: "link"`: R, O, N or T is a symbolic link. The swap renames these names
///   themselves, so a linked root would be renamed as a link and the folder it points to
///   emptied once the old folder is deleted (security review, findings F19 and F26). An entry
///   that cannot be read is left to the step that uses it.
///
/// It reads only the four entries, takes no lock and writes nothing.
pub(crate) fn refuse_unusable(paths: &VaultPaths) -> Result<()> {
    if paths.root().file_name().is_none() {
        return Err(Error::FolderUnusable { reason: "name" });
    }
    let names = [
        paths.root().to_path_buf(),
        paths.sibling(OLD),
        paths.sibling(NEW),
        paths.sibling(TRASH),
    ];
    for name in names {
        if fs::symlink_metadata(&name).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(Error::FolderUnusable { reason: "link" });
        }
    }
    Ok(())
}

/// In a release build, `Ok(())` at once. In a debug build, for R, O and N in turn, with
/// `header::load` (which falls back to `vault.json.prev`):
/// - the header loads and says `Real`: `RealVaultInDevBuild`;
/// - the header does not load, and the folder is R or O holding a vault (`holds_vault`), or is
///   N holding `vault.json` or `vault.json.prev`: that load's error (`HeaderCorrupt`,
///   `NotFound` for a database without a header, and so on). The kind of such a vault cannot
///   be read, so it may be real, and a debug build touches it no more than a real one;
/// - anything else (no vault there, or an invented one): on to the next folder; `Ok(())` after
///   N.
///
/// N was added by the stage 1 security review (finding F21): a create or a restore into an
/// empty folder stopped before its rename leaves a real vault in N alone, which repair row 5
/// would delete. A header that does not load was added by the same review (finding F32):
/// restore set such a vault aside, and unlock and the repair changed files inside it. N
/// without a header is let through, because N lacks its header while it is being built. It
/// takes no lock and writes nothing, so a debug build refuses before it has touched anything.
pub(crate) fn refuse_real_in_debug(paths: &VaultPaths) -> Result<()> {
    if !cfg!(debug_assertions) {
        return Ok(());
    }
    let folders = [
        (paths.clone(), true),
        (VaultPaths::new(paths.sibling(OLD)), true),
        (VaultPaths::new(paths.sibling(NEW)), false),
    ];
    for (folder, settled) in folders {
        match header::load(&folder) {
            Ok((found, _)) if found.kind == VaultKind::Real => {
                return Err(Error::RealVaultInDevBuild);
            }
            Ok(_) => {}
            Err(e) => {
                let unreadable_vault = if settled {
                    holds_vault(folder.root())
                } else {
                    [folder.header(), folder.header_prev()]
                        .iter()
                        .any(|path| fs::symlink_metadata(path).is_ok())
                };
                if unreadable_vault {
                    return Err(e);
                }
            }
        }
    }
    Ok(())
}

/// What `install` does with the folder it replaces.
pub(crate) enum OldFolder<'a> {
    /// Delete it once the new folder is in place.
    Discard,
    /// Keep it whole under this path; the folder that holds the path is created if missing.
    KeepAs(&'a Path),
}

/// Puts N in place of R. The caller holds the swap lock, has repaired any earlier swap and has
/// built N whole. In order, each step flushed before the next:
/// 1. the empty file `N/COMPLETE`; N and the parent flushed (point `swap.marker_written`);
/// 2. for `KeepAs(dest)`, the folder that holds `dest` is created; if R exists, R → O (point
///    `swap.old_renamed`);
/// 3. N → R (point `swap.new_renamed`);
/// 4. if O exists, O → T or O → `dest`: the commit (point `swap.committed`); when R was
///    absent, step 3 was the commit;
/// 5. T deleted, `R/COMPLETE` removed, R flushed.
pub(crate) fn install(paths: &VaultPaths, _held: &SwapLock, old: OldFolder<'_>) -> Result<()> {
    let root = paths.root();
    let parent = parent_of(root);
    let (new, old_dir, trash) = (paths.sibling(NEW), paths.sibling(OLD), paths.sibling(TRASH));

    write_private_file(&new.join(MARKER), b"")?;
    sync_dir(&new)?;
    sync_dir(&parent)?;
    fault::point("swap.marker_written")?;

    if let OldFolder::KeepAs(dest) = old {
        create_private_dir(&parent_of(dest))?;
    }
    if exists(root)? {
        rename(root, &old_dir)?;
        sync_dir(&parent)?;
    }
    fault::point("swap.old_renamed")?;

    rename(&new, root)?;
    sync_dir(&parent)?;
    fault::point("swap.new_renamed")?;

    if exists(&old_dir)? {
        match old {
            OldFolder::Discard => {
                rename(&old_dir, &trash)?;
                sync_dir(&parent)?;
            }
            OldFolder::KeepAs(dest) => {
                rename(&old_dir, dest)?;
                sync_dir(&parent)?;
                sync_dir(&parent_of(dest))?;
            }
        }
    }
    fault::point("swap.committed")?;

    if exists(&trash)? {
        remove_tree_marker_last(&trash, MARKER)?;
    }
    remove_file(&root.join(MARKER))?;
    sync_dir(root)
}

/// Rows 1 to 5 of the repair table, beside the root, under the swap lock. First, nothing is
/// changed unless every folder the repair would delete or move holds nothing a swap does not put
/// there (`holds_only_vault_files`): T, N, O, and R when it holds `COMPLETE` beside an O; the
/// first that holds anything else is `RepairUnclear` with `folder` `trash`, `rotating`, `old` or
/// `root` (added by the stage 1 security review, finding F29: a folder of the owner's with one
/// of these names was deleted or moved). Then row 1 (T exists: delete T) always runs, and the
/// first of these that matches:
/// 2. O exists and `R/COMPLETE` exists: the new folder is in place but not committed. R is
///    deleted marker last, O → R, N deleted if present. `RolledBack`.
/// 3. O exists and R is empty or absent: stopped between the two renames, or a roll-back of
///    row 2 stopped after it emptied R. R removed if present, O → R, N deleted if present.
///    `RolledBack`.
/// 4. O exists and R holds anything else: not a state this code makes (a copy of the vault
///    kept as `<root>.old`, for one). Nothing is changed; `RepairUnclear { folder: "old" }`.
/// 5. N exists: the build or the marker step was interrupted. N is deleted. `DiscardedUnfinished`.
///
/// Otherwise `FinishedCleanup` if row 1 deleted T, else `Nothing`. No file inside a committed
/// vault is changed: row 2 deletes only a staged folder that was never committed.
pub(crate) fn repair_siblings(paths: &VaultPaths, _held: &SwapLock) -> Result<Repair> {
    let root = paths.root();
    let (new, old_dir, trash) = (paths.sibling(NEW), paths.sibling(OLD), paths.sibling(TRASH));
    let cleaned = exists(&trash)?;
    let rolls_back = exists(&old_dir)?;
    let new_in_place = rolls_back && exists(&root.join(MARKER))?;
    for (folder, acted_on, name) in [
        (trash.as_path(), cleaned, "trash"),
        (new.as_path(), exists(&new)?, "rotating"),
        (old_dir.as_path(), rolls_back, "old"),
        (root, new_in_place, "root"),
    ] {
        if acted_on && !holds_only_vault_files(folder)? {
            return Err(Error::RepairUnclear { folder: name });
        }
    }
    if cleaned {
        remove_tree_marker_last(&trash, MARKER)?;
    }
    if rolls_back {
        if new_in_place {
            remove_tree_marker_last(root, MARKER)?;
        } else if is_empty_or_absent(root)? {
            if exists(root)? {
                remove_tree_marker_last(root, MARKER)?;
            }
        } else {
            return Err(Error::RepairUnclear { folder: "old" });
        }
        rename(&old_dir, root)?;
        sync_dir(&parent_of(root))?;
        if exists(&new)? {
            remove_tree_marker_last(&new, MARKER)?;
        }
        return Ok(Repair::RolledBack);
    }
    if exists(&new)? {
        remove_tree_marker_last(&new, MARKER)?;
        return Ok(Repair::DiscardedUnfinished);
    }
    Ok(if cleaned {
        Repair::FinishedCleanup
    } else {
        Repair::Nothing
    })
}

/// The regular files a vault folder, a staged folder, a backup or a whole copy may hold at its
/// top: the header, its kept and its new copy, the database and its journal, a backup's
/// manifest, the lock file, the swap's marker, and the file the Mac's Finder leaves in a folder
/// it has shown.
const VAULT_FILES: [&str; 9] = [
    "vault.json",
    "vault.json.prev",
    "vault.json.new",
    "croesus.db",
    "croesus.db-journal",
    "manifest.json",
    "vault.lock",
    MARKER,
    FINDER_FILE,
];

/// The file the Mac's Finder leaves in a folder it has shown (one of `IGNORED`). A backup may
/// hold it too (`backup::holds_only_listed`).
pub(crate) const FINDER_FILE: &str = ".DS_Store";

/// Whether `folder` holds nothing but what a vault folder, a staged folder, a backup or a whole
/// copy holds: the regular files `VAULT_FILES`, and a folder `vault` holding only regular files
/// named as `DocumentStore::put` names them, with or without `.partial` (an interrupted `put`
/// leaves that until the next unlock sweeps it), and the Finder's file. Links are not followed
/// and count as something else; so does anything at `folder` that is not a folder. Nothing at
/// `folder` holds nothing: `true`. The repair deletes or moves a folder only when this holds,
/// and `backup::delete` deletes a folder that is not a backup only when this holds (added by
/// the stage 1 security review, findings F15, F28 and F29); rotation, which discards the old
/// vault folder whole, starts only when the vault folder passes it (finding F18), and restore
/// otherwise keeps that folder whole. A later stage that puts another file or folder in the
/// vault folder adds it here.
pub(crate) fn holds_only_vault_files(folder: &Path) -> Result<bool> {
    match fs::symlink_metadata(folder) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(io_error("stat", e)),
    }
    for entry in fs::read_dir(folder).map_err(|e| io_error("read_dir", e))? {
        let entry = entry.map_err(|e| io_error("read_dir", e))?;
        let kind = entry.file_type().map_err(|e| io_error("file_type", e))?;
        let name = entry.file_name();
        let allowed = match name.to_str() {
            Some(name) if kind.is_file() => VAULT_FILES.contains(&name),
            Some("vault") if kind.is_dir() => holds_only_document_files(&entry.path())?,
            _ => false,
        };
        if !allowed {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The folder `vault` of `holds_only_vault_files`: regular files only, each a document file
/// (with or without `.partial`) or the Finder's file.
fn holds_only_document_files(folder: &Path) -> Result<bool> {
    for entry in fs::read_dir(folder).map_err(|e| io_error("read_dir", e))? {
        let entry = entry.map_err(|e| io_error("read_dir", e))?;
        let is_file = entry
            .file_type()
            .map_err(|e| io_error("file_type", e))?
            .is_file();
        let named = entry.file_name().to_str().is_some_and(|name| {
            name == FINDER_FILE
                || is_document_file_name(name.strip_suffix(".partial").unwrap_or(name))
        });
        if !(is_file && named) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Rows 6 and 7 of the repair table, inside the root, under the vault's own lock:
/// 6. `R/COMPLETE` exists: the swap committed and left its marker. It is removed;
///    `FinishedCleanup`.
/// 7. `R/vault.json.new` exists: a header write stopped before its rename. It is removed.
///
/// Returns row 6's result when it matched, else `Nothing`.
pub(crate) fn repair_in_root(paths: &VaultPaths, _held: &VaultLock) -> Result<Repair> {
    let root = paths.root();
    let mut result = Repair::Nothing;
    let marker = root.join(MARKER);
    if exists(&marker)? {
        remove_file(&marker)?;
        sync_dir(root)?;
        result = Repair::FinishedCleanup;
    }
    let stale = paths.header_new();
    if exists(&stale)? {
        remove_file(&stale)?;
        sync_dir(root)?;
    }
    Ok(result)
}

/// Finishes or undoes a swap that was interrupted, as far as the files show it. In order: a
/// root the swap can use (`refuse_unusable`); a debug build refuses a real vault
/// (`refuse_real_in_debug`); the swap lock (busy: `InUse`);
/// the repair beside the root; and, if the root holds a vault, its own lock (busy: `InUse`) and
/// the repair inside it. Returns the first of the two results that is not `Nothing`. Files
/// inside a vault are changed only under that vault's lock, so a program that is told
/// `vault.in_use` has changed nothing in it.
pub fn repair_interrupted(paths: &VaultPaths) -> Result<Repair> {
    refuse_unusable(paths)?;
    refuse_real_in_debug(paths)?;
    let swap_lock = SwapLock::acquire(paths)?;
    let outside = repair_siblings(paths, &swap_lock)?;
    let inside = if holds_vault(paths.root()) {
        let vault_lock = VaultLock::acquire(paths)?;
        repair_in_root(paths, &vault_lock)?
    } else {
        Repair::Nothing
    };
    Ok(if outside != Repair::Nothing {
        outside
    } else {
        inside
    })
}

fn io_error(op: &'static str, e: io::Error) -> Error {
    Error::Io { op, kind: e.kind() }
}

/// Something (a folder, a file or a link) is at `path`.
pub(crate) fn exists(path: &Path) -> Result<bool> {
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
        Err(e) => Err(io_error("stat", e)),
    }
}

fn rename(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to).map_err(|e| io_error("rename", e))
}

fn remove_file(path: &Path) -> Result<()> {
    fs::remove_file(path).map_err(|e| io_error("remove_file", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::Path;

    use crate::error::Error;
    use crate::vault::VaultPaths;
    use crate::vault::lockfile::{SwapLock, VaultLock};
    // Used only by the tests that need a debug build (failure points, refusing a real vault),
    // so that a release build of the tests has no unused item either.
    #[cfg(debug_assertions)]
    use crate::vault::{VaultKind, header::Header, testkit::k_header};

    /// `paths` of a root that does not exist yet, inside a new temporary folder.
    fn fresh() -> (tempfile::TempDir, VaultPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = VaultPaths::new(tmp.path().join("vault"));
        (tmp, paths)
    }

    /// Writes `dir/name`, making `dir` first when it is missing.
    fn put(dir: &Path, name: &str, bytes: &[u8]) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), bytes).unwrap();
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    /// Every file in `dir` with its bytes (the tests make no folders inside these).
    fn listing(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().into_string().unwrap();
                (name, std::fs::read(entry.path()).unwrap())
            })
            .collect()
    }

    /// The file these tests put in a folder the repair deletes or moves: a name a vault folder
    /// holds, as the repair acts only on such folders (security review, finding F29).
    const G: &str = "croesus.db";

    /// No N, O, T or R/COMPLETE is left.
    fn assert_nothing_left(paths: &VaultPaths) {
        for gone in [
            paths.sibling(".rotating"),
            paths.sibling(".old"),
            paths.sibling(".trash"),
            paths.root().join("COMPLETE"),
        ] {
            assert!(!gone.exists(), "{}", gone.display());
        }
    }

    /// `repair_siblings`, then `VaultLock::acquire` and `repair_in_root`; the first result that
    /// is not `Nothing`.
    #[cfg(debug_assertions)]
    fn both(paths: &VaultPaths, lock: &SwapLock) -> Repair {
        let outside = repair_siblings(paths, lock).unwrap();
        let held = VaultLock::acquire(paths).unwrap();
        let inside = repair_in_root(paths, &held).unwrap();
        if outside != Repair::Nothing {
            outside
        } else {
            inside
        }
    }

    #[test]
    fn emptiness_ignores_the_lock_file_and_finder_files() {
        let (_tmp, paths) = fresh();
        let root = paths.root();
        assert!(is_empty_or_absent(root).unwrap());
        std::fs::create_dir(root).unwrap();
        assert!(is_empty_or_absent(root).unwrap());
        put(root, "vault.lock", b"");
        put(root, ".DS_Store", b"");
        assert!(is_empty_or_absent(root).unwrap());
        put(root, "g", b"");
        assert!(!is_empty_or_absent(root).unwrap());

        for name in ["vault.json", "vault.json.prev", "croesus.db"] {
            let (_tmp, paths) = fresh();
            put(paths.root(), name, b"");
            assert!(holds_vault(paths.root()), "{name}");
        }
        let (_tmp, paths) = fresh();
        put(paths.root(), "g", b"");
        assert!(!holds_vault(paths.root()));
    }

    #[test]
    fn install_into_absent_or_empty_root() {
        let roots: [Option<&[&str]>; 3] = [None, Some(&[]), Some(&[".DS_Store"])];
        for names in roots {
            let (_tmp, paths) = fresh();
            put(&paths.sibling(".rotating"), "g", b"new");
            if let Some(names) = names {
                std::fs::create_dir(paths.root()).unwrap();
                for name in names {
                    put(paths.root(), name, b"");
                }
            }
            let lock = SwapLock::acquire(&paths).unwrap();
            install(&paths, &lock, OldFolder::Discard).unwrap();
            assert_eq!(read(&paths.root().join("g")), "new", "{names:?}");
            assert_nothing_left(&paths);
        }
    }

    #[test]
    fn install_replaces_root() {
        let (_tmp, paths) = fresh();
        put(paths.root(), "g", b"old");
        put(&paths.sibling(".rotating"), "g", b"new");
        let lock = SwapLock::acquire(&paths).unwrap();
        install(&paths, &lock, OldFolder::Discard).unwrap();
        assert_eq!(read(&paths.root().join("g")), "new");
        assert_nothing_left(&paths);

        let (tmp, paths) = fresh();
        let dest = tmp.path().join("kept").join("set-aside");
        put(paths.root(), "g", b"old");
        put(&paths.sibling(".rotating"), "g", b"new");
        let lock = SwapLock::acquire(&paths).unwrap();
        install(&paths, &lock, OldFolder::KeepAs(&dest)).unwrap();
        assert_eq!(read(&paths.root().join("g")), "new");
        assert_eq!(read(&dest.join("g")), "old");
        assert_nothing_left(&paths);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn interrupted_swap_ends_old_or_new() {
        for (point, expect, repair) in [
            ("swap.marker_written", "old", Repair::DiscardedUnfinished),
            ("swap.old_renamed", "old", Repair::RolledBack),
            ("swap.new_renamed", "old", Repair::RolledBack),
            ("swap.committed", "new", Repair::FinishedCleanup),
        ] {
            let (_tmp, paths) = fresh();
            put(paths.root(), G, b"old");
            put(&paths.sibling(".rotating"), G, b"new");
            let lock = SwapLock::acquire(&paths).unwrap();
            crate::vault::fault::arm(point);
            let result = install(&paths, &lock, OldFolder::Discard);
            assert!(
                matches!(result, Err(Error::InjectedFault { point: p }) if p == point),
                "{point}: {result:?}"
            );
            assert_eq!(both(&paths, &lock), repair, "{point}");
            assert_eq!(
                std::fs::read_to_string(paths.root().join(G)).unwrap(),
                expect,
                "{point}"
            );
            for gone in [
                paths.sibling(".rotating"),
                paths.sibling(".old"),
                paths.sibling(".trash"),
                paths.root().join("COMPLETE"),
            ] {
                assert!(!gone.exists(), "{point}: {}", gone.display());
            }
            assert_eq!(both(&paths, &lock), Repair::Nothing, "{point}");
        }
    }

    #[test]
    fn repair_finishes_a_roll_back_that_was_cut_short() {
        for finder_file in [false, true] {
            let (_tmp, paths) = fresh();
            put(&paths.sibling(".old"), G, b"old");
            put(&paths.sibling(".rotating"), G, b"new");
            std::fs::create_dir(paths.root()).unwrap();
            if finder_file {
                put(paths.root(), ".DS_Store", b"");
            }
            let lock = SwapLock::acquire(&paths).unwrap();
            assert_eq!(
                repair_siblings(&paths, &lock).unwrap(),
                Repair::RolledBack,
                "{finder_file}"
            );
            assert_eq!(read(&paths.root().join(G)), "old");
            assert!(!paths.sibling(".old").exists());
            assert!(!paths.sibling(".rotating").exists());
        }
    }

    #[test]
    fn repair_refuses_an_unclear_state() {
        let (_tmp, paths) = fresh();
        put(paths.root(), "g", b"present");
        put(&paths.sibling(".old"), "g", b"old");
        let root_before = listing(paths.root());
        let old_before = listing(&paths.sibling(".old"));
        let lock = SwapLock::acquire(&paths).unwrap();
        assert!(matches!(
            repair_siblings(&paths, &lock),
            Err(Error::RepairUnclear { folder: "old" })
        ));
        assert_eq!(listing(paths.root()), root_before);
        assert_eq!(listing(&paths.sibling(".old")), old_before);
    }

    // Added by the stage 1 security review (finding F29): a folder of the owner's that happens to
    // have a name the swap uses was deleted (`<root>.trash`, `<root>.rotating`) or moved into
    // place (`<root>.old`), and a copy kept as `<root>.old` locked the vault with no hint why.
    #[test]
    fn repair_touches_no_folder_it_did_not_make() {
        // Each case: the folder beside a root holding a vault, the files in it (name, text), and
        // the folder the error names.
        type Files = &'static [(&'static str, &'static str)];
        let cases: [(&str, Files, &str); 5] = [
            (".trash", &[("notes.txt", "kept")], "trash"),
            (".rotating", &[("notes.txt", "kept")], "rotating"),
            (".old", &[("notes.txt", "kept")], "old"),
            // A copy of the vault kept beside it.
            (
                ".old",
                &[("vault.json", "copy"), ("croesus.db", "copy")],
                "old",
            ),
            // A vault-shaped staged folder that also holds something else.
            (
                ".rotating",
                &[("croesus.db", "new"), ("notes.txt", "kept")],
                "rotating",
            ),
        ];
        for (suffix, files, folder) in cases {
            let (_tmp, paths) = fresh();
            put(paths.root(), "vault.json", b"present");
            let beside = paths.sibling(suffix);
            for (name, bytes) in files {
                put(&beside, name, bytes.as_bytes());
            }
            let root_before = listing(paths.root());
            let beside_before = listing(&beside);
            let lock = SwapLock::acquire(&paths).unwrap();
            let result = repair_siblings(&paths, &lock);
            assert!(
                matches!(result, Err(Error::RepairUnclear { folder: f }) if f == folder),
                "{suffix} {files:?}: {result:?}"
            );
            assert_eq!(listing(paths.root()), root_before, "{suffix} {files:?}");
            assert_eq!(listing(&beside), beside_before, "{suffix} {files:?}");
        }

        // A folder of the owner's named `<root>.old` with no vault in the root is not moved there.
        let (_tmp, paths) = fresh();
        put(&paths.sibling(".old"), "notes.txt", b"kept");
        let lock = SwapLock::acquire(&paths).unwrap();
        assert!(matches!(
            repair_siblings(&paths, &lock),
            Err(Error::RepairUnclear { folder: "old" })
        ));
        assert!(!paths.root().exists());
        assert_eq!(read(&paths.sibling(".old").join("notes.txt")), "kept");

        // A file, not a folder, named `<root>.trash` stays.
        let (_tmp, paths) = fresh();
        put(paths.root(), "vault.json", b"present");
        std::fs::write(paths.sibling(".trash"), b"kept").unwrap();
        let lock = SwapLock::acquire(&paths).unwrap();
        assert!(matches!(
            repair_siblings(&paths, &lock),
            Err(Error::RepairUnclear { folder: "trash" })
        ));
        assert_eq!(read(&paths.sibling(".trash")), "kept");

        // What a swap's own trash folder may hold is still deleted: a vault folder's files, an
        // unswept document file, the Finder's file.
        let (_tmp, paths) = fresh();
        put(paths.root(), "vault.json", b"present");
        let trash = paths.sibling(".trash");
        for name in [
            "vault.json",
            "vault.json.prev",
            "croesus.db",
            "vault.lock",
            ".DS_Store",
        ] {
            put(&trash, name, b"old");
        }
        let document = format!("{}.age", "0".repeat(32));
        put(&trash.join("vault"), &document, b"old");
        put(&trash.join("vault"), &format!("{document}.partial"), b"old");
        let lock = SwapLock::acquire(&paths).unwrap();
        assert_eq!(
            repair_siblings(&paths, &lock).unwrap(),
            Repair::FinishedCleanup
        );
        assert!(!trash.exists());
    }

    #[test]
    fn repair_removes_a_stale_new_header_only_under_the_vault_lock() {
        let (_tmp, paths) = fresh();
        put(paths.root(), "vault.json.new", b"left by a header write");
        let lock = SwapLock::acquire(&paths).unwrap();
        assert_eq!(repair_siblings(&paths, &lock).unwrap(), Repair::Nothing);
        assert!(paths.header_new().exists());
        let held = VaultLock::acquire(&paths).unwrap();
        assert_eq!(repair_in_root(&paths, &held).unwrap(), Repair::Nothing);
        assert!(!paths.header_new().exists());
    }

    #[test]
    fn repair_is_refused_while_another_holder_swaps() {
        let (_tmp, paths) = fresh();
        let _held = SwapLock::acquire(&paths).unwrap();
        assert!(matches!(repair_interrupted(&paths), Err(Error::InUse)));
    }

    /// Every file under `dir`, at any depth, with its bytes; a link is listed as its target.
    #[cfg(unix)]
    fn tree(dir: &Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
        use std::os::unix::ffi::OsStringExt;
        let mut found = BTreeMap::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                for (path, bytes) in tree(&entry.path()) {
                    found.insert(Path::new(&entry.file_name()).join(path), bytes);
                }
            } else if kind.is_symlink() {
                let target = std::fs::read_link(entry.path()).unwrap();
                found.insert(entry.file_name().into(), target.into_os_string().into_vec());
            } else {
                found.insert(
                    entry.file_name().into(),
                    std::fs::read(entry.path()).unwrap(),
                );
            }
        }
        found
    }

    // Added by the stage 1 security review (findings F19 and F26): a root that is a symbolic
    // link was renamed itself by the swap, and the folder it points to emptied, after the
    // commit; the new recovery key was never returned and every later unlock failed.
    #[cfg(unix)]
    #[test]
    fn a_root_that_is_a_link_is_refused_before_anything_is_touched() {
        use std::os::unix::fs::symlink;

        use crate::vault::backup::{self, Credential};
        use crate::vault::testkit::{P1, P2, new_vault, t0};
        use crate::vault::{
            KdfParams, Passphrase, VaultKind, create_at, peek, recover_at, test_recovery_key,
            unlock_at,
        };

        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("elsewhere").join("target");
        std::fs::create_dir(tmp.path().join("elsewhere")).unwrap();
        let (s, rk) = new_vault(&target);
        let from = backup::create(&s, &tmp.path().join("b"), t0())
            .unwrap()
            .path;
        s.lock();
        let link = tmp.path().join("link");
        symlink(&target, &link).unwrap();
        let paths = VaultPaths::new(&link);
        let before = tree(&target);
        let refused = |result: crate::error::Result<()>| {
            matches!(result, Err(Error::FolderUnusable { reason: "link" }))
        };
        let p1 = Passphrase::new(P1);
        assert!(refused(unlock_at(&paths, &p1, t0()).map(drop)), "unlock");
        assert!(
            refused(recover_at(&paths, &rk, &Passphrase::new(P2), t0()).map(drop)),
            "recover"
        );
        assert!(refused(test_recovery_key(&paths, &rk)), "test_recovery_key");
        assert!(refused(peek(&paths).map(drop)), "peek");
        assert!(
            refused(backup::restore(&from, &paths, Credential::Passphrase(&p1), t0()).map(drop)),
            "restore"
        );
        assert!(refused(repair_interrupted(&paths).map(drop)), "repair");
        assert_eq!(tree(&target), before);
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        for suffix in [".swap.lock", ".old", ".rotating", ".trash", ".snapshots"] {
            assert!(
                std::fs::symlink_metadata(paths.sibling(suffix)).is_err(),
                "{suffix}"
            );
        }

        // A new vault through a link to an empty folder.
        let empty = tmp.path().join("empty");
        std::fs::create_dir(&empty).unwrap();
        let link = tmp.path().join("link2");
        symlink(&empty, &link).unwrap();
        let paths = VaultPaths::new(&link);
        let created = create_at(&paths, &p1, VaultKind::Invented, KdfParams::FLOOR, t0());
        assert!(refused(created.map(drop)), "create");
        assert!(tree(&empty).is_empty());
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert!(std::fs::symlink_metadata(paths.sibling(".swap.lock")).is_err());

        // A link in place of a folder the swap names beside the root is refused as well.
        for suffix in [".old", ".rotating", ".trash"] {
            let (_tmp, paths) = fresh();
            let (s, _rk) = new_vault(paths.root());
            s.lock();
            symlink(&empty, paths.sibling(suffix)).unwrap();
            let before = tree(paths.root());
            assert!(refused(unlock_at(&paths, &p1, t0()).map(drop)), "{suffix}");
            assert_eq!(tree(paths.root()), before, "{suffix}");
            assert!(
                std::fs::symlink_metadata(paths.sibling(suffix))
                    .unwrap()
                    .is_symlink()
            );
        }
    }

    /// The names in `dir`, sorted.
    fn names(dir: &Path) -> Vec<std::ffi::OsString> {
        let mut found: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        found.sort();
        found
    }

    // Added by the stage 1 security review (findings F25 and F30): a root whose last part is
    // not a name (`.`, `..`) gave the swap's names inside the vault itself (`..rotating`,
    // `..swap.lock`, `..snapshots`), where a rename through it then failed.
    #[test]
    fn a_root_without_a_name_is_refused_before_anything_is_touched() {
        use crate::vault::backup::{self, Credential};
        use crate::vault::testkit::{P1, P2, new_vault, t0};
        use crate::vault::{Passphrase, peek, recover_at, test_recovery_key, unlock_at};

        let (tmp, paths) = fresh();
        let (s, rk) = new_vault(paths.root());
        let from = backup::create(&s, &tmp.path().join("b"), t0())
            .unwrap()
            .path;
        s.lock();
        let sub = paths.root().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let before = (names(paths.root()), names(&sub), names(tmp.path()));
        // The vault's own folder, named through a folder inside it.
        let unnamed = VaultPaths::new(sub.join(".."));
        assert_eq!(unnamed.root().file_name(), None);
        let refused = |result: crate::error::Result<()>| {
            matches!(result, Err(Error::FolderUnusable { reason: "name" }))
        };
        let p1 = Passphrase::new(P1);
        assert!(refused(unlock_at(&unnamed, &p1, t0()).map(drop)), "unlock");
        assert!(
            refused(recover_at(&unnamed, &rk, &Passphrase::new(P2), t0()).map(drop)),
            "recover"
        );
        assert!(
            refused(test_recovery_key(&unnamed, &rk)),
            "test_recovery_key"
        );
        assert!(refused(peek(&unnamed).map(drop)), "peek");
        assert!(
            refused(backup::restore(&from, &unnamed, Credential::Passphrase(&p1), t0()).map(drop)),
            "restore"
        );
        assert!(refused(repair_interrupted(&unnamed).map(drop)), "repair");
        assert_eq!(
            (names(paths.root()), names(&sub), names(tmp.path())),
            before
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_debug_build_repairs_nothing_in_a_real_vault() {
        let real = Header {
            kind: VaultKind::Real,
            ..k_header()
        }
        .to_json();

        let (_tmp, paths) = fresh();
        put(paths.root(), "vault.json", &real);
        put(&paths.sibling(".rotating"), "g", b"new");
        assert!(matches!(
            repair_interrupted(&paths),
            Err(Error::RealVaultInDevBuild)
        ));
        assert_eq!(read(&paths.sibling(".rotating").join("g")), "new");
        assert!(!paths.sibling(".swap.lock").exists());

        let (_tmp, paths) = fresh();
        put(&paths.sibling(".old"), "vault.json", &real);
        put(&paths.sibling(".rotating"), "g", b"new");
        let old_before = listing(&paths.sibling(".old"));
        let new_before = listing(&paths.sibling(".rotating"));
        assert!(matches!(
            repair_interrupted(&paths),
            Err(Error::RealVaultInDevBuild)
        ));
        assert_eq!(listing(&paths.sibling(".old")), old_before);
        assert_eq!(listing(&paths.sibling(".rotating")), new_before);
        assert!(!paths.root().exists());
        assert!(!paths.sibling(".swap.lock").exists());

        // An invented vault staged in place of a real one, not committed: the real one is
        // still read, so the roll-back that would move it is not done either.
        let (_tmp, paths) = fresh();
        put(paths.root(), "vault.json", &k_header().to_json());
        put(paths.root(), "COMPLETE", b"");
        put(&paths.sibling(".old"), "vault.json", &real);
        let root_before = listing(paths.root());
        let old_before = listing(&paths.sibling(".old"));
        assert!(matches!(
            repair_interrupted(&paths),
            Err(Error::RealVaultInDevBuild)
        ));
        assert_eq!(listing(paths.root()), root_before);
        assert_eq!(listing(&paths.sibling(".old")), old_before);
        assert!(!paths.sibling(".swap.lock").exists());

        // Added by the stage 1 security review (finding F21): a real vault staged alone in N, as
        // a create or a restore into an empty folder leaves it when stopped before its rename.
        // Row 5 deleted it; neither the repair nor a new vault in its place touches it now.
        let (_tmp, paths) = fresh();
        put(&paths.sibling(".rotating"), "vault.json", &real);
        put(&paths.sibling(".rotating"), "croesus.db", b"staged");
        let new_before = listing(&paths.sibling(".rotating"));
        assert!(matches!(
            repair_interrupted(&paths),
            Err(Error::RealVaultInDevBuild)
        ));
        let created = crate::vault::create_at(
            &paths,
            &crate::vault::Passphrase::new(crate::vault::testkit::P1),
            VaultKind::Invented,
            crate::vault::KdfParams::FLOOR,
            crate::vault::testkit::t0(),
        );
        assert!(matches!(created, Err(Error::RealVaultInDevBuild)));
        assert_eq!(listing(&paths.sibling(".rotating")), new_before);
        assert!(!paths.root().exists());
        assert!(!paths.sibling(".swap.lock").exists());
    }
}
