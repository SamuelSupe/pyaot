#!/usr/bin/env bash
# Wall-clock gates are per process. Durations across processes are never added.
set -euo pipefail
cd "$(dirname "$0")"/..
duration=${1:-3600}
out=${2:-reports/soak}
target=${CARGO_TARGET_DIR:-$PWD/target}
export PYAOT=${PYAOT:-$target/release/pyaot}
mkdir -p "$out"
out=$(realpath "$out")
declare -a pids=()
for arch in ${PYAOT_ARCHES:-aarch64 x86_64};do
    for mode in ${PYAOT_MODES:-generic optimized};do
        key=$arch-$mode
        PYAOT_TARGET="$arch" PYAOT_MODE="$mode" scripts/soak.sh "$duration" "$out/$key" >"$out/$key.log" 2>&1 &
        pids+=("$!")
    done
done
result=0
for pid in "${pids[@]}";do wait "$pid" || result=1;done
for f in "$out"/*.log;do echo "$f";tail -2 "$f";done
exit "$result"
