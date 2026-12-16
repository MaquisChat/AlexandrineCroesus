#!/usr/bin/env bash
# Keeps the network inside crates/core/src/net/ (docs/design.md section 9, note 0006). Fails when:
#  - a networking library is in the dependency graph of any workspace crate, with every feature
#    on, for Linux or either kind of Mac (Mac-only build dependencies are judged by `just audit`,
#    because cargo tree on Linux leaves them out);
#  - a crate other than croesus-app depends on the window toolkit, for any platform at all;
#  - a source file or build script outside crates/core/src/net/ names socket code, a networking
#    library, name lookup, starts another program (only core's build script may, to ask git for
#    the commit), uses #[path] or include!, or switches off the lints in clippy.toml;
#  - clippy.toml loses its socket rules, or another clippy settings file appears.
set -euo pipefail
export LC_ALL=C
fail=0
say() { echo "check-net-boundary: $*" >&2; fail=1; }
banned='reqwest|hyper|hyper-util|ureq|curl|curl-sys|isahc|attohttpc|surf|minreq|tungstenite|tokio-tungstenite|native-tls|socket2|mio|h2'
toolkit='tauri(-.*)?|wry|tao|webkit2gtk.*'
# Every workspace crate kept under crates/ (path dependencies elsewhere in the repository also count as members).
packages="$(cargo tree --locked --workspace --depth 0 --prefix none --format '{p}' \
  | awk -v dir="($PWD/crates/" 'NF && index($0, dir) {print $1}' | sort -u)"
[ -n "$packages" ] || { echo "check-net-boundary: cargo could not list the workspace crates" >&2; exit 1; }
for package in $packages; do
  for target in x86_64-unknown-linux-gnu aarch64-apple-darwin x86_64-apple-darwin; do
    names="$(cargo tree --locked --all-features --package "$package" --target "$target" --prefix none --format '{p}' | awk '{print $1}' | sort -u)"
    for crate in $(grep -xE "$banned" <<<"$names" || true); do
      say "$crate is in the dependency graph of $package for $target"
    done
  done
  if [ "$package" != croesus-app ]; then
    names="$(cargo tree --locked --all-features --package "$package" --target all --prefix none --format '{p}' | awk '{print $1}' | sort -u)"
    for crate in $(grep -xE "$toolkit" <<<"$names" || true); do
      say "$package depends on the window toolkit ($crate)"
    done
  fi
done

scan() {  # every source file and build script of every crate, minus the network module
  find crates -path '*/target' -prune -o -type f -name '*.rs' \( -path 'crates/*/src/*' -o -path 'crates/*/build.rs' \) -print0 \
    | xargs -0 grep -nE "$1" /dev/null | grep -v '^crates/core/src/net/' || true
}
report() { [ -z "$2" ] || { say "$1:"; sed 's/^/  /' <<<"$2" >&2; }; }
report "socket code outside crates/core/src/net/" "$(scan 'std::net|tokio::net|async_std::net|mio::net|socket2|TcpStream|TcpListener|UdpSocket|UnixStream|UnixListener|UnixDatagram|\bnet::(Tcp|Udp|Unix)|\blibc::(socket|connect)\b|nix::sys::socket')"
report "a networking library named outside crates/core/src/net/" "$(scan '\b(reqwest|hyper|hyper_util|ureq|isahc|attohttpc|surf|minreq|tungstenite|tokio_tungstenite|native_tls|curl|h2)::')"
report "name lookup outside crates/core/src/net/" "$(scan 'ToSocketAddrs|to_socket_addrs|lookup_host|getaddrinfo')"
report "another program started outside crates/core/src/net/" "$(scan 'process::Command|process::\{[^}]*Command|\bCommand::new\b|\bCommand\s+as\b|process::spawn|posix_spawn|\bexecv' \
  | grep -vE '^crates/core/build\.rs:[0-9]+:(use std::process::Command;|.*Command::new\("git"\))' || true)"
report "#[path] or include! outside crates/core/src/net/ (they can pull the network module in)" "$(scan '#!?\[\s*path\b|\binclude!\s*\(')"
report "the socket lints switched off outside crates/core/src/lib.rs" "$(scan 'clippy::(disallowed_[a-z_]+|style|all)\b|(allow|expect)\s*\(\s*warnings\b' | grep -v '^crates/core/src/lib\.rs:' || true)"
lint_off="$(grep -nE '^\s*(disallowed[_-][a-z_-]+|style|all|warnings)\s*=' Cargo.toml crates/*/Cargo.toml /dev/null || true)"
report "a manifest switches the socket lints off" "$lint_off"
others="$(find . \( -path ./target -o -path ./ui/node_modules -o -path ./.git \) -prune -o \( -name clippy.toml -o -name .clippy.toml \) -print | grep -vx './clippy.toml' || true)"
report "a second clippy settings file would replace the socket rules" "$others"
for rule in std::net::TcpStream std::net::TcpListener std::net::UdpSocket std::os::unix::net::UnixStream std::os::unix::net::UnixListener std::os::unix::net::UnixDatagram std::net::ToSocketAddrs::to_socket_addrs; do
  grep -qF "\"$rule\"" clippy.toml 2>/dev/null || say "clippy.toml does not refuse $rule"
done
exit "$fail"
