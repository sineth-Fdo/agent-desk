#!/usr/bin/env bash
# Fails if src/types/generated does not match the Rust types. `cargo test` regenerates the files.
set -euo pipefail
cd "$(dirname "$0")/.."

fresh=$(mktemp -d)
trap 'rm -rf "$fresh"' EXIT
TS_RS_EXPORT_DIR="$fresh" cargo test --quiet --manifest-path src-tauri/Cargo.toml --lib export_bindings >/dev/null
diff -r "$fresh" src/types/generated
echo "Generated types are up to date."
