#!/usr/bin/env bash
set -euo pipefail
if command -v python || command -v python3 || command -v pypy;then exit 1;fi
for tool in rustc cargo llc opt clang ld.lld readelf;do
    "$tool" --version | sed -n '1p'
done
cargo metadata --frozen --format-version 1 > /build/dependencies.json
cargo tree --frozen --workspace -e features > /build/features.txt
cargo build --frozen --release --workspace --jobs 8
cargo build --frozen --release --target x86_64-unknown-linux-gnu --workspace --jobs 8
cd /build
compiler=/build/target/release/pyaot
"$compiler" --version
"$compiler" doctor --run > /build/doctor.json
/bin/bash /fixtures/audit-targets.sh "$compiler" /fixtures /build
sha256sum target/{release,x86_64-unknown-linux-gnu/release}/{pyaot,libpyaot_runtime.a} > products.sha256
find artifacts -type f ! -path '*.evidence/*' ! -name '*.json' -print0 | sort -z | xargs -0 sha256sum >> products.sha256
