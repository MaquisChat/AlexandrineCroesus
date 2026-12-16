#!/usr/bin/env bash
# Fails when a dependency is not pinned to one exact version, or when the interface's install settings are loosened.
set -euo pipefail
export LC_ALL=C
fail=0
say() { echo "check-pins: $*" >&2; fail=1; }
# 1. [workspace.dependencies]: a path, or a version that starts with "="
while IFS= read -r line; do
  name="${line%% *}"
  case "$line" in *"path ="*) continue ;; esac
  version="$(sed -n -e 's/^[^=]*= *"\([^"]*\)".*/\1/p' -e 's/.*version *= *"\([^"]*\)".*/\1/p' <<<"$line" | head -n 1)"
  case "$version" in "="*) ;; *) say "Cargo.toml: $name must be pinned with \"=\" in [workspace.dependencies]" ;; esac
done < <(awk '/^\[/ { t = ($0 == "[workspace.dependencies]") ; next } t && /^[A-Za-z0-9_-]+ *=/' Cargo.toml)
# 2. crate manifests take every dependency from the workspace table
for manifest in crates/*/Cargo.toml; do
  [ -f "$manifest" ] || continue
  while IFS= read -r line; do
    case "$line" in *"workspace = true"*) ;; *) say "$manifest: ${line%% *} must be { workspace = true }, with its version in the root Cargo.toml" ;; esac
  done < <(awk '/^\[/ { t = ($0 ~ /dependencies\]$/) ; next } t && /^[A-Za-z0-9_-]+ *=/' "$manifest")
done
for manifest in Cargo.toml crates/*/Cargo.toml; do
  [ -f "$manifest" ] || continue
  while IFS= read -r line; do say "$manifest: write each dependency on one line, not as the table $line"; done < <(grep -E '^\[.*dependencies\.' "$manifest" || true)
done
# 3. the interface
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
fi
for f in .npmrc ui/.npmrc pnpm-workspace.yaml ui/pnpm-workspace.yaml package.json ui/package.json; do
  [ -f "$f" ] || continue
  while IFS= read -r line; do
    if [ "$f" = ui/.npmrc ] && [ "$line" = 'minimum-release-age=20160' ]; then continue; fi
    say "$f: the release-age rule is set only by the line minimum-release-age=20160 in ui/.npmrc; remove: $line"
  done < <(grep -iE 'minimum-?release-?age' "$f" || true)
done
exit "$fail"
