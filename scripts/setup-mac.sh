#!/usr/bin/env bash
# NOT YET RUN ON A MAC. Written on Linux; docs/plans/stage-0-foundations.md task 0.8 runs it for the
# first time on GitHub's Mac build machine and corrects it. Remove this notice only after it has run cleanly.
# Prepares a Mac to build Croesus. Expects Apple's command-line developer tools, rustup, Node 22 and Homebrew.
set -euo pipefail
[ "$(uname -s)" = "Darwin" ] || { echo "setup-mac: this script is for macOS." >&2; exit 1; }
xcode-select -p >/dev/null 2>&1 || { echo "setup-mac: Apple's command-line developer tools are missing. Run: xcode-select --install" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || { echo "setup-mac: $1 is missing. $2" >&2; exit 1; }; }
need rustup "Install Rust with rustup, then run this again."
need node "Install Node 22, then run this again."
case "$(node --version)" in v22.*) ;; *) echo "setup-mac: Node 22 is needed; this machine has $(node --version)." >&2; exit 1 ;; esac
if [ "$(pnpm --version 2>/dev/null || true)" != "10.28.0" ]; then npm install --global pnpm@10.28.0; fi
command -v just >/dev/null 2>&1 || brew install just
rustup toolchain install
rustup target add aarch64-apple-darwin x86_64-apple-darwin
echo "setup-mac: done"
