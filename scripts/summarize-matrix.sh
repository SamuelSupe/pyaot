#!/usr/bin/env bash
# Reduce full verify.sh results to an inventory that can travel with a kit.
# Validate every case ID and the frozen reference, including restricted cases.
set -euo pipefail
cd "$(dirname "$0")"/..
matrix=$(realpath "${1:?verify.sh output directory}")
dest=${2:?output JSON file}
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$(dirname "$dest")"
for suite in semantics extra library ecosystem adapters upstream demos apps generated;do
    ref=tests/$suite.reference.json
    if [[ $suite == generated ]];then ref=tests/generated/reference.json;fi
    digest=$(sha256sum "$ref" |cut -d' ' -f1)
    for arch in ${PYAOT_ARCHES:-aarch64 x86_64};do
        for mode in ${PYAOT_MODES:-generic optimized};do
            key=$arch-$mode-$suite
            echo "Checking $key" >&2
            jq -e --slurpfile ref "$ref" --arg digest "$digest" --arg suite "$suite" \
                --arg arch "$arch" --arg mode "$mode" '
              . as $run | $ref[0] as $gold |
              if .format==1 and .oracle==false and .mode==$mode and .target==$arch and
                 .selected==[] and .total>0 and .built==.total and .total==(.results|length) and
                 .total==(.passed+.restricted) and .passed==([.results[]|select(.pass==true)]|length) and
                 .reference_sha256==$digest and .suite_sha256==$gold.suite_sha256 and
                 $gold.oracle==true and $gold.version=="Python 3.15.3" and
                 (.results|keys)==($gold.results|keys) and
                 all(.results|to_entries[]; . as $case | $gold.results[.key] as $expected |
                     .value | .built and .artifact.arch==$arch and
                     .artifact.python_link_detected==false and .artifact.problems==[] and
                     .case_sha256==$expected.case_sha256 and .source_sha256==$expected.source_sha256 and
                     (if .pass then .runs==$expected.runs and (.restricted!=true)
                      else .restricted==true and .diagnostic.code=="R301" and
                        (($suite=="ecosystem" and ($case.key=="legacy_six" or $case.key=="attrs_define")) or
                         ($suite=="upstream" and $case.key=="augassign")) end))
              then {suite:$suite, target, mode, execution, total, passed, restricted, reference_sha256,
                cases:(.results|to_entries|map({id:.key, input:.value.input,
                    case_sha256:.value.case_sha256, source_sha256:.value.source_sha256,
                    scenarios:(.value.runs|length), elf_sha256:.value.artifact.sha256,
                    status:(if .value.pass then "passed" else "restricted" end)}
                    + (if .value.restricted then {diagnostic:(.value.diagnostic|{code,target,site})} else {} end)))}
              else error("incomplete or inconsistent test results for " + $suite) end
            ' "$matrix/$key.json" >"$scratch/$key.json"
        done
    done
done
jq -s -e '
    if (group_by(.target,.mode)|map(map(.suite)|sort)|unique|length)!=1 then
        error("missing test suites") else . end |
    {format:1, reference:"CPython 3.15.3", scope:"Frozen project fixtures. A restriction is not a passing comparison.",
     combinations:(group_by(.target,.mode) | map({
        target:.[0].target, mode:.[0].mode, execution:.[0].execution,
        total:(map(.total)|add), passed:(map(.passed)|add), restricted:(map(.restricted)|add),
        suites:map(del(.target,.mode,.execution))
     }))}
' "$scratch"/*.json >"$scratch/summary"
cp "$scratch/summary" "$dest"
jq -c '.combinations[]|del(.suites)' "$dest"
