#!/usr/bin/env bash
# Fails when Cargo.lock or ui/pnpm-lock.yaml holds a version published less than 14 days ago,
# unless docs/decisions/young-versions.txt lists it with the number of an existing decision note.
# With --list it judges nothing and prints every locked registry package with its publication time.
set -euo pipefail
export LC_ALL=C
mode="${1:-check}"
hooks=""
for v in CROESUS_AGE_CUTOFF CROESUS_INDEX_DIR CROESUS_NPM_DIR; do [ -n "${!v:-}" ] && hooks="$hooks $v"; done
[ -n "$hooks" ] && echo "check-lock-age: TEST HOOK IN USE ($(echo $hooks)): this run says nothing about the real lock files" >&2
[ -f Cargo.lock ] || { echo "check-lock-age: no Cargo.lock here" >&2; exit 1; }
cutoff="${CROESUS_AGE_CUTOFF:-$(date -u -d '14 days ago' +%Y-%m-%dT%H:%M:%SZ)}"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
# Read both locks with any line ending and any spacing around "=", then check that every registry entry
# was read: a lock this script cannot read fails, it is never taken as empty.
tr -d '\r' < Cargo.lock > "$work/Cargo.lock"
awk '
  function val(s) { sub(/^[^=]*=[ \t]*"/, "", s); sub(/".*$/, "", s); return s }
  /^[ \t]*\[\[package\]\][ \t]*$/ { name=""; version="" }
  /^[ \t]*name[ \t]*=/    { name=val($0) }
  /^[ \t]*version[ \t]*=/ { version=val($0) }
  /^[ \t]*source[ \t]*=[ \t]*"registry\+https:\/\/github\.com\/rust-lang\/crates\.io-index"[ \t]*$/ { print "cargo", name, version }
' "$work/Cargo.lock" > "$work/cargo-read"
expected="$(grep -c 'registry+https://github.com/rust-lang/crates.io-index' "$work/Cargo.lock" || true)"
if [ "$(wc -l < "$work/cargo-read")" -ne "$expected" ] || grep -qvE '^cargo [^ ]+ [^ ]+$' "$work/cargo-read"; then
  echo "check-lock-age: could not read every crates.io entry of Cargo.lock ($(wc -l < "$work/cargo-read") read, $expected present)" >&2; exit 1
fi
sort -u "$work/cargo-read" > "$work/locked"
if [ -f ui/pnpm-lock.yaml ]; then
  tr -d '\r' < ui/pnpm-lock.yaml > "$work/pnpm-lock.yaml"
  awk '/^packages:/ { p=1; next } /^[^ ]/ { p=0 } p && /^  [^ ]/' "$work/pnpm-lock.yaml" > "$work/npm-keys"
  grep -E '^  [^ ].*:$' "$work/npm-keys" \
    | sed -e 's/^  //' -e 's/:$//' -e "s/^'//" -e "s/'\$//" -e 's/^\(.*\)@\([^@]*\)$/npm \1 \2/' > "$work/npm-read"
  if [ "$(wc -l < "$work/npm-read")" -ne "$(wc -l < "$work/npm-keys")" ] || grep -qvE '^npm [^ ]+ [^ ]+$' "$work/npm-read"; then
    echo "check-lock-age: could not read every package entry of ui/pnpm-lock.yaml" >&2; exit 1
  fi
  if grep -q '^packages:' "$work/pnpm-lock.yaml" && [ ! -s "$work/npm-read" ] && grep -qE '^  [^ ]' "$work/pnpm-lock.yaml"; then
    echo "check-lock-age: ui/pnpm-lock.yaml has a packages section this script could not read" >&2; exit 1
  fi
  sort -u "$work/npm-read" >> "$work/locked"
fi
[ -s "$work/locked" ] || exit 0
index_path() {
  local n; n="$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')"
  case "${#n}" in
    1) echo "1/$n" ;; 2) echo "2/$n" ;; 3) echo "3/${n:0:1}/$n" ;; *) echo "${n:0:2}/${n:2:2}/$n" ;;
  esac
}
cargo_dir="${CROESUS_INDEX_DIR:-$work/cargo}"; npm_dir="${CROESUS_NPM_DIR:-$work/npm}"
: > "$work/curl.cfg"
if [ -z "${CROESUS_INDEX_DIR:-}" ]; then
  awk '$1 == "cargo" { print $2 }' "$work/locked" | sort -u | while read -r name; do
    p="$(index_path "$name")"; printf 'url = "https://index.crates.io/%s"\noutput = "%s/%s"\n' "$p" "$cargo_dir" "$p"
  done >> "$work/curl.cfg"
