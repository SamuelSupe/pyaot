#!/usr/bin/env bash
# Recompute this independent campaign from the generated sources and transcripts.
set -euo pipefail
export LC_ALL=C
cd "${1:?generated program report directory}"
cmp control/expected.py control/reduced.py
grep -q 'E301' control/diagnostic.log
for seed in 314159 271828 161803 141421;do
    (
        cd "$seed"
        sha256sum --quiet -c sources.sha256
        suite=$(sha256sum suite.json |cut -d' ' -f1)
        ref=$(sha256sum reference.json |cut -d' ' -f1)
        for arch in aarch64 x86_64;do
            for mode in generic optimized;do
                id=$arch-$mode
                jq -ne --argjson seed "$seed" --arg a "$arch" --arg m "$mode" \
                    --arg suite "$suite" --arg ref "$ref" --rawfile hashes sources.sha256 \
                    --slurpfile oracle reference.json --slurpfile native "$id.json" \
                    --slurpfile builds "$id-builds.json" --slurpfile spec suite.json '
                    $oracle[0] as $o | $native[0] as $n | $builds[0] as $b |
                    ($hashes | split("\n") | map(select(length>0)|split("  ")|
                      {key:.[1], value:.[0]}) | from_entries) as $files |
                    ($spec[0].cases|map(.id)) as $ids |
                    if $o.oracle and $o.version=="Python 3.15.3" and $o.suite_sha256==$suite and
                       $n.oracle==false and $n.target==$a and $n.mode==$m and
                       $n.suite_sha256==$suite and $n.reference_sha256==$ref and
                       $o.passed==16 and $n.passed==16 and $n.built==16 and $n.restricted==0 and
                       ($ids|length)==16 and ($o.results|keys)==$ids and ($n.results|keys)==$ids and
                       ($b|length)==16 and ($b|map(.compiler_sha256)|unique|length)==1 and
                       ($b|map(.runtime_sha256)|unique|length)==1 and
                       all(range(0;16); . as $i | $ids[$i] as $key |
                         $o.results[$key] as $r | $n.results[$key] as $v |
                         $v.built and $v.pass and $r.pass and $v.case_sha256==$r.case_sha256 and
                         $r.input==$spec[0].cases[$i].input and $v.input==$r.input and
                         $r.source_sha256==$files[$r.input] and $v.source_sha256==$r.source_sha256 and
                         $v.artifact.arch==$a and $v.artifact.python_link_detected==false and
                         $v.artifact.sha256==$b[$i].elf and $v.runs==$r.runs and
                         ($r.runs|length)==1 and $r.runs[0].status==0 and $r.runs[0].stderr=="" and
                         ($r.runs[0].stdout|split("\n")|map(select(length>0)|split(" ")[0]|tonumber))
                           ==[range($i*64;($i+1)*64)])
                    then {seed:$seed,arch:$a,mode:$m,batches:$n.passed,specimens:($n.passed*64),
                          compiler_sha256:$b[0].compiler_sha256,runtime_sha256:$b[0].runtime_sha256,
                          oracle_sha256:$o.oracle_sha256}
                    else error("incomplete or mismatched campaign \($seed) \($a) \($m)") end'
            done
        done
    )
done | jq -se '
    if length==16 and (map(.compiler_sha256)|unique|length)==1 and
       (map(.oracle_sha256)|unique|length)==1 and
       all(group_by(.arch)[];map(.runtime_sha256)|unique|length==1)
    then {seeds:map(.seed)|unique, batches:(unique_by(.seed)|map(.batches)|add),
          specimens:(unique_by(.seed)|map(.specimens)|add),
          combinations:[group_by(.arch,.mode)[]|{arch:.[0].arch,mode:.[0].mode,
            batches:(map(.batches)|add),specimens:(map(.specimens)|add)}], results:.}
    else error("missing campaign run or inconsistent toolchain") end'
