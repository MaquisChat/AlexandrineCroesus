#!/usr/bin/env bash
# Fails when a file that could hold real financial data is in the repository tree or anywhere in the
# history of HEAD, or when fixtures/ and fixtures/manifest.json disagree (working copy or staged copy).
set -euo pipefail
export LC_ALL=C
fail=0
say() { echo "check-no-real-data: $*" >&2; fail=1; }
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
if [ "$(git rev-parse --is-inside-work-tree 2>/dev/null || true)" != true ]; then
  echo "check-no-real-data: git cannot read this checkout" >&2; exit 1
fi
judge() {  # $1 path, $2 where it was seen
  local path="$1" name ext
  case "$path" in fixtures/*) return ;; esac
  name="${path##*/}"
  while :; do case "$name" in *.|*' ') name="${name%?}" ;; *) break ;; esac; done
  case "$name" in *.*) ;; *) return ;; esac
  ext="$(printf '%s' "${name##*.}" | tr '[:upper:]' '[:lower:]')"
  case "$ext" in
    csv|tsv|ofx|qfx|qif|qbo|sta|mt940|pdf|eml|msg|mbox|xls|xlsx|ods|numbers|doc|docx|odt|rtf|pages|zip|gz|tgz|7z|rar|tar|heic|heif|jpg|jpeg|tif|tiff|webp|gif|bmp)
      say "file type .$ext is not allowed outside fixtures/ ($2): $path" ;;
    png)
      case "$path" in
        crates/app/icons/*|docs/screens/*) ;;
        *) say "pictures are allowed only under crates/app/icons/ and docs/screens/ ($2): $path" ;;
      esac ;;
  esac
}
git ls-files -z --cached --others --exclude-standard > "$tmp/tree" || { echo "check-no-real-data: git could not list the files" >&2; exit 1; }
while IFS= read -r -d '' path; do judge "$path" "in the tree"; done < "$tmp/tree"
if git rev-parse -q --verify HEAD >/dev/null; then
  git -c core.quotePath=false log -z --format= --name-only --diff-filter=AR HEAD > "$tmp/history" || { echo "check-no-real-data: git could not read the history" >&2; exit 1; }
  while IFS= read -r -d '' path; do [ -n "$path" ] && judge "$path" "in the history"; done < <(tr -s '\0\n' '\0\0' < "$tmp/history" | sort -zu)
fi

manifest_lines() { sed -n 's/^    {"path": "\([^"]*\)", "sha256": "\([0-9a-f]\{64\}\)", "source": "[^"]*"},\{0,1\}$/\2  \1/p'; }
if [ -d fixtures ] || git ls-files --error-unmatch -- fixtures >/dev/null 2>&1; then
  manifest="fixtures/manifest.json"
  if [ ! -f "$manifest" ]; then
    say "fixtures/ exists but $manifest does not"
  else
    listed="$(manifest_lines < "$manifest")"
    git ls-files -z --cached --others --exclude-standard -- fixtures > "$tmp/fixtures"
    while IFS= read -r -d '' path; do
      rel="${path#fixtures/}"
      [ "$rel" = "manifest.json" ] && continue
      if [ ! -f "$path" ]; then say "tracked but missing: $path"; continue; fi
      sum="$(sha256sum "$path" | cut -d' ' -f1)"
      grep -qxF -- "$sum  $rel" <<<"$listed" || say "not in $manifest, or its SHA-256 differs: $path"
    done < "$tmp/fixtures"
    while read -r sum rel; do
      [ -z "$rel" ] && continue
      [ -f "fixtures/$rel" ] || say "listed in $manifest but missing: fixtures/$rel"
    done <<<"$listed"
  fi
  # The staged copy is what a commit stores: it must agree with the staged manifest.
  git ls-files -z --cached -- fixtures > "$tmp/staged"
  if [ -s "$tmp/staged" ]; then
    if git cat-file -e ":$manifest" 2>/dev/null; then
      staged_listed="$(git cat-file blob ":$manifest" | manifest_lines)"
      while IFS= read -r -d '' path; do
        rel="${path#fixtures/}"
        [ "$rel" = "manifest.json" ] && continue
        sum="$(git cat-file blob ":$path" | sha256sum | cut -d' ' -f1)"
        grep -qxF -- "$sum  $rel" <<<"$staged_listed" || say "staged copy not in the staged $manifest, or its SHA-256 differs: $path"
      done < "$tmp/staged"
    else
      say "files under fixtures/ are staged but $manifest is not"
    fi
  fi
fi
exit "$fail"
