#!/usr/bin/env bash
# Full native matrix. Reads only the frozen reference files, never calls Python.
set -eu -o pipefail
cd "$(dirname "$0")"/..
out=${1:-reports/matrix}
mkdir -p "$out"
out=$(cd "$out" && pwd)
target=${CARGO_TARGET_DIR:-$PWD/target}
compiler=${PYAOT:-$target/release/pyaot}
verify=${PYAOT_VERIFY:-$target/release/pyaot-verify}
jobs=${PYAOT_JOBS:-6}
cache=()
if test -n "${PYAOT_CACHE_DIR:-}";then
    cache=(--cache-dir "$PYAOT_CACHE_DIR" --compiler-jobs "${PYAOT_COMPILER_JOBS:-1}")
fi
suites=${PYAOT_SUITES:-semantics extra library ecosystem adapters upstream demos applications generated}
if [[ " $suites " = *" ecosystem "* || " $suites " = *" adapters "* ]];then
    (cd tests/ecosystem/wheels && sha256sum --quiet -c ../wheels.sha256)
    (cd tests/ecosystem/optional && sha256sum --quiet -c ../optional.sha256)
fi
if [[ " $suites " = *" upstream "* ]];then
    (cd tests/upstream && sha256sum --quiet -c SHA256SUMS)
fi
if [[ " $suites " = *" generated "* ]];then
    generated=$(mktemp -d)
    trap 'rm -rf "$generated"' EXIT
    "${PYAOT_GENERATE:-$target/release/pyaot-generate}" --directory "$generated/inputs"
    hashes="$PWD/tests/generated/inputs.sha256"
    (cd "$generated/inputs" && sha256sum --quiet -c "$hashes")
fi
(cd tests/apps && sha256sum --quiet -c ../apps.sha256)
fail=0
for arch in ${PYAOT_ARCHES:-aarch64 x86_64}; do
    runner=()
    if test "$arch" != "$(uname -m)"; then
        case "$arch" in
            x86_64) ld=ld-linux-x86-64.so.2 ;;
            aarch64) ld=ld-linux-aarch64.so.1 ;;
            *) echo "unknown target: $arch" >&2; exit 2;;
        esac
        lib="/usr/$arch-linux-gnu/lib"
        runner=(--loader "$lib/$ld" --libdir "$lib")
    fi
    for mode in ${PYAOT_MODES:-generic optimized}; do
        for suite in $suites; do
            name=$suite
            if test "$suite" == applications; then name=apps;fi
            spec="$arch-$mode-$name"
            keep=()
            if test -n "${PYAOT_KEEP:-}";then keep=(--keep "$PYAOT_KEEP/$spec"); fi
            echo "$spec"
            suite_file="tests/$suite.json"; reference="tests/$name.reference.json"
            if test "$suite" = generated;then suite_file="$generated/inputs/suite.json"; reference=tests/generated/reference.json;fi
            limits=()
            if [[ "$suite" = upstream || "$suite" = ecosystem ]]; then limits=(--accept-declared-limits);fi
            if ! "$verify" "${limits[@]}" --suite "$suite_file" --compiler "$compiler" --target "$arch" --mode "$mode" \
                --jobs "$jobs" --build-timeout "${PYAOT_BUILD_TIMEOUT:-900}" --reference "$reference" --output "$out/$spec.json" \
                "${runner[@]}" "${keep[@]}" "${cache[@]}" 2>"$out/$spec.log"; then
                grep -E 'FAIL|[Ee]rror' "$out/$spec.log" || true
                fail=1
            fi
        done
    done
done
exit "$fail"
