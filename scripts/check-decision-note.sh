#!/usr/bin/env bash
# Fails when a locked version or a sensitive file changed since the base revision
# and no dated note under docs/decisions/ was added or changed with it.
set -euo pipefail
export LC_ALL=C
base="${1:-${CROESUS_BASE:-HEAD~1}}"
if ! git rev-parse -q --verify "${base}^{commit}" >/dev/null 2>&1; then
  if ! git rev-parse -q --verify "HEAD~1^{commit}" >/dev/null 2>&1; then
    echo "check-decision-note: no earlier revision to compare with"; exit 0
  fi
  start=""
  if [ -n "${CROESUS_DEFAULT_BRANCH:-}" ]; then
    start="$(git merge-base HEAD "refs/remotes/origin/$CROESUS_DEFAULT_BRANCH" 2>/dev/null || true)"
  fi
  if [ -z "$start" ]; then
    echo "check-decision-note: base revision '$base' is not in this checkout and no starting point was found on the default branch; run it again with a base revision that exists" >&2; exit 1
  fi
  if [ "$start" = "$(git rev-parse HEAD)" ] && [ -n "${base//0/}" ]; then
    echo "check-decision-note: base revision '$base' is not in this checkout and HEAD is already on the default branch: pushed history was rewritten, so what changed cannot be listed" >&2; exit 1
  fi
  echo "check-decision-note: base revision '$base' is not in this checkout; comparing with $start, where this branch left origin/$CROESUS_DEFAULT_BRANCH" >&2
  base="$start"
fi
changed="$( { git diff --name-only --no-renames "$base" --; git ls-files --others --exclude-standard; } | sort -u)"
sensitive="$(grep -E '^(Cargo\.lock|ui/pnpm-lock\.yaml|ui/\.npmrc|rust-toolchain\.toml|deny\.toml|\.github/workflows/.+|\.devcontainer/.+|crates/app/tauri\.conf\.json|crates/app/capabilities/.+|crates/core/src/vault/.+|crates/core/src/net/.+|scripts/check-[^/]+\.sh|scripts/test-guards\.sh|scripts/hooks/.+)$' <<<"$changed" || true)"
[ -z "$sensitive" ] && exit 0
notes="$( { git diff --name-only --no-renames --diff-filter=AM "$base" -- docs/decisions; git ls-files --others --exclude-standard -- docs/decisions; } | grep -E '^docs/decisions/[0-9]{4}-[^/]+\.md$' || true)"
[ -n "$notes" ] && exit 0
{
  echo "check-decision-note: these changed since $base and no note docs/decisions/NNNN-short-name.md was added or changed:"
  sed 's/^/  /' <<<"$sensitive"
} >&2
exit 1
