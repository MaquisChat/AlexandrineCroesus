//! Croesus core: every rule, calculation, parser and the storage layer.
//! It has no dependency on the window toolkit.

pub mod error;
pub mod import;
pub mod ledger;
pub mod log;
pub mod money;
pub mod settings;
pub mod time;
pub mod vault;

/// The version and commit a build came from. The app and the command-line tool show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildInfo {
    pub version: &'static str,
    pub commit: &'static str,
}

/// The workspace version this crate was built as.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The version and the commit this build came from.
pub fn build_info() -> BuildInfo {
    BuildInfo {
        version: version(),
        commit: env!("CROESUS_BUILD_COMMIT"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_is_the_workspace_version() {
        assert_eq!(version(), "0.0.0");
    }
    #[test]
    fn build_info_carries_the_version_and_a_commit() {
        let info = build_info();
        assert_eq!(info.version, "0.0.0");
        assert!(!info.commit.is_empty());
        assert!(!info.commit.contains(char::is_whitespace));
    }
}
