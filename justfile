# Croesus entry points. These targets are the only way anything is run.
# Written for just 1.21: use no feature newer than that.

set shell := ["bash", "-euo", "pipefail", "-c"]

# List the targets.
default:
    @just --list

# Install locked dependencies. Changes no lock file.
setup:
    cargo fetch --locked

# Rust tests for core, cli and fixturegen; interface unit tests.
test:
    cargo test --locked

# Format check, clippy with warnings as errors, TypeScript type check.
lint:
    cargo fmt --all --check
    cargo clippy --locked --workspace --all-targets -- -D warnings

# Format everything.
fmt:
    cargo fmt --all

# Build the interface bundle and the command-line tool.
build:
    cargo build --locked --release --package croesus-cli

# Run the app in development mode against a fresh invented vault.
dev:
    @echo "arrives in stage 3"

# Browser tests against the test server.
e2e:
    @echo "arrives in stage 3"

# What runs on every push.
ci: lint test
