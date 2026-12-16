//! Tells the crate which commit it was built from.
//! The commit is CROESUS_COMMIT if set and not blank, else `git rev-parse --short=12 HEAD`,
//! else "unknown". It reaches the code as CROESUS_BUILD_COMMIT.
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?.trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

fn main() {
    println!("cargo:rerun-if-env-changed=CROESUS_COMMIT");
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        // HEAD changes when the branch changes; logs/HEAD changes on every commit.
        println!("cargo:rerun-if-changed={dir}/HEAD");
        println!("cargo:rerun-if-changed={dir}/logs/HEAD");
    }
    let commit = std::env::var("CROESUS_COMMIT")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| git(&["rev-parse", "--short=12", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=CROESUS_BUILD_COMMIT={commit}");
}
