#!/usr/bin/env bash
# Proves every guard: each must pass on a clean throwaway repository and fail (exit status 1) on one planted violation.
set -euo pipefail
export LC_ALL=C
unset CROESUS_BASE CROESUS_DEFAULT_BRANCH CROESUS_AGE_CUTOFF CROESUS_INDEX_DIR CROESUS_NPM_DIR
here="$(cd "$(dirname "$0")" && pwd)"
RUSTUP_TOOLCHAIN="$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$here/../rust-toolchain.toml")"; export RUSTUP_TOOLCHAIN
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
repo="$work/repo"
failures=0
git_q() { git -C "$repo" -c user.name=guard-test -c user.email=guard-test@example.invalid -c init.defaultBranch=main -c commit.gpgsign=false -c core.hooksPath=/dev/null -c core.excludesFile= "$@" >/dev/null; }
fresh_repo() {  # three empty crates, interface settings, a built page, one fixture with its manifest, two commits
  rm -rf "$repo"; mkdir -p "$repo"; git_q init -q
  mkdir -p "$repo/docs/decisions" "$repo/ui/dist" "$repo/fixtures/names"
  for c in core cli app; do
    mkdir -p "$repo/crates/$c/src"
    printf '[package]\nname = "croesus-%s"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n' "$c" > "$repo/crates/$c/Cargo.toml"
    echo 'pub fn nothing() {}' > "$repo/crates/$c/src/lib.rs"
  done
  printf '[workspace]\nresolver = "3"\nmembers = ["crates/core", "crates/cli", "crates/app"]\n\n[workspace.dependencies]\n' > "$repo/Cargo.toml"
  (cd "$repo" && cargo generate-lockfile --offline -q)
  printf 'ignore-scripts=true\nminimum-release-age=20160\n' > "$repo/ui/.npmrc"
  printf '{"dependencies": {"madeup": "1.0.0"}}\n' > "$repo/ui/package.json"
  echo '<!doctype html><title>Croesus</title><svg xmlns="http://www.w3.org/2000/svg"></svg>' > "$repo/ui/dist/index.html"
  printf 'ui/dist/\ntarget/\n' > "$repo/.gitignore"
  printf 'invented\n' > "$repo/fixtures/names/sample.txt"
  sum="$(sha256sum "$repo/fixtures/names/sample.txt" | cut -d' ' -f1)"
  printf '{\n  "version": 1,\n  "files": [\n    {"path": "names/sample.txt", "sha256": "%s", "source": "generator"}\n  ]\n}\n' "$sum" > "$repo/fixtures/manifest.json"
  echo '# Decisions' > "$repo/docs/decisions/README.md"
  cp "$here/../clippy.toml" "$repo/"
  git_q add -A; git_q commit -qm base
  echo second > "$repo/NOTES.md"; git_q add -A; git_q commit -qm second
}
run_guard() { ( cd "$repo" && CARGO_NET_OFFLINE=true bash "$here/$1" "${@:2}" ) >"$work/out" 2>&1; }
expect_pass() { local name="$1"; shift; if run_guard "$@"; then echo "ok   $name"; else echo "FAIL $name (guard failed, expected it to pass)"; sed 's/^/     /' "$work/out"; failures=$((failures+1)); fi; }
expect_fail() { local name="$1" status=0; shift; run_guard "$@" || status=$?; if [ "$status" -eq 1 ]; then echo "ok   $name"; else echo "FAIL $name (exit status $status, expected 1)"; sed 's/^/     /' "$work/out"; failures=$((failures+1)); fi; }
expect_status() { local name="$1" want="$2" status=0; shift 2; ( cd "$repo" && CARGO_NET_OFFLINE=true "$@" ) >"$work/out" 2>&1 || status=$?; if [ "$status" -eq "$want" ]; then echo "ok   $name"; else echo "FAIL $name (exit status $status, expected $want)"; sed 's/^/     /' "$work/out"; failures=$((failures+1)); fi; }
# --- check-lock-age.sh: invented packages, 1.0.0 old enough and 1.0.1 too young for the cutoff
lock_with() { printf '\n[[package]]\nname = "madeup"\nversion = "%s"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "00"\n' "$1" >> "$repo/Cargo.lock"; }
ui_lock_with() { printf "lockfileVersion: '9.0'\n\npackages:\n\n  '@madeup/widget@%s':\n    resolution: {integrity: sha512-00}\n\nsnapshots:\n\n  '@madeup/widget@%s': {}\n" "$1" "$1" > "$repo/ui/pnpm-lock.yaml"; }
index="$work/index"; npm="$work/npm"; mkdir -p "$index/ma/de" "$npm/@madeup"
printf '{"name":"madeup","vers":"1.0.0","deps":[],"cksum":"00","features":{},"yanked":false,"pubtime":"2026-01-01T00:00:00Z"}\n{"name":"madeup","vers":"1.0.1","deps":[],"cksum":"00","features":{},"yanked":false,"pubtime":"2026-06-10T00:00:00Z"}\n' > "$index/ma/de/madeup"
printf '{"name":"@madeup/widget","time":{"created":"2026-01-01T00:00:00.000Z","1.0.0":"2026-01-01T00:00:00.000Z","1.0.1":"2026-06-10T00:00:00.000Z"}}\n' > "$npm/@madeup/widget"
export CROESUS_INDEX_DIR="$index" CROESUS_NPM_DIR="$npm" CROESUS_AGE_CUTOFF="2026-06-01T00:00:00Z"
fresh_repo; expect_pass age-no-registry-packages check-lock-age.sh
fresh_repo; lock_with 1.0.0; expect_pass age-old-enough check-lock-age.sh
fresh_repo; lock_with 1.0.1; expect_fail age-too-young check-lock-age.sh
fresh_repo; lock_with 1.0.1; echo 'cargo madeup 1.0.1 0002' > "$repo/docs/decisions/young-versions.txt"; echo why > "$repo/docs/decisions/0002-young.md"; expect_pass age-too-young-but-excepted check-lock-age.sh
fresh_repo; lock_with 1.0.1; echo 'cargo madeup 1.0.1 0007' > "$repo/docs/decisions/young-versions.txt"; expect_fail age-exception-without-its-note check-lock-age.sh
fresh_repo; lock_with 9.9.9; expect_fail age-version-missing-from-index check-lock-age.sh
fresh_repo; ui_lock_with 1.0.0; expect_pass age-ui-old-enough check-lock-age.sh
fresh_repo; ui_lock_with 1.0.1; expect_fail age-ui-too-young check-lock-age.sh
fresh_repo; lock_with 1.0.1; sed -i 's/$/\r/' "$repo/Cargo.lock"; expect_fail age-too-young-with-windows-line-endings check-lock-age.sh
fresh_repo; printf '\n[[package]]\nname="madeup"\nversion  =  "1.0.1"\nsource  =  "registry+https://github.com/rust-lang/crates.io-index"\n' >> "$repo/Cargo.lock"; expect_fail age-too-young-with-other-spacing check-lock-age.sh
fresh_repo; printf "\n[[package]]\nname = 'madeup'\nversion = '1.0.0'\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n" >> "$repo/Cargo.lock"; expect_fail age-unreadable-entry-fails-closed check-lock-age.sh
fresh_repo; ui_lock_with 1.0.1; sed -i 's/$/\r/' "$repo/ui/pnpm-lock.yaml"; expect_fail age-ui-too-young-with-windows-line-endings check-lock-age.sh
fresh_repo; lock_with 1.0.1; ui_lock_with 1.0.1; expect_status age-list-judges-nothing 0 bash "$here/check-lock-age.sh" --list
unset CROESUS_INDEX_DIR CROESUS_NPM_DIR CROESUS_AGE_CUTOFF

