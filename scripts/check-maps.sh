#!/usr/bin/env bash
# Compare native character mapping tables separately from AOT integration tests.
set -euo pipefail
cd "$(dirname "$0")"/..
oracle=${ORACLE_PYTHON:?set ORACLE_PYTHON to CPython 3.15.3}
test "$("$oracle" -BS -c 'import platform;print(platform.python_version())')" = 3.15.3
out=${1:-reports/maps}
mkdir -p "$out"
cargo build --example codec_map -p pyaot-unicode --release --locked --offline
dump=${CARGO_TARGET_DIR:-target}/release/examples/codec_map
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
status=0
printf 'encoding\tencode\tdecode\tresult\tsha256\n' >"$out/maps.tsv"
for enc in ${CODECS:-big5hkscs johab euc_jisx0213 euc_jis_2004 shift_jisx0213 shift_jis_2004 gbk gb2312 big5 cp950 cp932 shift_jis euc_jp cp949 euc_kr gb18030 hz iso2022_jp iso2022_jp_1 iso2022_jp_2 iso2022_jp_2004 iso2022_jp_3 iso2022_jp_ext iso2022_kr};do
    "$dump" "$enc" >"$tmp/native"
    "$oracle" -BS tests/interchange/codec_map.py "$enc" >"$tmp/oracle"
    if cmp -s "$tmp/native" "$tmp/oracle";then
        state=pass
    else
        state=FAIL
        status=1
        diff -U0 "$tmp/oracle" "$tmp/native" >"$out/$enc.diff" || true
    fi
    printf '%s\t%s\t%s\t%s\t%s\n' "$enc" "$(grep -c '^E ' "$tmp/native")" "$(grep -c '^D ' "$tmp/native")" "$state" "$(sha256sum "$tmp/native"|cut -d' ' -f1)" | tee -a "$out/maps.tsv"
done
exit "$status"

