#!/bin/bash
# Run from the repository root. Always build committed files in a fresh tree.
set -euo pipefail
test "$(uname -s)" = Darwin
test -z "$(git status --porcelain --untracked-files=no)" || { echo 'Commit tracked changes first' >&2; exit 1; }
export COPYFILE_DISABLE=1 MACOSX_DEPLOYMENT_TARGET=15.0
commit=$(git rev-parse HEAD)
mkdir -p dist
out="$PWD/dist"
work=$(mktemp -d /tmp/stacklens.XXXXXXXXXX)
trap 'rm -rf "$work"' EXIT
git archive "$commit" | tar -xf - -C "$work"
cd "$work"
work=$(pwd -P)
# CARGO_MANIFEST_DIR literals in framework resources bypass rustc path remapping.
export CARGO_HOME="$work/.cargo-release"
unset CARGO_TARGET_DIR CARGO_ENCODED_RUSTFLAGS
export RUSTFLAGS="--remap-path-prefix=$HOME=/build --remap-path-prefix=$work=/src"
export CFLAGS="-ffile-prefix-map=$HOME=/build -ffile-prefix-map=$work=/src"
cargo build --locked --release --manifest-path web/Cargo.toml
(cd web && npm ci --no-audit --no-fund && npm run build)
scripts/release/package.sh "$work/web/target/release/stacklens" "$commit" "$out"
