#!/usr/bin/env bash
# First ran cleanly on GitHub's Mac build machine on 2026-12-16 (note 0009).
# Prepares a Mac to build Croesus. Expects Apple's command-line developer tools, rustup and Node 22.
# On a standard (not administrator) account, such as the owner's build account (docs/build-on-my-mac.md),
# just and pnpm go into ~/.cargo/bin, which rustup has already put on the PATH (note 0009, 2026-12-17).
set -euo pipefail
[ "$(uname -s)" = "Darwin" ] || { echo "setup-mac: this script is for macOS." >&2; exit 1; }
xcode-select -p >/dev/null 2>&1 || { echo "setup-mac: Apple's command-line developer tools are missing. Run: xcode-select --install" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || { echo "setup-mac: $1 is missing. $2" >&2; exit 1; }; }
need rustup "Install Rust with rustup, then run this again."
need node "Install Node 22, then run this again."
case "$(node --version)" in v22.*) ;; *) echo "setup-mac: Node 22 is needed; this machine has $(node --version)." >&2; exit 1 ;; esac
user_bin="$HOME/.cargo/bin"
install_pnpm() {  # pnpm 10.28.0: into npm's own folder when this account may write there, else beside rustup's tools
  local prefix
  if [ "$(pnpm --version 2>/dev/null || true)" = "10.28.0" ]; then echo "setup-mac: pnpm 10.28.0 is already installed"; return; fi
  prefix="$(npm prefix --global)"
  if [ -w "$prefix/lib/node_modules" ] || { [ ! -e "$prefix/lib/node_modules" ] && [ -w "$prefix" ]; }; then
    npm install --global pnpm@10.28.0
  else
    npm install --global --prefix "$HOME/.cargo/pnpm-10.28.0" pnpm@10.28.0
    mkdir -p "$user_bin"
    ln -sf "$HOME/.cargo/pnpm-10.28.0/bin/pnpm" "$user_bin/pnpm"
  fi
  [ "$(pnpm --version)" = "10.28.0" ] || { echo "setup-mac: pnpm 10.28.0 is not the pnpm on the PATH" >&2; exit 1; }
  echo "setup-mac: installed pnpm 10.28.0"
}
install_pnpm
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
  if [ -d "$bin" ] && [ -w "$bin" ]; then :
  elif sudo -n true 2>/dev/null; then sudo="sudo"
  else bin="$user_bin"
  fi
  $sudo mkdir -p "$bin"
  $sudo install -m 0755 "$tmp/just" "$bin/just"
  rm -rf "$tmp"
  [ "$(just --version)" = "just 1.21.0" ] || { echo "setup-mac: just 1.21.0 is not the just on the PATH" >&2; exit 1; }
  echo "setup-mac: installed just 1.21.0 in $bin"
}
install_just
rustup toolchain install
rustup target add aarch64-apple-darwin x86_64-apple-darwin
echo "setup-mac: done"
