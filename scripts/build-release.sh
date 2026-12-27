#!/bin/sh
# Builds the static release binary. Needs the web files (scripts/build-web.sh) and zig, which is
# only the C compiler here: Rust links its own musl, whose allocator SQLite never uses.
set -eu

cd "$(dirname "$0")/.."

export CC_x86_64_unknown_linux_musl="$PWD/tools/zig-cc"
export AR_x86_64_unknown_linux_musl="$PWD/tools/zig-ar"

cargo build --release --target x86_64-unknown-linux-musl
ls -l target/x86_64-unknown-linux-musl/release/pagepatrol