# --- check-pins.sh
fresh_repo; printf 'croesus-core = { path = "crates/core" }\nmadeup = { version = "=1.0.0", features = ["x"] }\n' >> "$repo/Cargo.toml"; printf '\n[dependencies]\nmadeup = { workspace = true }\n' >> "$repo/crates/cli/Cargo.toml"; expect_pass pins-exact-everywhere check-pins.sh
fresh_repo; echo 'madeup = "1.0.0"' >> "$repo/Cargo.toml"; expect_fail pins-workspace-version-without-equals check-pins.sh
fresh_repo; printf '\n[dev-dependencies]\nmadeup = "=1.0.0"\n' >> "$repo/crates/cli/Cargo.toml"; expect_fail pins-version-in-a-crate-manifest check-pins.sh
fresh_repo; printf '{"devDependencies": {"madeup": "^1.0.0"}}\n' > "$repo/ui/package.json"; expect_fail pins-caret-in-package-json check-pins.sh
fresh_repo; echo 'ignore-scripts=true' > "$repo/ui/.npmrc"; expect_fail pins-npmrc-without-the-age-line check-pins.sh
fresh_repo; echo 'minimum-release-age=20160' > "$repo/ui/.npmrc"; expect_fail pins-npmrc-without-scripts-off check-pins.sh
fresh_repo; printf 'minimumReleaseAgeExclude:\n  - madeup\n' > "$repo/ui/pnpm-workspace.yaml"; expect_fail pins-release-age-exclude check-pins.sh
fresh_repo; printf 'madeup.version = "1.0.0"\n' >> "$repo/Cargo.toml"; printf '\n[dependencies]\nmadeup = { workspace = true }\n' >> "$repo/crates/cli/Cargo.toml"; expect_fail pins-dotted-key-in-the-workspace-table check-pins.sh
fresh_repo; printf '  madeup = "1.0.0"\n' >> "$repo/Cargo.toml"; printf '\n[dependencies]\nmadeup = { workspace = true }\n' >> "$repo/crates/cli/Cargo.toml"; expect_fail pins-indented-line-in-the-workspace-table check-pins.sh
fresh_repo; printf '\n[dependencies] # pinned below\nmadeup = "=1.0.0"\n' >> "$repo/crates/cli/Cargo.toml"; expect_fail pins-comment-after-a-crate-table-header check-pins.sh
fresh_repo; printf 'madeup = "=1.0.0"\n' >> "$repo/Cargo.toml"; printf '\n[dependencies]\nmadeup.workspace = true\n' >> "$repo/crates/cli/Cargo.toml"; expect_pass pins-dotted-workspace-key-is-accepted check-pins.sh
fresh_repo; printf 'ignoreScripts: false\nonlyBuiltDependencies:\n  - esbuild\n' > "$repo/ui/pnpm-workspace.yaml"; expect_fail pins-scripts-back-on-through-the-workspace-file check-pins.sh
fresh_repo; echo 'ignore-scripts=false' >> "$repo/ui/.npmrc"; expect_fail pins-second-scripts-line check-pins.sh
fresh_repo; mkdir -p "$repo/.cargo"; printf '[source.crates-io]\nreplace-with = "mirror"\n' > "$repo/.cargo/config.toml"; expect_fail pins-cargo-settings-file check-pins.sh
# --- check-ui-bundle.sh
fresh_repo; expect_pass bundle-inert-strings-only check-ui-bundle.sh
fresh_repo; echo 'fetch("https://telemetry.example.invalid/v1")' > "$repo/ui/dist/app.js"; expect_fail bundle-outside-address check-ui-bundle.sh
fresh_repo; echo 'fetch("HTTPS://telemetry.example.invalid/v1")' > "$repo/ui/dist/app.js"; expect_fail bundle-outside-address-in-capitals check-ui-bundle.sh
fresh_repo; rm -rf "$repo/ui/dist"; expect_fail bundle-not-built check-ui-bundle.sh
# --- check-no-real-data.sh
fresh_repo; expect_pass real-data-clean-tree check-no-real-data.sh
fresh_repo; echo x > "$repo/statement.csv"; expect_fail real-data-csv-at-root check-no-real-data.sh
fresh_repo; echo x > "$repo/docs/EXPORT.CSV"; expect_fail real-data-uppercase-extension check-no-real-data.sh
fresh_repo; echo x > "$repo/Relevé de compte.pdf"; expect_fail real-data-accented-name-with-spaces check-no-real-data.sh
fresh_repo; echo x > "$repo/IMG_0412.HEIC"; git_q add -A; git_q commit -qm photo; expect_fail real-data-committed-photo check-no-real-data.sh
fresh_repo; mkdir -p "$repo/docs/notes"; echo x > "$repo/docs/notes/shot.png"; expect_fail real-data-png-outside-allowed-folders check-no-real-data.sh
fresh_repo; mkdir -p "$repo/crates/app/icons" "$repo/docs/screens"; echo x > "$repo/crates/app/icons/icon.png"; echo x > "$repo/docs/screens/overview.png"; expect_pass real-data-png-in-allowed-folders check-no-real-data.sh
fresh_repo; echo x > "$repo/fixtures/names/extra.csv"; expect_fail real-data-fixture-not-in-manifest check-no-real-data.sh
fresh_repo; echo changed >> "$repo/fixtures/names/sample.txt"; expect_fail real-data-fixture-checksum-differs check-no-real-data.sh
fresh_repo; rm "$repo/fixtures/names/sample.txt"; git_q add -A; git_q commit -qm gone; expect_fail real-data-manifest-entry-without-file check-no-real-data.sh
fresh_repo; rm "$repo/fixtures/manifest.json"; expect_fail real-data-fixtures-without-manifest check-no-real-data.sh
fresh_repo; echo x > "$repo/statement.csv."; echo x > "$repo/export.ZIP"; echo x > "$repo/receipt.webp"; expect_fail real-data-trailing-dot-archive-and-other-picture-types check-no-real-data.sh
fresh_repo; echo x > "$repo/statement.csv"; git_q add -A; git_q commit -qm slipped; git_q rm -q statement.csv; git_q commit -qm removed; expect_fail real-data-file-still-in-the-history check-no-real-data.sh
fresh_repo; cp "$repo/fixtures/names/sample.txt" "$work/orig"; echo real >> "$repo/fixtures/names/sample.txt"; git_q add -A; cp "$work/orig" "$repo/fixtures/names/sample.txt"; expect_fail real-data-staged-fixture-differs check-no-real-data.sh
fresh_repo; rm -rf "$repo/.git"; expect_fail real-data-git-cannot-read-the-checkout check-no-real-data.sh
hooked_commit() { mkdir -p "$repo/scripts"; cp -r "$here/hooks" "$here/check-no-real-data.sh" "$repo/scripts/"; git_q add -A; ( cd "$repo" && git -c user.name=guard-test -c user.email=guard-test@example.invalid -c commit.gpgsign=false -c core.hooksPath=scripts/hooks commit -qm hooked ); }
fresh_repo; echo x > "$repo/statement.csv"; expect_status real-data-hook-refuses-the-commit 1 hooked_commit
fresh_repo; echo x > "$repo/notes.txt"; expect_status real-data-hook-lets-a-clean-commit-through 0 hooked_commit
# --- check-decision-note.sh
fresh_repo; echo x > "$repo/notes.md"; git_q add -A; git_q commit -qm plain; expect_pass decision-ordinary-change check-decision-note.sh
fresh_repo; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm lock; expect_fail decision-lock-file-without-note check-decision-note.sh
fresh_repo; echo '# x' >> "$repo/Cargo.lock"; expect_fail decision-uncommitted-lock-change check-decision-note.sh
fresh_repo; echo '# x' >> "$repo/Cargo.lock"; echo note > "$repo/docs/decisions/0002-test.md"; git_q add -A; git_q commit -qm both; expect_pass decision-lock-file-with-note check-decision-note.sh
fresh_repo; echo '# x' >> "$repo/Cargo.lock"; echo more >> "$repo/docs/decisions/README.md"; git_q add -A; git_q commit -qm readme; expect_fail decision-readme-is-not-a-note check-decision-note.sh
for f in ui/pnpm-lock.yaml ui/.npmrc ui/package.json ui/pnpm-workspace.yaml pnpm-workspace.yaml .npmrc rust-toolchain.toml deny.toml clippy.toml .cargo/config.toml justfile .github/workflows/ci.yml .github/workflows/publié.yml .devcontainer/devcontainer.json crates/app/tauri.conf.json crates/app/capabilities/main.json crates/app/capabilities/accès.json crates/core/src/vault/keys.rs crates/core/src/net/hosts.rs crates/core/src/net/réseau.rs scripts/check-no-real-data.sh scripts/audit-ui.sh scripts/test-guards.sh scripts/hooks/pre-commit scripts/setup-linux.sh scripts/setup-mac.sh; do
  fresh_repo; mkdir -p "$repo/$(dirname "$f")"; echo x >> "$repo/$f"; git_q add -A; git_q commit -qm s; expect_fail "decision-sensitive:$f" check-decision-note.sh
