#!/usr/bin/env bash
# The oracle is an explicit test dependency. Only data files cross the boundary.
set -eu -o pipefail
cd "$(dirname "$0")"/..
oracle=${ORACLE_PYTHON:?set ORACLE_PYTHON to the CPython 3.15.3 interpreter}
compiler=${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}
out=${1:-reports/interchange}
mkdir -p "$out"
out=$(cd "$out" && pwd)
src=tests/interchange/marshal.py
test "$("$oracle" -BS -c 'import platform;print(platform.python_version())')" = 3.15.3
"$oracle" -BS "$src" write "$out/oracle.dat"
flags=()
if test -n "${PYAOT_CACHE_DIR:-}";then flags=(--cache-dir "$PYAOT_CACHE_DIR" --jobs 4);fi
for arch in ${PYAOT_ARCHES:-aarch64 x86_64}; do
    runner=()
    if test "$arch" != "$(uname -m)";then
        lib="/usr/$arch-linux-gnu/lib"
        case "$arch" in
            x86_64) loader=ld-linux-x86-64.so.2 ;;
            aarch64) loader=ld-linux-aarch64.so.1 ;;
            *) exit 2 ;;
        esac
        runner=("$lib/$loader" --library-path "$lib")
    fi
    exe="$out/test-$arch"
    "$compiler" build "$src" --target "$arch" --release "${flags[@]}" -o "$exe"
    env -i LC_ALL=C "${runner[@]}" "$exe" read "$out/oracle.dat" >"$out/$arch-read.log"
    env -i LC_ALL=C "${runner[@]}" "$exe" write "$out/$arch.dat"
    "$oracle" -BS "$src" read "$out/$arch.dat" >"$out/$arch-write.log"
    cmp "$out/$arch-read.log" "$out/$arch-write.log"
    test "$(wc -l < "$out/$arch-read.log")" -eq 7
    echo "$arch passed formats 0 through 6 both ways"
    rm "$exe"
done
(cd "$out" && sha256sum ./*.dat > SHA256SUMS)

