#!/usr/bin/env bash
# Fails when a locked version or a sensitive file changed since the base revision
# and no dated note under docs/decisions/ was added or changed with it.
# Base: the argument, else CROESUS_BASE (CI: the commit before the push), else, locally, the point where
# this branch left its upstream when there are unpushed commits, else the commit before HEAD.
set -euo pipefail
export LC_ALL=C
g() { git -c core.quotePath=false "$@"; }
if [ "$(g rev-parse --is-inside-work-tree 2>/dev/null || true)" != true ]; then
  echo "check-decision-note: git cannot read this checkout" >&2; exit 1
fi
if [ "$(g rev-parse --is-shallow-repository)" = true ]; then
  echo "check-decision-note: this is a shallow clone, so what changed cannot be listed; fetch the whole history" >&2; exit 1
fi
is_commit() { g rev-parse -q --verify "$1^{commit}" >/dev/null 2>&1; }
base="${1:-${CROESUS_BASE:-}}"
if [ -z "$base" ]; then
  if is_commit '@{upstream}' && [ "$(g rev-parse HEAD)" != "$(g rev-parse '@{upstream}')" ]; then
    base="$(g merge-base HEAD '@{upstream}' || true)"
  elif is_commit HEAD~1; then
    base=HEAD~1
  else
    echo "check-decision-note: no earlier revision to compare with"; exit 0
  fi
fi
if ! is_commit "$base"; then
  start=""
  if [ -n "${CROESUS_DEFAULT_BRANCH:-}" ]; then
    start="$(g merge-base HEAD "refs/remotes/origin/$CROESUS_DEFAULT_BRANCH" 2>/dev/null || true)"
  fi
  if [ -z "$start" ]; then
    echo "check-decision-note: base revision '$base' is not in this checkout and no starting point was found on the default branch; run it again with a base revision that exists" >&2; exit 1
  fi
  if [ "$start" = "$(g rev-parse HEAD)" ] && [ -n "${base//0/}" ]; then
    echo "check-decision-note: base revision '$base' is not in this checkout and HEAD is already on the default branch: pushed history was rewritten, so what changed cannot be listed" >&2; exit 1
  fi
  echo "check-decision-note: base revision '$base' is not in this checkout; comparing with $start, where this branch left origin/$CROESUS_DEFAULT_BRANCH" >&2
  base="$start"
fi
list="$(mktemp)"; trap 'rm -f "$list"' EXIT
g diff -z --name-only --no-renames "$base" -- > "$list"
g ls-files -z --others --exclude-standard >> "$list"
changed="$(tr '\0' '\n' < "$list" | sort -u)"
watched='^(Cargo\.lock|ui/pnpm-lock\.yaml|ui/\.npmrc|ui/package\.json|ui/pnpm-workspace\.yaml|pnpm-workspace\.yaml|\.npmrc|rust-toolchain\.toml|deny\.toml|clippy\.toml|\.cargo/.+|justfile|\.github/workflows/.+|\.devcontainer/.+|crates/app/tauri\.conf\.json|crates/app/capabilities/.+|crates/core/src/vault/.+|crates/core/src/net/.+|scripts/check-[^/]+\.sh|scripts/audit-[^/]+\.sh|scripts/test-guards\.sh|scripts/hooks/.+|scripts/setup-[^/]+\.sh)$'
sensitive="$(grep -E "$watched" <<<"$changed" || true)"
[ -z "$sensitive" ] && exit 0
g diff -z --name-only --no-renames --diff-filter=AM "$base" -- docs/decisions > "$list"
g ls-files -z --others --exclude-standard -- docs/decisions >> "$list"
notes="$(tr '\0' '\n' < "$list" | grep -E '^docs/decisions/[0-9]{4}-[^/]+\.md$' || true)"
[ -n "$notes" ] && exit 0
{
  echo "check-decision-note: these changed since $base and no note docs/decisions/NNNN-short-name.md was added or changed:"
  sed 's/^/  /' <<<"$sensitive"
} >&2
exit 1
