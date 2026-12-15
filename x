#!/bin/sh
# Repository entry point, following the Rust repository's `./x` workflow.
# The developer tool drives the `rupple` executable; it does not link compiler crates.
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
exec cargo run --quiet --manifest-path "$repo_root/Cargo.toml" -p rupple_bootstrap -- "$@"
