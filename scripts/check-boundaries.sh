#!/usr/bin/env bash
# End-to-end checks outside the frozen application matrix. The reference
# interpreter checks syntax, data exchange, codec tables and local peers.
set -euo pipefail
cd "$(dirname "$0")"/..
: "${ORACLE_PYTHON:?set ORACLE_PYTHON to CPython 3.15.3}"
ORACLE_PYTHON=$(realpath "$ORACLE_PYTHON")
export ORACLE_PYTHON
"$ORACLE_PYTHON" -ISB -c 'import sys; assert sys.implementation.name == "cpython" and sys.version_info[:3] == (3, 15, 3)'
PYAOT=$(realpath "${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}")
export PYAOT
export PYAOT_ARCHES='aarch64 x86_64' PYAOT_MODES='generic optimized'
unset CODECS
out=${1:?choose a new directory for boundary evidence}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
# Compare frozen syntax positions to the pinned reference without running
# any fixture. E301 is valid Python with an unsupported dynamic operation.
"$ORACLE_PYTHON" -ISB - tests/boundary/reject.tsv >"$out/reject-oracle.tsv" <<'PY'
import sys

with open(sys.argv[1], encoding="utf-8") as rows:
    for row in rows:
        name, code, line, column = row.split()
        path = f"tests/reject/{name}.py"
        with open(path, "rb") as source:
            try:
                compile(source.read(), path, "exec")
            except SyntaxError as exc:
                if code not in {"E100", "E101"}:
                    raise
                print(name, code, exc.lineno, exc.offset)
            else:
                if code != "E301":
                    raise AssertionError(f"unexpectedly accepted {path}")
PY
cmp "$out/reject-oracle.tsv" <(grep -v ' E301 ' tests/boundary/reject.tsv)
"$PYAOT" --version >"$out/compiler.txt"
sha256sum "$PYAOT" >"$out/compiler.sha256"
# Cache the shared native library graph. The cache invalidation checks
# always use a separate, initially empty store.
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
export PYAOT_CACHE_DIR="${PYAOT_CACHE_DIR:-$temp/cache}"
export PYAOT_CACHE="$PYAOT_CACHE_DIR"
printf 'check\tstatus\tseconds\n' >"$out/results.tsv"
run_check() {
    local label=$1 script=$2 start=$SECONDS rc=0
    echo "Starting $label"
    bash "scripts/$script.sh" "$out/$label" >"$out/$label.log" 2>&1 || rc=$?
    printf '%s\t%d\t%d\n' "$label" "$rc" "$((SECONDS-start))" |tee -a "$out/results.tsv"
    if (( rc ));then tail -20 "$out/$label.log";exit "$rc";fi
}
for suite in protocols https;do
    PYAOT_HTTPS_BACKEND=oracle PYAOT_PROTOCOLS_BACKEND=oracle run_check "$suite-oracle" "check-$suite"
    cmp "tests/$suite/expected.txt" "$out/$suite-oracle/client.out"
done
export PYAOT_HTTPS_BACKEND=native PYAOT_PROTOCOLS_BACKEND=native
for arch in $PYAOT_ARCHES;do
    for mode in $PYAOT_MODES;do
        for suite in syntax protocols https;do
            PYAOT_ARCH=$arch PYAOT_MODE=$mode run_check "$suite-$arch-$mode" "check-$suite"
        done
    done
done
for script in diagnostics cache interchange check-maps check-archives check-modules \
              check-dependencies check-wheelhouse check-pyproject check-wheels check-adapters check-processes check-batches;do
    run_check "${script#check-}" "$script"
done
echo "Boundary checks passed"
