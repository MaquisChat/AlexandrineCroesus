//! Named failure points for tests (debug builds only).
//!
//! A test arms one point on its own thread; the next time the vault code passes that point on
//! that thread, it returns `Error::InjectedFault` and the point is disarmed. Release builds
//! carry no failure points: there `point` always returns `Ok(())`.

#[cfg(debug_assertions)]
use std::cell::Cell;

use crate::error::Result;

/// Every failure point, in the order the vault code passes them.
#[cfg(debug_assertions)]
pub const ALL_POINTS: &[&str] = &[
    "header.new_written",
    "header.prev_copied",
    "header.renamed",
    "migrate.applied_uncommitted",
    "swap.marker_written",
    "swap.old_renamed",
    "swap.new_renamed",
    "swap.committed",
    "create.staged_built",
    "document.file_written",
    "backup.database_copied",
    "backup.documents_copied",
    "backup.manifest_written",
    "restore.staged_built",
    "rotate.database_exported",
    "rotate.documents_reencrypted",
    "rotate.header_written",
];

#[cfg(debug_assertions)]
thread_local! {
    static ARMED: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// Makes `point` fail the next time this thread passes it. It fires once, then disarms.
#[cfg(debug_assertions)]
pub fn arm(point: &'static str) {
    ARMED.with(|armed| armed.set(Some(point)));
}

/// Disarms this thread's point, if one is armed.
#[cfg(debug_assertions)]
pub fn disarm() {
    ARMED.with(|armed| armed.set(None));
}

/// `Err(Error::InjectedFault { point: name })` if this thread armed `name`, which disarms it.
#[cfg(debug_assertions)]
pub(crate) fn point(name: &'static str) -> Result<()> {
    ARMED.with(|armed| {
        if armed.get() == Some(name) {
            armed.set(None);
            return Err(crate::error::Error::InjectedFault { point: name });
        }
        Ok(())
    })
}

/// Release builds carry no failure points.
#[cfg(not(debug_assertions))]
#[inline]
pub(crate) fn point(_name: &'static str) -> Result<()> {
    Ok(())
}
