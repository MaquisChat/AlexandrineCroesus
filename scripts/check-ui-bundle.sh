#!/usr/bin/env bash
# Fails when the built interface bundle holds an address other than the known inert strings.
set -euo pipefail
export LC_ALL=C
dist="ui/dist"
[ -f "$dist/index.html" ] || { echo "check-ui-bundle: $dist/index.html is missing; build the interface first" >&2; exit 1; }
allowed='http://www.w3.org/1998/Math/MathML
http://www.w3.org/1999/xlink
http://www.w3.org/2000/svg
http://www.w3.org/XML/1998/namespace
https://react.dev/errors/'
found="$(grep -rhoaiE "(https?|wss?|ftp)://[A-Za-z0-9._~:/?#@!\$&'()*+,;=%-]*" "$dist" | sort -u || true)"
extra="$(comm -23 <(printf '%s\n' "$found") <(printf '%s\n' "$allowed" | sort -u) | sed '/^$/d')"
if [ -n "$extra" ]; then
  echo "check-ui-bundle: outside addresses in $dist:" >&2
  sed 's/^/  /' <<<"$extra" >&2
  exit 1
fi
