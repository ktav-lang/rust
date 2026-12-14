#!/usr/bin/env bash
set -euo pipefail

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cargo package --all-features --target-dir "$work/build"
archives=("$work"/build/package/ktav-*.crate)
[[ ${#archives[@]} == 1 && -f ${archives[0]} ]]
mkdir "$work/source"
tar -xzf "${archives[0]}" -C "$work/source" --strip-components=1
[[ ! -e $work/source/spec && ! -e $work/source/tests/cabi-fixture ]]
unset KTAV_SPEC_DIR KTAV_REQUIRE_SPEC
cargo test --manifest-path "$work/source/Cargo.toml" --all-features --no-fail-fast
