#!/usr/bin/env bash
# Recheck the portable matrix against frozen inputs without executing any ELF.
# An aggregate count cannot detect a duplicate or an entry replaced by a new one.
set -euo pipefail
cd "$(dirname "$0")"/..
matrix=${1:?matrix.json}
diagnostics=${2:?diagnostics.tsv}
refs=$(mktemp)
trap 'rm -f -- "$refs"' EXIT
for name in semantics extra library ecosystem adapters upstream demos apps generated;do
    ref=tests/$name.reference.json
    if [[ $name == generated ]];then ref=tests/generated/reference.json;fi
    jq -ce --arg name "$name" --arg hash "$(sha256sum "$ref"|cut -d' ' -f1)" '
        select(.oracle and .passed==.total and .version=="Python 3.15.3") |
        {name:$name,hash:$hash,cases:(.results|to_entries|map({
            id:.key,case_sha256:.value.case_sha256,source_sha256:.value.source_sha256,
            scenarios:(.value.runs|length)
        })|sort_by(.id))}' "$ref" >>"$refs"
done
jq -e --slurpfile refs "$refs" --rawfile diagnostics "$diagnostics" '
    def suite($id): .suites[] | select(.suite==$id);
    def valid_suite:
        . as $s | ($refs[] | select(.name==$s.suite)) as $ref |
        .reference_sha256==$ref.hash and .total==(.cases|length) and
        .passed==([.cases[]|select(.status=="passed")]|length) and
        .passed+.restricted==.total and
        ([.cases[]|{id,case_sha256,source_sha256,scenarios}]|sort_by(.id))==$ref.cases and
        all(.cases[]; (.elf_sha256|test("^[0-9a-f]{64}$")) and .scenarios>0 and
            (if .status=="passed" then .diagnostic==null
             else .status=="restricted" and .diagnostic.code=="R301" end));
    def key_cases: [.suites[] | .suite as $s | .cases[] |
        select(.status=="restricted") | $s+"/"+.id] | sort;
    def stages: {P1:["s01","s02","s03"],P2:["s04","s05","s06"],P3:["s07","s08","s09"],
        P4:["s10"],P5:["s11","s12"],P6:["s13","s13a"],P7:["s14","s14a"],P8:["s15"]};
    def app_groups:
        suite("apps") | .cases | group_by(.id[:1]) |
        map(.[0].id[:1] as $g | {group:$g,minimum:({C:8,O:7,M:6}[$g]),
             passed:([.[]|select(.status=="passed")]|length),programs:length,
             inputs:([.[].scenarios]|add)});
    ($diagnostics|split("\n")|map(select(length>0))[1:]|map(split("\t"))) as $d |
    (stages|[.[][]]|sort) as $required |
    (["aarch64","x86_64"] | [.[] as $a | ["generic","optimized"][] | [$a,.]]) as $targets |
    if (.combinations|map([.target,.mode])|sort)!=$targets or
       ($d|map(.[0:2])|unique)!=$targets or any($d[];length!=4 or .[3]!="pass")
    then error("unexpected target/mode or diagnostic failure") else . end |
    [.combinations[] | . as $run |
        ([$d[]|select(.[0:2]==[$run.target,$run.mode])|.[2]]|sort) as $checks |
        ([suite("semantics").cases[]|select(.status=="passed")|.id]|sort) as $ids |
        if (.suites|map(.suite)|sort)!=($refs|map(.name)|sort) or
           any(.suites[]; valid_suite|not) or .total!=([.suites[].total]|add) or
           .passed!=([.suites[].passed]|add) or .total!=.passed+.restricted or
           key_cases!=["ecosystem/attrs_define","ecosystem/legacy_six","upstream/augassign"] or
           ($required-$ids)!=[] or ($checks|length)!=37 or ($checks|unique|length)!=37 or
           (app_groups|map(.group))!=["C","M","O"] or
           any(app_groups[]; .programs!=10 or .passed<.minimum)
        then error("inconsistent cases: "+.target+" "+.mode)
        else {target,mode,semantic_checks:($required|length),applications:app_groups,
              diagnostic_checks:($checks|length),diagnostics:$checks} end
    ] as $rows |
    if ($rows|map(.diagnostics)|unique|length)!=1 then error("different diagnostic sets")
    else {required_semantics:stages,diagnostics:$rows[0].diagnostics,
          combinations:[$rows[]|del(.diagnostics)]} end
' "$matrix"
