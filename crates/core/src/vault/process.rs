//! Memory dumps off, and the check that they are (docs/design.md section 9.3: "crash output
//! carries a code location only; memory dumps are disabled"). The command-line tool calls
//! `harden_process` at the start of `main`; the app will do the same (stage 3, task 3.3).

use crate::error::{Error, Result};

/// Sets the core-file size limit to zero, both the soft and the hard limit, so that a crash
/// writes no memory image to disk and nothing later in the process can raise it again. A
/// failure is `Error::Io { op: "setrlimit", kind }`. Does nothing where there is no such limit
/// (not Unix).
#[allow(unsafe_code)]
pub fn harden_process() -> Result<()> {
    #[cfg(unix)]
    {
        let none = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: setrlimit only reads the one rlimit behind the pointer, a local, fully
        // initialised value that lives until the call returns.
        if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &none) } != 0 {
            return Err(Error::Io {
                op: "setrlimit",
                kind: std::io::Error::last_os_error().kind(),
            });
        }
    }
    Ok(())
}

/// The soft core-file size limit of this process (`libc::RLIM_INFINITY` when there is none),
/// or `None` when the call fails or there is no such limit (not Unix).
#[allow(unsafe_code)]
pub fn core_dump_limit() -> Option<u64> {
    #[cfg(unix)]
    {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: getrlimit only writes the one rlimit behind the pointer, a local, fully
        // initialised value that lives until the call returns.
        if unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut limit) } != 0 {
            return None;
        }
        // `rlim_t` is a 64-bit unsigned number on Linux and on the Mac.
        Some(limit.rlim_cur)
    }
    #[cfg(not(unix))]
    {
        None
    }
}
