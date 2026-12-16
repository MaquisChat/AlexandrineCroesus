#!/usr/bin/env bash
# Fails when a networking library is in the dependency graph of the shipped crates for Linux or
# either kind of Mac, when croesus-core or croesus-cli depends on the window toolkit, or when
# socket code appears outside crates/core/src/net/ (source files and build scripts).
set -euo pipefail
export LC_ALL=C
fail=0
banned='reqwest|hyper|ureq|curl|isahc|attohttpc|surf|minreq|tungstenite|native-tls'
for target in x86_64-unknown-linux-gnu aarch64-apple-darwin x86_64-apple-darwin; do
  for package in croesus-core croesus-cli croesus-app; do
    tree="$(cargo tree --locked --package "$package" --target "$target" --prefix none --format '{p}')"
    names="$(awk '{print $1}' <<<"$tree" | sort -u)"
    for crate in $(grep -xE "$banned" <<<"$names" || true); do
      echo "check-net-boundary: $crate is in the dependency graph of $package for $target" >&2; fail=1
    done
    if [ "$package" != croesus-app ]; then
      for crate in $(grep -xE 'tauri|tauri-build|wry|tao' <<<"$names" || true); do
        echo "check-net-boundary: $package depends on the window toolkit ($crate) for $target" >&2; fail=1
      done
    fi
  done
done
sockets='std::net|tokio::net|async_std::net|mio::net|socket2|TcpStream|TcpListener|UdpSocket|UnixStream|UnixListener|UnixDatagram|\bnet::(Tcp|Udp|Unix)'
hits="$(find crates -path '*/target' -prune -o -type f -name '*.rs' \( -path 'crates/*/src/*' -o -path 'crates/*/build.rs' \) -print0 \
  | xargs -0 grep -nE "$sockets" /dev/null | grep -v '^crates/core/src/net/' || true)"
if [ -n "$hits" ]; then
  echo "check-net-boundary: socket code outside crates/core/src/net/:" >&2
  sed 's/^/  /' <<<"$hits" >&2; fail=1
fi
exit "$fail"
