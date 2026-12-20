#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"/..
out=${1:-reports/memory}
target=${CARGO_TARGET_DIR:-$PWD/target}
cc=${PYAOT:-$target/release/pyaot}
mkdir -p "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cache=()
if test -n "${PYAOT_CACHE_DIR:-}"; then
    cache=(--cache-dir "$PYAOT_CACHE_DIR" --jobs "${PYAOT_COMPILER_JOBS:-2}")
fi
valgrind --version > "$out/valgrind.version"
uname -m > "$out/architecture"
build(){
    "$cc" build "$1" -o "$work/app" "${flags[@]}" "${cache[@]}" >>"$out/build.log" 2>&1
}
stats(){
    local id=$1;shift
    PYAOT_STATS=1 timeout "${PYAOT_MEMORY_TIMEOUT:-300}" "$work/app" "$@" >"$out/$id.out" 2>"$out/$id.log"
    sed -n 's/^pyaot-stats //p' "$out/$id.log" >"$out/$id.json"
    jq -e '.tracked_remaining==0 and .remaining==0 and .collections>0' "$out/$id.json" >/dev/null
}
cases=(
    s06 s13a s14 check_reenter check_hash_keys check_slots check_metaclass
    check_builtin_subclasses check_copy_graph check_partial_dispatch check_lazy_annotations
    check_task_group check_readiness check_finalize check_weakrefs check_resurrection
    check_discarded_generator check_weak_containers check_cell_lifetime check_class_cells
    check_closure_cells check_cleanup_edges check_prepared_mapping check_prepared_anno
    check_class_replace check_class_reentry check_instance_state check_weakproxy
    check_proxy_reenter lib_descriptor_binding lib_allocation_limits lib_reverse_descriptors
    lib_xml_dtd lib_surrogate_json lib_sql_functions lib_sql_aggregate lib_sql_hooks lib_sql_blob
    lib_sql_backup lib_spawn_errors lib_async_child_watch lib_async_loops lib_async_runner
    lib_async_gather lib_async_shutdown lib_async_process lib_async_fd lib_async_kill
)
printf 'mode\tcase\tinterval\tcompiler_sha256\truntime_sha256\telf_sha256\n' >"$out/results.tsv"
: >"$out/build.log"
for mode in generic optimized;do
    flags=()
    if test "$mode" = optimized;then flags+=(--release);fi
    build tests/boundary/memory.py
    jq -e --arg mode "$mode" '
        select(.status=="built" and .release==($mode=="optimized") and
               .artifact.python_link_detected==false and .artifact.problems==[]) |
        {compiler_sha256,runtime_sha256,target,release,elf_sha256:.artifact.sha256}
    ' "$work/app.build.json" >"$out/$mode-baseline.json"
    stats "$mode-normal" normal
    printf 'recursion\nreleased\n' |cmp - "$out/$mode-normal.out"
    # The address limit makes the actual Vec::try_reserve_exact fail before
    # any memory is committed. Remains in effect only for this one subprocess.
    (ulimit -v 393216; stats "$mode-limited" limited)
    printf 'memory\n10\n' |cmp - "$out/$mode-limited.out"
    echo "$mode depth, iterative release and allocation failure passed"
    for test in "${cases[@]}";do
        build "tests/cases/$test.py"
        # Full-heap trial deletion at every safe point is practical for
        # focused lifetime tests. Large imports use a recorded cadence.
        case "$test" in
            s14|check_task_group|check_readiness|lib_async_*) interval=1024 ;;
            lib_descriptor_binding|lib_spawn_errors|check_copy_graph|check_builtin_subclasses|check_partial_dispatch|check_lazy_annotations|check_prepared_anno|lib_sql_*|lib_xml_*|lib_surrogate_json) interval=128 ;;
            *) interval=1 ;;
        esac
        interval=${PYAOT_MEMORY_INTERVAL:-$interval}
        PYAOT_GC_STRESS=$interval stats "$mode-stress-$test"
        jq -e '.stress_collections > 0' "$out/$mode-stress-$test.json" >/dev/null
        timeout 150 valgrind --quiet --tool=memcheck --error-exitcode=91 --leak-check=full \
            --errors-for-leak-kinds=definite,indirect --show-leak-kinds=definite,indirect \
            --log-file="$out/$mode-$test.valgrind" "$work/app" >"$out/$mode-$test.out" 2>"$out/$mode-$test.err"
        if test "$test" = s06;then
            # Stress collection reclaims the detached cycle before the explicit
            # gc.collect() call. Its count is allowed to differ, alias behavior is not.
            printf "True [[...], 'alive']\nTrue\n" | cmp - "$out/$mode-$test.out"
            printf "True [[...], 'alive']\nFalse\n" | cmp - "$out/$mode-stress-$test.out"
        else
            cmp "$out/$mode-$test.out" "$out/$mode-stress-$test.out"
        fi
        test ! -s "$out/$mode-$test.err"
        jq -er --arg mode "$mode" --arg test "$test" --arg interval "$interval" '
            select(.status=="built" and .release==($mode=="optimized")) |
            [$mode,$test,$interval,.compiler_sha256,.runtime_sha256,.artifact.sha256] | @tsv
        ' "$work/app.build.json" >>"$out/results.tsv"
        echo "$mode $test memcheck and stress passed"
    done
    jq -se --arg mode "$mode" --argjson total "${#cases[@]}" --slurpfile normal "$out/$mode-normal.json" \
        --slurpfile limited "$out/$mode-limited.json" --slurpfile build "$out/$mode-baseline.json" '
        if length==$total and all(.[]; .stress_collections>0 and .remaining==0 and .tracked_remaining==0)
        then {mode:$mode,build:$build[0],normal:$normal[0],limited:$limited[0],
              memcheck_cases:$total,stress_cases:length,
              intervals:(group_by(.stress_interval)|map({interval:.[0].stress_interval,cases:length})),
              stress_collections:(map(.stress_collections)|add),
              largest_pause_ns:(map(.gc_max_ns)|max),
              remaining:(map(.remaining)|add),tracked_remaining:(map(.tracked_remaining)|add)}
        else error("incomplete stress results for "+$mode) end
    ' "$out/$mode-stress-"*.json >"$out/$mode-summary.json"
done
jq -se --rawfile cases "$out/results.tsv" --arg arch "$(cat "$out/architecture")" \
    --arg version "$(cat "$out/valgrind.version")" --arg compiler "$(sha256sum "$cc"|cut -d' ' -f1)" '
    ($cases|split("\n")[1:-1]|map(split("\t"))) as $rows |
    if length==2 and (map(.build.runtime_sha256)|unique|length)==1 and
       ([$rows[]|.[0:3]]|unique|length)==($rows|length) and
       ([$rows[]|.[0:2]]|unique|length)==($rows|length) and
       ([$rows[]|.[1:3]]|unique|length)*2==($rows|length) and
       (map(.memcheck_cases)|add)==($rows|length) and
       all(.[]; .build.compiler_sha256==$compiler) and
       (.[0].build.runtime_sha256 as $runtime | all($rows[]; .[3]==$compiler and .[4]==$runtime))
    then {architecture:$arch,memcheck:$version,address_limit_kib:393216,results:.}
    else error("inconsistent memory matrix") end
' "$out"/{generic,optimized}-summary.json >"$out/summary.json"
