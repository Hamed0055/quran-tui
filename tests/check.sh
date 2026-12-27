#!/usr/bin/env bash
set -euo pipefail
cargo test --release --locked
cargo build --release --locked
bin="$PWD/target/x86_64-unknown-linux-gnu/release/quran"
if readelf -d "$bin" | grep 'NEEDED'; then echo "Unexpected dynamic dependency" >&2; exit 1; fi
profile=$(mktemp -d)
trap 'rm -rf -- "$profile"' EXIT
export XDG_DATA_HOME="$profile/data"
env -i PATH=/nonexistent "$bin" --verify
"$bin" --list >"$profile/list"
test "$(wc -l <"$profile/list")" -eq 114
"$bin" --surah 2 >"$profile/chapter"
test "$(grep -c '^2:' "$profile/chapter")" -eq 286
"$bin" ۲:٢٥٥ --all >"$profile/verse"
grep -q '^2:255 ' "$profile/verse"
test "$(wc -l <"$profile/verse")" -eq 3
if "$bin" 2:287 >"$profile/invalid" 2>"$profile/error"; then exit 1; fi
test ! -s "$profile/invalid"
grep -q 'valid surah' "$profile/error"
"$bin" --bookmark 2:255
"$bin" --export "$profile/saved.json"
export XDG_DATA_HOME="$profile/new"
"$bin" --import "$profile/saved.json"
"$bin" --bookmarks --all >"$profile/marks"
cmp "$profile/verse" "$profile/marks"
echo 'CLI, static linking, and progress round trip passed.'