fi
if [ -z "${CROESUS_NPM_DIR:-}" ]; then
  awk '$1 == "npm" { print $2 }' "$work/locked" | sort -u | while read -r name; do
    printf 'url = "https://registry.npmjs.org/%s"\noutput = "%s/%s"\n' "$name" "$npm_dir" "$name"
  done >> "$work/curl.cfg"
fi
if [ -s "$work/curl.cfg" ] && ! curl --fail --silent --show-error --create-dirs --parallel --parallel-max 16 --config "$work/curl.cfg"; then
  echo "check-lock-age: could not read the crates.io index or the npm registry" >&2; exit 1
fi
pubtime_of() {  # kind name version
  if [ "$1" = cargo ]; then
    { grep -F "\"vers\":\"$3\"" "$cargo_dir/$(index_path "$2")" 2>/dev/null || true; } | head -n 1 | sed -n 's/.*"pubtime":"\([^"]*\)".*/\1/p'
  else
    { grep -oE '"[^"]+":"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}[0-9.]*Z"' "$npm_dir/$2" 2>/dev/null || true; } \
      | awk -F'"' -v v="$3" '$2 == v { print substr($4, 1, 19) "Z"; exit }'
  fi
}
candidates() {  # name version: the highest old-enough version of each series, the locked one's series first
  sed -n 's/.*"vers":"\([^"]*\)".*"yanked":false.*"pubtime":"\([^"]*\)".*/\2 \1/p' "$cargo_dir/$(index_path "$1")" \
    | awk -v c="$cutoff" '$1 <= c && $2 !~ /-/ { print $2 }' | sort -V -r \
    | awk -v own="$2" '
        function series(v,  a) { split(v, a, "."); return a[1] == "0" ? "0." a[2] : a[1] }
        { s = series($1); if (!(s in seen)) { seen[s] = 1; if (s == series(own)) first = $1; else rest = rest " " $1 } }
        END { print first rest }' | awk '{ for (i = 1; i <= NF && i <= 6; i++) printf "%s%s", (i > 1 ? " " : ""), $i; print "" }'
}
fail=0; young_npm=0
while read -r kind name version; do
  pubtime="$(pubtime_of "$kind" "$name" "$version")"
  if [ "$mode" = "--list" ]; then echo "$kind $name $version ${pubtime:-unknown}"; continue; fi
  note="$(awk -v k="$kind" -v n="$name" -v v="$version" '$1 == k && $2 == n && $3 == v { print $4; exit }' docs/decisions/young-versions.txt 2>/dev/null || true)"
  if [ -n "$note" ] && compgen -G "docs/decisions/${note}-*.md" >/dev/null; then continue; fi
  if [ -z "$pubtime" ]; then
    echo "check-lock-age: no publication time found for $kind $name $version" >&2; fail=$((fail+1))
  elif [[ "$pubtime" > "$cutoff" ]]; then
    echo "check-lock-age: $kind $name $version was published $pubtime, after the cutoff $cutoff" >&2; fail=$((fail+1))
    if [ "$kind" = npm ]; then young_npm=1
    else
      read -r first rest <<<"$(candidates "$name" "$version")" || true
      if [ -z "$first" ]; then echo "  no older version qualifies" >&2
      else
        echo "  try: cargo update -p $name@$version --precise $first" >&2
        [ -n "$rest" ] && echo "  if cargo refuses, in turn: $rest" >&2
      fi
    fi
  fi
done < "$work/locked"
if [ "$young_npm" -ne 0 ]; then
  echo "  npm: pnpm refuses young versions by itself, so ui/pnpm-lock.yaml was written with that rule off: restore it and run pnpm --dir ui install" >&2
fi
if [ "$fail" -ne 0 ]; then
  echo "check-lock-age: $fail version(s) cannot stay. Only a security fix may be excepted: docs/decisions/README.md, \"Young versions\"" >&2; exit 1
fi
