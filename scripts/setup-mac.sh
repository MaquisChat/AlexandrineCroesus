#!/usr/bin/env bash
# NOT YET RUN ON A MAC. Written on Linux; docs/plans/stage-0-foundations.md task 0.8 runs it for the
# first time on GitHub's Mac build machine and corrects it. Remove this notice only after it has run cleanly.
# Prepares a Mac to build Croesus. Expects Apple's command-line developer tools, rustup and Node 22.
set -euo pipefail
[ "$(uname -s)" = "Darwin" ] || { echo "setup-mac: this script is for macOS." >&2; exit 1; }
xcode-select -p >/dev/null 2>&1 || { echo "setup-mac: Apple's command-line developer tools are missing. Run: xcode-select --install" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || { echo "setup-mac: $1 is missing. $2" >&2; exit 1; }; }
need rustup "Install Rust with rustup, then run this again."
need node "Install Node 22, then run this again."
case "$(node --version)" in v22.*) ;; *) echo "setup-mac: Node 22 is needed; this machine has $(node --version)." >&2; exit 1 ;; esac
if [ "$(pnpm --version 2>/dev/null || true)" != "10.28.0" ]; then npm install --global pnpm@10.28.0; fi
install_just() {  # just 1.21.0, the version the Linux machines use, from its GitHub release, checked by SHA-256
  local target sha tmp bin=/usr/local/bin sudo=""
  case "$(uname -m)" in
    arm64) target=aarch64-apple-darwin; sha=adab0bb1707df8d4995c103a87451e00b37936550fbf1586f00a38328eb6ef48 ;;
    x86_64) target=x86_64-apple-darwin; sha=f547f5d256782b946b22fa73e0d7fdd4e7d733c637480d4c4d6fd2feca046a59 ;;
    *) echo "setup-mac: unknown processor $(uname -m)" >&2; exit 1 ;;
  esac
  if [ "$(just --version 2>/dev/null || true)" = "just 1.21.0" ]; then echo "setup-mac: just 1.21.0 is already installed"; return; fi
  tmp="$(mktemp -d)"
  curl --fail --silent --show-error --location --output "$tmp/just.tar.gz" "https://github.com/casey/just/releases/download/1.21.0/just-1.21.0-$target.tar.gz"
  echo "$sha  $tmp/just.tar.gz" | shasum -a 256 -c --quiet
  tar -xzf "$tmp/just.tar.gz" -C "$tmp" just
  [ -d "$bin" ] && [ -w "$bin" ] || sudo="sudo"
  $sudo mkdir -p "$bin"
  $sudo install -m 0755 "$tmp/just" "$bin/just"
  rm -rf "$tmp"
  echo "setup-mac: installed just 1.21.0"
}
install_just
rustup toolchain install
rustup target add aarch64-apple-darwin x86_64-apple-darwin
echo "setup-mac: done"
