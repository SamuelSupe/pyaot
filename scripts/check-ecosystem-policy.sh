#!/usr/bin/env bash
# Keep the dependency graph fixed. Measure which projects need deferred
# diagnostics even when their exercised paths never execute dynamic code.
set -euo pipefail
cd "$(dirname "$0")"/..
compiler=$(realpath "${PYAOT:?set the path to the compiler}")
out=${1:?fresh output directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
spec=tests/ecosystem.json
base=$(realpath "tests/$(jq -er '.base' "$spec")")
sha256sum "$spec" tests/ecosystem.reference.json >"$out/inputs.sha256"
mkdir "$out/default" "$out/deferred"
check() {
    local policy=$1 log="$out/$1/$id" rc=0
    shift
    "$compiler" check "$source" "${opts[@]}" "$@" --report "$log.json" >"$log.out" 2>"$log.err" || rc=$?
    if [[ $rc == 0 ]];then
        jq -e --arg src "$hash" --arg policy "$policy" '
            .status=="lowered" and .defer_dynamic_code==($policy=="deferred") and
            any(.sources[]; .module=="__main__" and .sha256==$src)
        ' "$log.json" >/dev/null
    else
        [[ $policy == default && $rc == 1 && $defer == true ]]
        jq -e '.status=="failed" and .dynamic_code.scan_complete and
            .dynamic_code.calls==(.diagnostics|length) and .dynamic_code.calls>0 and
            all(.diagnostics[]; .code=="E301" and .import_chain[-1]==.module)' "$log.json" >/dev/null
    fi
}
while read -r item;do
    id=$(jq -er '.id' <<<"$item")
    source="$base/$(jq -er '.input' <<<"$item")"
    hash=$(sha256sum "$source"|cut -d' ' -f1)
    [[ $hash == "$(jq -er --arg id "$id" '.results[$id].source_sha256' tests/ecosystem.reference.json)" ]]
    defer=$(jq -r '.defer_dynamic_code // false' <<<"$item")
    mapfile -t opts < <(jq -r --arg base "$base" '
        (.roots[]? | "--root", ($base+"/"+.)), (.include[]? | "--include", .),
        (.resources[]? | "--resource", .), (.adapters[]? | "--adapter", .),
        (.distributions[]? | "--distribution", .), (.entry_points[]? | "--entry-point", .),
        (.collect_data[]? | "--collect-data", .)' <<<"$item")
    check default
    if [[ $defer == true ]];then check deferred --defer-dynamic-code;fi
    jq -ce --arg id "$id" --argjson defer "$defer" '
        {id:$id,declared_defer:$defer,default:.status,
         blocker:(if .status=="failed" then .diagnostics[0] else null end),
         blockers:[.diagnostics[] | select(.code=="E301")],
         adapter_candidates:(.dynamic_code.adapter_candidates // [])}
    ' "$out/default/$id.json" >>"$out/cases.jsonl"
done < <(jq -c '.cases[]' "$spec")
jq -se --slurpfile spec "$spec" --arg cc "$(sha256sum "$compiler"|cut -d' ' -f1)" '
    if (map(.id)|sort)!=($spec[0].cases|map(.id)|sort) then error("missing program") else
        {compiler_sha256:$cc,programs:length,default_lowered:(map(select(.default=="lowered"))|length),
         declared_defer:(map(select(.declared_defer))|length),
         blocking_modules:([.[]|.id as $id|.blockers[]|{id:$id,module,file,line,column,builtin}]
              |group_by(.module)|map({module:.[0].module,programs:(map(.id)|unique),
                    sites:(map(del(.id))|unique)})|sort_by([-(.programs|length),.module])),
         cases:.} end
' "$out/cases.jsonl" >"$out/summary.json"
jq -c 'del(.cases)' "$out/summary.json"

# Preserve every other option and all frozen case digests. A failed check
# must also be an E301 at build time. Run every entry which passed the check.
export POLICY_COMPILER="$compiler"
cat >"$out/default-policy.sh" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
args=()
for arg in "$@";do
    if [[ $arg != --defer-dynamic-code ]];then args+=("$arg");fi
done
exec "$POLICY_COMPILER" "${args[@]}"
SH
chmod +x "$out/default-policy.sh"
export PYAOT="$out/default-policy.sh" PYAOT_SUITES=ecosystem
export PYAOT_ARCHES='aarch64 x86_64' PYAOT_MODES='generic optimized'
unset PYAOT_KEEP
rc=0
bash scripts/verify.sh "$out/raw" >"$out/run.log" 2>&1 || rc=$?
test "$rc" -le 1
reference=tests/ecosystem.reference.json
for arch in $PYAOT_ARCHES;do
    for mode in $PYAOT_MODES;do
        jq -ce --slurpfile checks "$out/summary.json" --slurpfile ref "$reference" \
            --arg arch "$arch" --arg mode "$mode" --arg sha "$(sha256sum "$reference"|cut -d' ' -f1)" '
            . as $run | $ref[0] as $gold |
            if .oracle==false and .selected==[] and .mode==$mode and .target==$arch and
               .reference_sha256==$sha and .suite_sha256==$gold.suite_sha256 and
               .total==$checks[0].programs and .built==$checks[0].default_lowered and
               .passed==.built and .restricted==0 and (.results|keys)==($gold.results|keys) and
               all($checks[0].cases[]; . as $case | $run.results[.id] as $r | $gold.results[.id] as $g |
                   $r.case_sha256==$g.case_sha256 and $r.source_sha256==$g.source_sha256 and
                   (if $case.default=="lowered" then
                       $r.built and $r.pass and $r.artifact.arch==$arch and
                       $r.artifact.python_link_detected==false and $r.artifact.problems==[] and
                       $r.runs==$g.runs
                    else $r.built==false and $r.pass==false and $r.build_status==1 and
                       ($r.error|contains("[E301]")) end))
            then {target,mode,total,built,passed,
                  rejected:[.results|to_entries[]|select(.value.built==false)|.key]}
            else error("default build does not match check or reference: "+$arch+" "+$mode) end
        ' "$out/raw/$arch-$mode-ecosystem.json" |tee -a "$out/runs.jsonl"
    done
done
