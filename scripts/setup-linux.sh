#!/usr/bin/env bash
# Prepares an Ubuntu 24.04 machine to build and test Croesus.
# Every command in this file was run on Ubuntu 24.04 on 2026-12-11 and again on 2026-12-16, and worked.
# Add nothing here that has not been run and seen to work. Safe to run twice.
# It does not install Rust, Node or pnpm: it stops with a message if one is missing.
set -euo pipefail
need() { command -v "$1" >/dev/null 2>&1 || { echo "setup-linux: $1 is missing. $2" >&2; exit 1; }; }
need rustup "Install Rust with rustup, then run this again."
need node "Install Node 22, then run this again."
need pnpm "Install pnpm 10.28.0 (npm install --global pnpm@10.28.0), then run this again."
case "$(node --version)" in v22.*) ;; *) echo "setup-linux: Node 22 is needed; this machine has $(node --version)." >&2; exit 1 ;; esac
# The audit tools below are the x86-64 builds; no Arm build has been run here yet (note 0006).
case "$(uname -m)" in
  x86_64) ;;
  *) echo "setup-linux: this script has only been run on x86-64 machines; this one is $(uname -m)." >&2
     echo "setup-linux: use an x86-64 machine, or add the Arm downloads after running them (note 0006 lists them)." >&2
     exit 1 ;;
esac
if [ "$(id -u)" -eq 0 ]; then SUDO=""; else SUDO="sudo"; fi
$SUDO apt-get update
$SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev \
  libssl-dev pkg-config build-essential xvfb webkit2gtk-driver tesseract-ocr tesseract-ocr-fra \
  file curl just
install_tool() {  # name, version, address, SHA-256, path of the program inside the archive
  local name="$1" version="$2" url="$3" sha="$4" inside="$5" tmp
  if [ -x "/usr/local/bin/$name" ] && "/usr/local/bin/$name" --version 2>/dev/null | grep -q " $version\$"; then
    echo "setup-linux: $name $version is already installed"
    return
  fi
  tmp="$(mktemp -d)"
  curl --fail --silent --show-error --location --output "$tmp/archive" "$url"
  echo "$sha  $tmp/archive" | sha256sum --check --quiet
  tar -xzf "$tmp/archive" -C "$tmp"
  $SUDO install -m 0755 "$tmp/$inside" "/usr/local/bin/$name"
  rm -rf "$tmp"
  echo "setup-linux: installed $name $version"
}
install_tool cargo-deny 0.22.0 \
  "https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.0/cargo-deny-0.22.0-x86_64-unknown-linux-musl.tar.gz" \
  98c56e6a408bfa5c3c60744b6015aaa6aa08f743fdeb88386d06fca035bb1786 \
  cargo-deny-0.22.0-x86_64-unknown-linux-musl/cargo-deny
install_tool cargo-audit 0.23.0 \
  "https://github.com/rustsec/rustsec/releases/download/cargo-audit%2Fv0.23.0/cargo-audit-x86_64-unknown-linux-musl-v0.23.0.tgz" \
  4f01c74ed84b2dffd0b1d37012a62cdf2a92c96e25bdf8eec7fcc0d4d3eb7811 \
  cargo-audit-x86_64-unknown-linux-musl-v0.23.0/cargo-audit
echo "setup-linux: done"
