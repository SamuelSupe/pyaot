#!/usr/bin/env bash
# Pass a fresh directory. Compiled executables are transient.
set -euo pipefail
out=${1:?fresh output directory}
mkdir "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
here=$(cd "$(dirname "$0")" && pwd)
if [[ -f "$here/probe.py" ]];then
    cp "$here/probe.py" "$out/"
else
    cp "$here/../tests/boundary/checkpoint_probe.py" "$out/probe.py"
fi
# Store a runnable copy next to its input in the local report.
cp "$0" "$out/run.sh"
cd "$out"
cat >suite.json <<'JSON'
{"base":".","cases":[{"id":"probe","input":"probe.py"}]}
JSON
"${PYAOT_VERIFY:?}" --suite suite.json --timeout 240 --jobs 1 --oracle "${ORACLE_PYTHON:?}" --output reference.json
jq -je '.results.probe.runs[0]|select(.status==0 and .stderr=="")|.stdout' reference.json >reference.txt
test "$(wc -l <reference.txt)" -eq 11
cache=()
if [[ -n ${PYAOT_CACHE_DIR:-} ]];then cache=(--cache-dir "$PYAOT_CACHE_DIR" --compiler-jobs "${PYAOT_COMPILER_JOBS:-4}");fi
for arch in aarch64 x86_64;do
    runner=()
    if [[ $arch != "$(uname -m)" ]];then
        lib="/usr/$arch-linux-gnu/lib"
        ld=ld-linux-x86-64.so.2
        if [[ $arch == aarch64 ]];then ld=ld-linux-aarch64.so.1;fi
        runner=(--loader "$lib/$ld" --libdir "$lib")
    fi
    for mode in generic optimized;do
        key=$arch-$mode
        echo "$key"
        "$PYAOT_VERIFY" --suite suite.json --timeout 240 --build-timeout "${PYAOT_BUILD_TIMEOUT:-1800}" --compiler "${PYAOT:?}" --reference reference.json \
            --target "$arch" --mode "$mode" "${cache[@]}" "${runner[@]}" --jobs 1 \
            --keep "$work/$key" --output "$key.json"
        jq -e --slurpfile source reference.json '.results.probe.pass and
            .results.probe.runs==$source[0].results.probe.runs' "$key.json" >/dev/null
        jq -e --arg hash "$(sha256sum "$work/$key/probe"|cut -d' ' -f1)" '
              select(.artifact.sha256==$hash and .artifact.python_link_detected==false)|
              {target,release,abi,compiler_sha256,runtime_sha256,elf:.artifact.sha256}' \
              "$work/$key/probe.build.json" >"$key.build.json"
    done
done
cat reference.txt