done
fresh_repo; base="$(git -C "$repo" rev-parse HEAD)"; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm one; echo y > "$repo/a.txt"; git_q add -A; git_q commit -qm two; expect_fail decision-earlier-commit-of-a-push check-decision-note.sh "$base"
fresh_repo; base="$(git -C "$repo" rev-parse HEAD)"; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm one; echo n > "$repo/docs/decisions/0002-test.md"; git_q add -A; git_q commit -qm two; expect_pass decision-note-in-a-later-commit-of-the-push check-decision-note.sh "$base"
fresh_repo; mkdir -p "$repo/crates/core/src/vault"; echo x > "$repo/crates/core/src/vault/keys.rs"; git_q add -A; git_q commit -qm v; git_q mv "$repo/crates/core/src/vault/keys.rs" "$repo/crates/core/src/keys.rs"; git_q commit -qm moved; expect_fail decision-file-moved-out-of-vault check-decision-note.sh
fresh_repo; rm -rf "$repo/.git"; git_q init -q; git_q add -A; git_q commit -qm only; expect_pass decision-first-commit-has-nothing-to-compare check-decision-note.sh
fresh_repo; rm -rf "$repo/.git"; expect_fail decision-git-cannot-read-the-checkout check-decision-note.sh
fresh_repo; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm lock; git clone -q --depth 1 "file://$repo" "$work/shallow"; repo="$work/shallow"; expect_fail decision-shallow-clone check-decision-note.sh; rm -rf "$work/shallow"; repo="$work/repo"
fresh_repo; git_q remote add origin "$work/nowhere"; git_q update-ref refs/remotes/origin/main HEAD; git_q branch -q --set-upstream-to=origin/main main; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm lock; echo y > "$repo/a.txt"; git_q add -A; git_q commit -qm later; expect_fail decision-local-run-sees-every-unpushed-commit check-decision-note.sh
# a base that is not in the checkout: a new branch (GitHub gives all zeros) or a replaced one (a revision nobody has)
zero=0000000000000000000000000000000000000000; gone=1111111111111111111111111111111111111111
branch_off_main() { fresh_repo; git_q update-ref refs/remotes/origin/main HEAD; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm lock; echo y > "$repo/a.txt"; git_q add -A; git_q commit -qm later; }
export CROESUS_DEFAULT_BRANCH=main
branch_off_main; expect_fail decision-new-branch-earlier-commit check-decision-note.sh "$zero"
branch_off_main; expect_fail decision-unknown-base-earlier-commit check-decision-note.sh "$gone"
fresh_repo; git_q update-ref refs/remotes/origin/main HEAD; git_q checkout -q --orphan loose; echo '# x' >> "$repo/Cargo.lock"; git_q add -A; git_q commit -qm orphan; expect_fail decision-new-branch-with-no-shared-history check-decision-note.sh "$zero"
branch_off_main; echo n > "$repo/docs/decisions/0002-test.md"; git_q add -A; git_q commit -qm note; expect_pass decision-new-branch-with-its-note check-decision-note.sh "$zero"
fresh_repo; git_q update-ref refs/remotes/origin/main HEAD; expect_pass decision-new-branch-with-nothing-new check-decision-note.sh "$zero"
fresh_repo; git_q update-ref refs/remotes/origin/main HEAD; expect_fail decision-default-branch-rewritten check-decision-note.sh "$gone"
unset CROESUS_DEFAULT_BRANCH
branch_off_main; expect_fail decision-unknown-base-and-no-default-branch check-decision-note.sh "$zero"
# --- deny.toml: the ban list that `just audit` enforces
plant_crate() {  # an empty local crate called $1, added to crates/$2 under the manifest table $3
  mkdir -p "$repo/vendor/$1/src"; printf '[package]\nname = "%s"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n' "$1" > "$repo/vendor/$1/Cargo.toml"; : > "$repo/vendor/$1/src/lib.rs"
  printf '\n[%s]\n%s = { path = "../../vendor/%s" }\n' "$3" "$1" "$1" >> "$repo/crates/$2/Cargo.toml"; (cd "$repo" && cargo generate-lockfile --offline -q)
}
fresh_repo; cp "$here/../deny.toml" "$repo/"; expect_status audit-no-banned-crate 0 cargo deny --locked --offline check bans
fresh_repo; cp "$here/../deny.toml" "$repo/"; plant_crate harmless cli dependencies; expect_status audit-unbanned-crate-is-accepted 0 cargo deny --locked --offline check bans
fresh_repo; cp "$here/../deny.toml" "$repo/"; plant_crate ureq cli dependencies; expect_status audit-banned-crate-is-refused 2 cargo deny --locked --offline check bans
fresh_repo; cp "$here/../deny.toml" "$repo/"; plant_crate curl app "target.'cfg(target_os = \"macos\")'.build-dependencies"; expect_status audit-mac-only-build-dependency-is-refused 2 cargo deny --locked --offline check bans
fresh_repo; cp "$here/../deny.toml" "$repo/"; plant_crate socket2 cli dependencies; expect_status audit-socket-crate-is-refused 2 cargo deny --locked --offline check bans
fresh_repo; cp "$here/../deny.toml" "$repo/"; plant_crate tokio cli dependencies; printf '[features]\nnet = []\n' >> "$repo/vendor/tokio/Cargo.toml"; sed -i 's|tokio = { path = "../../vendor/tokio" }|tokio = { path = "../../vendor/tokio", features = ["net"] }|' "$repo/crates/cli/Cargo.toml"; (cd "$repo" && cargo generate-lockfile --offline -q); expect_status audit-tokio-socket-half-is-refused 2 cargo deny --locked --offline check bans
fresh_repo; cp "$here/../deny.toml" "$repo/"; plant_crate tokio cli dependencies; expect_status audit-tokio-without-sockets-is-accepted 0 cargo deny --locked --offline check bans
# --- audit-ui.sh, with a stand-in pnpm that prints a planted licence list (the real one asks the registry)
fake="$work/fakebin"; mkdir -p "$fake"
printf '#!/bin/sh\ncase "$*" in *" audit"*) exit "${FAKE_AUDIT:-0}";; *licenses*) cat "$FAKE_LICENCES";; esac\n' > "$fake/pnpm"; chmod +x "$fake/pnpm"
ui_licences() { printf '%s\n' "$1" > "$work/licences.json"; }
fresh_repo; ui_licences '{"MIT": [{"name": "react"}], "Apache-2.0 OR MIT": [{"name": "@tauri-apps/cli"}]}'; expect_status audit-ui-licences-on-the-list 0 env PATH="$fake:$PATH" FAKE_LICENCES="$work/licences.json" bash "$here/audit-ui.sh"
fresh_repo; ui_licences '{"MIT": [{"name": "react"}], "GPL-3.0-only": [{"name": "madeup"}]}'; expect_status audit-ui-licence-off-the-list 1 env PATH="$fake:$PATH" FAKE_LICENCES="$work/licences.json" bash "$here/audit-ui.sh"
fresh_repo; ui_licences '{}'; expect_status audit-ui-empty-licence-list-fails-closed 1 env PATH="$fake:$PATH" FAKE_LICENCES="$work/licences.json" bash "$here/audit-ui.sh"
fresh_repo; ui_licences 'not json'; expect_status audit-ui-unreadable-licence-list-fails-closed 1 env PATH="$fake:$PATH" FAKE_LICENCES="$work/licences.json" bash "$here/audit-ui.sh"
fresh_repo; ui_licences '{"MIT": [{"name": "react"}]}'; expect_status audit-ui-known-vulnerability 1 env PATH="$fake:$PATH" FAKE_LICENCES="$work/licences.json" FAKE_AUDIT=1 bash "$here/audit-ui.sh"
# --- check-net-boundary.sh
fresh_repo; expect_pass net-clean-tree check-net-boundary.sh
fresh_repo; plant_crate ureq cli dependencies; expect_fail net-banned-crate-in-graph check-net-boundary.sh
fresh_repo; plant_crate hyper app "target.'cfg(target_os = \"macos\")'.dependencies"; expect_fail net-banned-crate-for-the-mac-only check-net-boundary.sh
fresh_repo; plant_crate reqwest app "target.'cfg(windows)'.dependencies"; expect_pass net-banned-crate-for-windows-only-is-ignored check-net-boundary.sh
fresh_repo; plant_crate curl cli build-dependencies; expect_fail net-banned-crate-in-a-build-script check-net-boundary.sh
fresh_repo; plant_crate tauri core dependencies; expect_fail net-core-depends-on-the-window-toolkit check-net-boundary.sh
fresh_repo; plant_crate tauri app dependencies; expect_pass net-app-may-use-the-window-toolkit check-net-boundary.sh
fresh_repo; echo 'use std::net::TcpStream;' >> "$repo/crates/cli/src/lib.rs"; expect_fail net-socket-code-outside-core-net check-net-boundary.sh
fresh_repo; echo 'use std::{io, net::TcpListener};' >> "$repo/crates/cli/src/lib.rs"; expect_fail net-socket-code-in-a-nested-import check-net-boundary.sh
fresh_repo; echo 'pub fn f() { let _ = socket2::Socket::new; let _ = std::os::unix::net::UnixStream::connect; }' >> "$repo/crates/cli/src/lib.rs"; expect_fail net-socket-code-through-another-crate-or-a-unix-socket check-net-boundary.sh
fresh_repo; echo 'fn main() { let _ = std::net::TcpStream::connect("localhost:1"); }' > "$repo/crates/cli/build.rs"; expect_fail net-socket-code-in-a-build-script check-net-boundary.sh
fresh_repo; plant_crate socket2 core dependencies; expect_fail net-socket-crate-in-graph check-net-boundary.sh
fresh_repo; plant_crate ureq core dependencies; sed -i 's|^ureq = { path = "../../vendor/ureq" }|ureq = { path = "../../vendor/ureq", optional = true }|' "$repo/crates/core/Cargo.toml"; (cd "$repo" && cargo generate-lockfile --offline -q); expect_fail net-banned-crate-behind-a-feature check-net-boundary.sh
fresh_repo; mkdir -p "$repo/crates/extra/src"; printf '[package]\nname = "croesus-extra"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n' > "$repo/crates/extra/Cargo.toml"; : > "$repo/crates/extra/src/lib.rs"; sed -i 's|"crates/app"\]|"crates/app", "crates/extra"]|' "$repo/Cargo.toml"; plant_crate ureq extra dependencies; expect_fail net-banned-crate-in-a-new-workspace-crate check-net-boundary.sh
fresh_repo; plant_crate tauri-runtime cli "target.'cfg(windows)'.dependencies"; expect_fail net-cli-depends-on-the-toolkit-on-any-platform check-net-boundary.sh
fresh_repo; echo 'pub fn f() { let _ = std::process::Command::new("curl"); }' >> "$repo/crates/cli/src/lib.rs"; expect_fail net-another-program-started check-net-boundary.sh
fresh_repo; echo 'use std::process::{Command as Run};' >> "$repo/crates/app/src/lib.rs"; expect_fail net-another-program-under-another-name check-net-boundary.sh
fresh_repo; printf 'use std::process::Command;\nfn main() { let _ = Command::new("git"); }\n' > "$repo/crates/core/build.rs"; expect_pass net-core-build-script-may-ask-git check-net-boundary.sh
fresh_repo; printf 'use std::process::Command;\nfn main() { let _ = Command::new("curl"); }\n' > "$repo/crates/core/build.rs"; expect_fail net-core-build-script-may-not-run-anything-else check-net-boundary.sh
fresh_repo; echo 'pub fn f() { let _ = "x:1".to_socket_addrs(); }' >> "$repo/crates/cli/src/lib.rs"; expect_fail net-name-lookup check-net-boundary.sh
fresh_repo; echo 'pub fn f() { let _ = ureq::get; }' >> "$repo/crates/cli/src/lib.rs"; expect_fail net-library-path-in-source check-net-boundary.sh
fresh_repo; echo '#[path = "../../core/src/net/client.rs"] mod client;' >> "$repo/crates/cli/src/lib.rs"; expect_fail net-path-attribute check-net-boundary.sh
fresh_repo; echo 'include!("../../core/src/net/client.rs");' >> "$repo/crates/cli/src/lib.rs"; expect_fail net-include-macro check-net-boundary.sh
fresh_repo; echo 'pub const R: &str = include_str!("lib.rs");' >> "$repo/crates/cli/src/lib.rs"; expect_pass net-include-str-is-harmless check-net-boundary.sh
fresh_repo; echo '#![allow(clippy::disallowed_types)]' | cat - "$repo/crates/cli/src/lib.rs" > "$work/l" && mv "$work/l" "$repo/crates/cli/src/lib.rs"; expect_fail net-lint-switched-off-in-source check-net-boundary.sh
fresh_repo; echo '#![allow(clippy::style)]' | cat - "$repo/crates/cli/src/lib.rs" > "$work/l" && mv "$work/l" "$repo/crates/cli/src/lib.rs"; expect_fail net-lint-group-switched-off check-net-boundary.sh
fresh_repo; printf '\n[lints.clippy]\ndisallowed_methods = "allow"\n' >> "$repo/crates/cli/Cargo.toml"; expect_fail net-lint-switched-off-in-a-manifest check-net-boundary.sh
fresh_repo; echo 'disallowed-types = []' > "$repo/crates/cli/clippy.toml"; expect_fail net-second-clippy-settings-file check-net-boundary.sh
fresh_repo; sed -i '/std::net::UdpSocket/d' "$repo/clippy.toml"; expect_fail net-clippy-rule-removed check-net-boundary.sh
fresh_repo; mkdir -p "$repo/crates/core/src/net"; echo 'use std::net::TcpStream;' > "$repo/crates/core/src/net/client.rs"; echo 'pub fn fetch() { crate::net::client::get(); }' >> "$repo/crates/core/src/lib.rs"; expect_pass net-socket-code-inside-core-net check-net-boundary.sh
if [ "$failures" -ne 0 ]; then echo "test-guards: $failures case(s) failed" >&2; exit 1; fi
echo "test-guards: every guard passes on a clean tree and fails on its planted violation"
