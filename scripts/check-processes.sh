#!/usr/bin/env bash
# Native checks for worker startup, process cleanup, fork and queue recovery.
set -euo pipefail
cd "$(dirname "$0")"/..
target=${CARGO_TARGET_DIR:-$PWD/target}
cc=${PYAOT:-$target/release/pyaot}
out=${1:-reports/processes}
mkdir -p "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cat >"$out/expected" <<'EOF'
spawn 2
forkserver 4
fork 6
stopped 6
preserved replacement
EOF
cat >"$out/uuid.expected" <<'EOF'
fork 4 8192
spawn 4 8192
forkserver 4 8192
unique 24576
EOF
cat >"$out/fork.expected" <<'EOF'
pending request preserved
resolver and fork 64
EOF
for method in fork spawn forkserver; do
    for side in writer reader; do echo "$method $side recovered"; done
done >"$out/queue.expected"
printf 'target\tmode\tcleanup\twrong_channel\tuuid_v1\tfork_after_io\tqueue_recoveries\n' >"$out/results.tsv"
for arch in ${PYAOT_ARCHES:-aarch64 x86_64}; do
    runner=()
    if [[ "$arch" != "$(uname -m)" ]]; then
        lib="/usr/$arch-linux-gnu/lib"
        case "$arch" in
            aarch64) ld=ld-linux-aarch64.so.1 ;;
            x86_64) ld=ld-linux-x86-64.so.2 ;;
            *) exit 2 ;;
        esac
        runner=("$lib/$ld" --library-path "$lib")
    fi
    for mode in ${PYAOT_MODES:-generic optimized}; do
        extra=()
        if [[ "$mode" == optimized ]]; then extra+=(--release); fi
        id="$arch-$mode"
        "$cc" build tests/boundary/process_cleanup.py --target "$arch" "${extra[@]}" \
            --jobs "${PYAOT_COMPILER_JOBS:-4}" --cache-dir "${PYAOT_CACHE_DIR:-$work/cache}" \
            -o "$work/app" >"$out/$id.log" 2>&1
        cp "$work/app.build.json" "$out/$id.build.json"
        run=(timeout -k 3 90 "${runner[@]}" "$work/app")
        "${run[@]}" >"$out/$id.out" 2>"$out/$id.err"
        diff -u "$out/expected" "$out/$id.out"
        grep -q '3 leaked semaphore objects' "$out/$id.err"
        grep -q '3 leaked shared_memory objects' "$out/$id.err"
        rc=0
        "${run[@]}" --pyaot-multiprocessing-worker </dev/null \
            >"$out/$id.channel.out" 2>"$out/$id.channel.err" || rc=$?
        [[ "$rc" == 1 && ! -s "$out/$id.channel.out" ]]
        grep -q 'OSError' "$out/$id.channel.err"
        "$cc" build tests/boundary/uuid_processes.py --target "$arch" "${extra[@]}" \
            --jobs "${PYAOT_COMPILER_JOBS:-4}" --cache-dir "${PYAOT_CACHE_DIR:-$work/cache}" \
            -o "$work/uuids" >"$out/$id.uuid.log" 2>&1
        cp "$work/uuids.build.json" "$out/$id.uuid.build.json"
        timeout -k 3 180 "${runner[@]}" "$work/uuids" >"$out/$id.uuid.out" 2>"$out/$id.uuid.err"
        diff -u "$out/uuid.expected" "$out/$id.uuid.out"
        test ! -s "$out/$id.uuid.err"
        "$cc" build tests/boundary/fork_after_io.py --target "$arch" "${extra[@]}" \
            --jobs "${PYAOT_COMPILER_JOBS:-4}" --cache-dir "${PYAOT_CACHE_DIR:-$work/cache}" \
            -o "$work/fork" >"$out/$id.fork.log" 2>&1
        cp "$work/fork.build.json" "$out/$id.fork.build.json"
        timeout -k 3 120 "${runner[@]}" "$work/fork" --pending >"$out/$id.fork.out" 2>"$out/$id.fork.err"
        diff -u "$out/fork.expected" "$out/$id.fork.out"
        test ! -s "$out/$id.fork.err"
        "$cc" build tests/boundary/queue_contention.py --target "$arch" "${extra[@]}" \
            --jobs "${PYAOT_COMPILER_JOBS:-4}" --cache-dir "${PYAOT_CACHE_DIR:-$work/cache}" \
            -o "$work/queue" >"$out/$id.queue.log" 2>&1
        cp "$work/queue.build.json" "$out/$id.queue.build.json"
        recovered=0
        for round in {1..4}; do
            log="$out/$id.queue.$round"
            timeout -k 3 120 "${runner[@]}" "$work/queue" >"$log.out" 2>"$log.err"
            diff -u "$out/queue.expected" "$log.out"
            test ! -s "$log.err"
            recovered=$((recovered + $(wc -l <"$log.out")))
        done
        printf '%s\t%s\tPASS\tPASS\tPASS\tPASS\t%d\n' "$arch" "$mode" "$recovered" | tee -a "$out/results.tsv"
    done
done
