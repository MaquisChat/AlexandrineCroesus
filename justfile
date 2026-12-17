# Croesus entry points. These targets are the only way anything is run.
# Written for just 1.21: use no feature newer than that.

set shell := ["bash", "-euo", "pipefail", "-c"]

# List the targets.
default:
    @just --list

# Install locked dependencies. Changes no lock file.
setup:
    cargo fetch --locked
    pnpm --dir ui install --frozen-lockfile
    if git rev-parse --git-dir > /dev/null 2>&1; then git config core.hooksPath scripts/hooks; fi

# Rust tests for core, cli and fixturegen; interface unit tests.
# The ignored test changes SQLCipher's process-wide log settings, so it runs alone (note 0010);
# the target fails unless it ran and passed, so a renamed or moved test cannot drop out silently.
test:
    cargo test --locked
    cargo test --locked --package croesus-core --lib -- --ignored --exact vault::db::tests::wrong_key_prints_nothing_to_standard_error | awk '{ print } /^test result: ok\. 1 passed;/ { ran = 1 } END { if (!ran) { print "test: the ignored test did not run" > "/dev/stderr"; exit 1 } }'
    pnpm --dir ui run test

# Format check, clippy with warnings as errors, TypeScript type check.
# Needs the built interface: clippy compiles the app shell, which embeds ui/dist/.
lint: ui-build
    cargo fmt --all --check
    cargo clippy --locked --workspace --all-targets -- -D warnings
    pnpm --dir ui run typecheck

# Format the Rust code. (The interface gets a formatter in stage 3.)
fmt:
    cargo fmt --all

# Build the interface bundle and the command-line tool.
build: ui-build
    cargo build --locked --release --package croesus-cli

# Build the window app for this machine (a .app bundle on a Mac).
build-app: ui-build
    TAURI_APP_PATH=crates/app ui/node_modules/.bin/tauri build {{ if os() == "macos" { "--target universal-apple-darwin --bundles app" } else { "" } }} -- --locked

# On a Mac: prepare it, build the app and leave it in /Users/Shared/Croesus.app (docs/build-on-my-mac.md).
mac-app:
    #!/usr/bin/env bash
    set -euo pipefail
    [ "$(uname -s)" = Darwin ] || { echo "mac-app: this target is for a Mac" >&2; exit 1; }
    bash scripts/setup-mac.sh
    {{ just_executable() }} setup
    {{ just_executable() }} build-app
    app=target/universal-apple-darwin/release/bundle/macos/Croesus.app
    test -d "$app"
    out=/Users/Shared/Croesus.app
    if [ -e "$out" ]; then rm -rf "$out"; fi
    ditto "$app" "$out"
    echo "mac-app: Croesus is ready in $out"

# Start the built app on a virtual display; it must stay up ten seconds and load the bundled page (Linux).
smoke-app:
    #!/usr/bin/env bash
    set -uo pipefail
    out="$(mktemp)"
    xvfb-run -a timeout 10 target/release/croesus-app > "$out"
    status=$?
    if [ "$status" -ne 124 ]; then
        echo "smoke-app: the app stopped early with status $status" >&2
        exit 1
    fi
    if ! grep -qx 'croesus-app: page loaded tauri://localhost/' "$out"; then
        echo "smoke-app: the bundled page did not load" >&2
        exit 1
    fi
    echo "smoke-app: the window stayed up for ten seconds and loaded the bundled page"

# Run the app in development mode against a fresh invented vault.
dev:
    @echo "arrives in stage 3"

# Browser tests against the test server.
e2e:
    @echo "arrives in stage 3"

# Prove the guards, then run every scripts/check-*.sh on this tree.
# The test variables are removed for the real run: they exist for scripts/test-guards.sh only.
guards: ui-build
    #!/usr/bin/env bash
    set -uo pipefail
    bash scripts/test-guards.sh || exit 1
    failed=0
    for guard in scripts/check-*.sh; do
        echo "== $guard"
        env -u CROESUS_AGE_CUTOFF -u CROESUS_INDEX_DIR -u CROESUS_NPM_DIR bash "$guard" || failed=1
    done
    exit "$failed"

# Every locked package with the time it was published, for decision notes.
lock-report:
    @env -u CROESUS_AGE_CUTOFF -u CROESUS_INDEX_DIR -u CROESUS_NPM_DIR bash scripts/check-lock-age.sh --list

# Known vulnerabilities, licences, banned crates, crate sources.
audit:
    cargo deny --locked check
    cargo audit
    bash scripts/audit-ui.sh

# Regenerate fixtures/ from the fixed seed.
fixtures:
    cargo run --locked --quiet --package croesus-fixturegen -- --out fixtures

# The committed vault cannot be regenerated (note 0012): it is copied in first, so a changed, added
# or removed vault file shows as a difference in manifest.json.
# Regenerate into a temporary folder and compare with fixtures/.
fixtures-check:
    #!/usr/bin/env bash
    set -euo pipefail
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    if [ -e fixtures/vault-v1 ]; then cp -R fixtures/vault-v1 fixtures/vault-v1.recovery-key.txt "$tmp"/; fi
    cargo run --locked --quiet --package croesus-fixturegen -- --out "$tmp"
    diff -r "$tmp" fixtures

# Rebuild the bundled database source from the upstream tag and compare it with the locked crate's copy. Needs the network; not part of `just ci`.
db-source-check:
    #!/usr/bin/env bash
    set -euo pipefail
    want=355d4db92d3404e71faa8088d071a71d767807f4
    crate="$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/sqlcipher-src-420.0.0+* | head -n 1)"
    (cd "$crate/sqlcipher" && sha256sum -c --quiet SHA256SUMS)
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    git -C "$tmp" init -q
    git -C "$tmp" fetch -q --depth 1 https://github.com/sqlcipher/sqlcipher.git refs/tags/v4.20.0:refs/tags/v4.20.0
    test "$(git -C "$tmp" rev-parse 'v4.20.0^{commit}')" = "$want"
    mkdir "$tmp/src"
    git -C "$tmp" archive "$want" | tar -x -C "$tmp/src"
    (cd "$tmp/src" && ./configure > configure.log && make sqlite3.c > make.log)
    cmp "$tmp/src/sqlite3.c" "$crate/sqlcipher/sqlcipher.c"
    cmp "$tmp/src/sqlite3.h" "$crate/sqlcipher/sqlite3.h"
    cmp "$tmp/src/sqlite3ext.h" "$crate/sqlcipher/sqlite3ext.h"
    echo "db-source-check: identical to upstream v4.20.0; sqlcipher.c sha256 $(sha256sum "$crate/sqlcipher/sqlcipher.c" | cut -d' ' -f1)"

# What runs on every push.
ci: lint test guards audit fixtures-check

[private]
ui-build:
    pnpm --dir ui run build
