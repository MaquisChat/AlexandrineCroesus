#!/usr/bin/env bash
# Fails when a file that could hold real financial data is in the repository tree,
# or when fixtures/ and fixtures/manifest.json disagree.
set -euo pipefail
export LC_ALL=C
fail=0
say() { echo "check-no-real-data: $*" >&2; fail=1; }
while IFS= read -r -d '' path; do
  case "$path" in fixtures/*) continue ;; esac
  name="${path##*/}"
  case "$name" in *.*) ;; *) continue ;; esac
  ext="$(printf '%s' "${name##*.}" | tr '[:upper:]' '[:lower:]')"
  case "$ext" in
    csv|ofx|qfx|qif|pdf|eml|mbox|xls|xlsx|heic|jpg|jpeg)
      say "file type .$ext is not allowed outside fixtures/: $path" ;;
    png)
      case "$path" in
        crates/app/icons/*|docs/screens/*) ;;
        *) say "pictures are allowed only under crates/app/icons/ and docs/screens/: $path" ;;
      esac ;;
  esac
done < <(git ls-files -z --cached --others --exclude-standard)

if [ -d fixtures ]; then
  manifest="fixtures/manifest.json"
  if [ ! -f "$manifest" ]; then
    say "fixtures/ exists but $manifest does not"
  else
    listed="$(sed -n 's/^    {"path": "\([^"]*\)", "sha256": "\([0-9a-f]\{64\}\)", "source": "[^"]*"},\{0,1\}$/\2  \1/p' "$manifest")"
    while IFS= read -r -d '' path; do
      rel="${path#fixtures/}"
      [ "$rel" = "manifest.json" ] && continue
      if [ ! -f "$path" ]; then say "tracked but missing: $path"; continue; fi
      sum="$(sha256sum "$path" | cut -d' ' -f1)"
      if ! grep -qxF -- "$sum  $rel" <<<"$listed"; then
        say "not in $manifest, or its SHA-256 differs: $path"
      fi
    done < <(git ls-files -z --cached --others --exclude-standard -- fixtures)
    while read -r sum rel; do
      [ -z "$rel" ] && continue
      [ -f "fixtures/$rel" ] || say "listed in $manifest but missing: fixtures/$rel"
    done <<<"$listed"
  fi
fi
exit "$fail"
