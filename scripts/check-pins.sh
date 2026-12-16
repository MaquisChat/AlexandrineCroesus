#!/usr/bin/env bash
# Fails when a dependency is not pinned to one exact version, when a crate does not take its version from
# the workspace table, when cargo's own settings are present, or when the interface's install settings
# are loosened.
set -euo pipefail
export LC_ALL=C
fail=0
say() { echo "check-pins: $*" >&2; fail=1; }
# 1. Every registry dependency of every workspace crate, as cargo reads it: crates.io only, "=x.y.z" only.
meta="$(cargo metadata --no-deps --offline --format-version 1)" || { echo "check-pins: cargo could not read the manifests" >&2; exit 1; }
loose="$(node -e '
  const m = JSON.parse(require("fs").readFileSync(0, "utf8"));
  for (const p of m.packages) for (const d of p.dependencies) {
    if (d.source === null) continue;
    if (d.source !== "registry+https://github.com/rust-lang/crates.io-index") console.log(`${p.name} ${d.name} source ${d.source}`);
    else if (!/^=[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$/.test(d.req)) console.log(`${p.name} ${d.name} version ${d.req}`);
  }' <<<"$meta")"
while read -r pkg dep what value; do
  [ -z "$pkg" ] && continue
  if [ "$what" = source ]; then say "$pkg: $dep comes from $value; only crates.io is allowed"
  else say "$pkg: $dep is \"$value\"; pin it with \"=\" in [workspace.dependencies] of the root Cargo.toml"; fi
done <<<"$loose"
# 1b. The workspace table itself, also for entries no crate uses yet: a path, or a version that starts with "=".
while IFS= read -r line; do
  line="${line#"${line%%[![:space:]]*}"}"
  key="${line%%=*}"; key="${key%"${key##*[![:space:]]}"}"; value="${line#*=}"
  case "$key" in
    *.version) version="$(sed -n 's/^ *"\([^"]*\)".*/\1/p' <<<"$value")" ;;
    *.*) continue ;;
    *) case "$value" in *"path"*=*) continue ;; esac
       version="$(sed -n -e 's/^ *"\([^"]*\)".*/\1/p' -e 's/.*version *= *"\([^"]*\)".*/\1/p' <<<"$value" | head -n 1)" ;;
  esac
  case "$version" in "="*) ;; *) say "Cargo.toml: ${key%%.*} must be pinned with \"=\" in [workspace.dependencies]" ;; esac
done < <(awk '/^[ \t]*\[/ { h = $0; sub(/[ \t]*#.*$/, "", h); gsub(/[ \t]/, "", h); t = (h == "[workspace.dependencies]"); next } t && /^[ \t]*[A-Za-z0-9_."-]+[ \t]*=/' Cargo.toml)
# 2. Crate manifests take every dependency from the workspace table (any spacing, dotted keys, comments).
for manifest in crates/*/Cargo.toml; do
  [ -f "$manifest" ] || continue
  while IFS= read -r line; do
    say "$manifest: \"$line\" must be name = { workspace = true }, with its version in the root Cargo.toml"
  done < <(awk '
    /^[ \t]*\[/ { h = $0; sub(/[ \t]*#.*$/, "", h); t = (h ~ /dependencies\][ \t]*$/); next }
    t && /^[ \t]*[A-Za-z0-9_."'\''-]+[ \t]*=/ && !/^[ \t]*[A-Za-z0-9_-]+[ \t]*=[ \t]*\{[^}]*workspace[ \t]*=[ \t]*true/ && !/^[ \t]*[A-Za-z0-9_-]+\.workspace[ \t]*=[ \t]*true/' "$manifest")
done
for manifest in Cargo.toml crates/*/Cargo.toml; do
  [ -f "$manifest" ] || continue
  while IFS= read -r line; do say "$manifest: write each dependency on one line, not as the table $line"; done < <(grep -E '^[ \t]*\[.*dependencies\.' "$manifest" || true)
done
# 3. No cargo settings file: source replacement or build flags there change what is built without touching the lock.
for f in .cargo/config.toml .cargo/config crates/*/.cargo/config.toml crates/*/.cargo/config; do
  [ -e "$f" ] && say "$f must not exist: nothing here needs cargo settings, and they can replace crate sources"
done
# 4. The interface
if [ -f ui/package.json ]; then
  loose="$(node -e '
    const p = JSON.parse(require("fs").readFileSync("ui/package.json", "utf8"));
    for (const t of ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"])
      for (const [n, v] of Object.entries(p[t] ?? {}))
        if (!/^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$/.test(v)) console.log(`${n} ${v}`);')"
  while read -r name version; do
    [ -z "$name" ] && continue
    say "ui/package.json: $name is \"$version\"; write one exact version"
  done <<<"$loose"
  for want in 'ignore-scripts=true' 'minimum-release-age=20160'; do
    grep -qxF -- "$want" ui/.npmrc 2>/dev/null || say "ui/.npmrc must hold the line $want"
  done
  if command -v pnpm >/dev/null 2>&1; then
    effective="$(cd ui && pnpm config get ignore-scripts 2>/dev/null || true)"
    [ "$effective" = true ] || say "pnpm reads ignore-scripts as \"$effective\" in ui/; it must be true"
  fi
fi
for f in .npmrc ui/.npmrc pnpm-workspace.yaml ui/pnpm-workspace.yaml package.json ui/package.json; do
  [ -f "$f" ] || continue
  while IFS= read -r line; do
    if [ "$f" = ui/.npmrc ] && { [ "$line" = 'minimum-release-age=20160' ] || [ "$line" = 'ignore-scripts=true' ]; }; then continue; fi
    say "$f: install scripts and the release-age rule are set only by the two lines in ui/.npmrc; remove: $line"
  done < <(grep -iE 'minimum-?release-?age|ignore-?scripts|only-?built-?dependencies|dangerously-?allow-?all-?builds|never-?built-?dependencies|unsafe-?perm' "$f" || true)
done
exit "$fail"
