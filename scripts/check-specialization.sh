#!/usr/bin/env bash
# Run the same frozen inputs under each individual release switch. Verify
# both the results and the decisions made during code generation.
set -euo pipefail
cd "$(dirname "$0")"/..
out=${1:?fresh output directory}
compiler=$(realpath "${PYAOT:?set the path to the compiler}")
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
sha256sum tests/{extra,semantics}.reference.json tests/cases/{s15,check_scalar_exit,check_scalar_effects}.py >"$out/inputs.sha256"
for id in s15 scalar_exit scalar_effects;do
    src=tests/cases/check_$id.py
    suite=extra
    if [[ $id == s15 ]];then src=tests/cases/s15.py; suite=semantics;fi
    jq -je --arg id "$id" --arg sha "$(sha256sum "$src"|cut -d' ' -f1)" '.results[$id] |
        select(.pass and .source_sha256==$sha and (.runs|length)==1 and .runs[0].status==0 and
               .runs[0].stderr=="" and .runs[0].files=={}) | .runs[0].stdout' \
        "tests/$suite.reference.json" >"$out/$id.expected"
    for arch in aarch64 x86_64;do
        runner=()
        if [[ $arch != "$(uname -m)" ]];then
            lib="/usr/$arch-linux-gnu/lib"
            case "$arch" in
                aarch64) loader=ld-linux-aarch64.so.1;;
                x86_64) loader=ld-linux-x86-64.so.2;;
            esac
            runner=("$lib/$loader" --library-path "$lib")
        fi
        for mode in generic release no-specialize no-scalar no-range no-integer-guards no-slot-opt;do
            key=$arch-$id-$mode
            opts=()
            if [[ $mode != generic ]];then opts+=(--release);fi
            if [[ $mode == no-* ]];then opts+=("--$mode");fi
            "$compiler" build "$src" --target "$arch" "${opts[@]}" -o "$work/main" \
                --jobs 1 --cache-dir "$work/cache" >"$out/$key.log" 2>&1
            (cd "$work"; PYAOT_STATS=1 timeout 45 "${runner[@]}" ./main) >"$out/$key.out" 2>"$out/$key.err"
            cmp "$out/$id.expected" "$out/$key.out"
            [[ $(wc -l <"$out/$key.err") == 1 ]]
            sed -n 's/^pyaot-stats //p' "$out/$key.err" >"$work/stats.json"
            jq -ce --arg arch "$arch" --arg id "$id" --arg mode "$mode" --slurpfile stats "$work/stats.json" \
                --arg digest "$(sha256sum "$work/main"|cut -d' ' -f1)" '
                select(.status=="built" and .artifact.sha256==$digest and .artifact.arch==$arch and
                       .release==($mode!="generic") and .artifact.python_link_detected==false and
                       .artifact.problems==[] and ($stats|length)==1 and
                       $stats[0].remaining==0 and $stats[0].tracked_remaining==0) |
                {arch:$arch, case:$id, mode:$mode, compiler_sha256, runtime_sha256, abi, elf_sha256:$digest,
                 specialize, stats:$stats[0], functions:.optimizations,
                 generated:{slots:([.optimizations[].elided_copies]|add),integer:.integer_guards,
                    scalar:([.optimizations[]|select(.scalar==true)]|length),
                    range:([.optimizations[]|.virtual_ranges//0]|add)}}
            ' "$work/main.build.json" >>"$out/results.jsonl"
        done
        echo "$id on $arch passed all seven configurations"
    done
done
jq -se '
    def transpose_counts:
        . as $all | .[0] | with_entries(.key as $k | .value=([$all[][$k]]|add));
    group_by(.arch,.mode) | map(
        .[0].mode as $m |
        ($m!="generic" and $m!="no-specialize") as $on |
        {slots:($on and $m!="no-slot-opt"), integer:($on and $m!="no-integer-guards"),
         scalar:($on and $m!="no-scalar"), range:($on and $m!="no-scalar" and $m!="no-range")} as $flags |
        if (map(.case)|sort)==["s15","scalar_effects","scalar_exit"] and all(.[]; .specialize==$flags) then
            {arch:.[0].arch, mode:$m, flags:$flags, cases:length,
             generated:(map(.generated)|transpose_counts)}
        else error("unexpected input or switch settings: "+$m) end
    ) | if length==14 and all(.[];
        . as $row | all(.flags|keys[]; . as $name | ($row.generated[$name]>0)==$row.flags[$name]))
        then . else error("optimization decisions disagree with requested settings") end
' "$out/results.jsonl" >"$out/summary.json"
