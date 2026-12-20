#!/usr/bin/env bash
# Repeat the complete upstream application slice without project-specific
# options. Keep the frozen suite, CPython records and execution inputs intact.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")"/..
out=${1:?fresh output directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
export APP_COMPILER
APP_COMPILER=$(realpath "${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}")
sha256sum "$APP_COMPILER" >"$out/compiler.sha256"
sha256sum tests/{applications.json,apps.sha256,apps.reference.json} >"$out/inputs.sha256"
# Fail if a future application needs a third kind of project option.
jq -e 'all(.cases[]; (keys-["id","input","runs","roots","resources"])==[])' \
    tests/applications.json >/dev/null
cat >"$out/compiler.sh" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
args=()
while (($#));do
    case "$1" in
        --root|--resource) shift 2;;
        --root=*|--resource=*|--include*|--adapter*|--defer-dynamic-code) exit 2;;
        *) args+=("$1");shift;;
    esac
done
exec "$APP_COMPILER" "${args[@]}"
SH
chmod +x "$out/compiler.sh"
export PYAOT="$out/compiler.sh" PYAOT_SUITES=applications
export PYAOT_ARCHES='aarch64 x86_64' PYAOT_MODES='generic optimized'
unset PYAOT_KEEP PYAOT_LIB
rc=0
bash scripts/verify.sh "$out/raw" >"$out/run.log" 2>&1 || rc=$?
test "$rc" -le 1
digest=$(sha256sum tests/apps.reference.json|cut -d' ' -f1)
for arch in $PYAOT_ARCHES;do
    for mode in $PYAOT_MODES;do
        key=$arch-$mode
        jq -e --slurpfile suite tests/applications.json --slurpfile ref tests/apps.reference.json \
            --arg arch "$arch" --arg mode "$mode" --arg digest "$digest" '
            . as $report | $ref[0] as $gold |
            if .oracle==false and .selected==[] and .mode==$mode and .target==$arch and
               .reference_sha256==$digest and .suite_sha256==$gold.suite_sha256 and
               .total==($suite[0].cases|length) and .restricted==0 and
               (.results|keys)==($gold.results|keys) and
               all($suite[0].cases[]; . as $c | $report.results[$c.id] as $r | $gold.results[$c.id] as $g |
                 $r.case_sha256==$g.case_sha256 and $r.source_sha256==$g.source_sha256 and
                 ($r.pass==true or $r.pass==false) and
                 (if $r.built then $r.artifact.arch==$arch and $r.artifact.problems==[] and
                    $r.artifact.python_link_detected==false and ($r.runs|length)==($g.runs|length) and
                    (if $r.pass then $r.runs==$g.runs else $r.runs!=$g.runs end)
                  else $r.built==false and $r.build_status==1 and $r.pass==false and ($r.error|length)>0 end) and
                 ($r.pass or $c.roots!=null or $c.resources!=null))
            then {target,mode,total,built,passed,cases:[$suite[0].cases[] |
                    . as $c | $report.results[$c.id] |
                    {id:$c.id,input,omitted:($c|{roots,resources}|with_entries(select(.value!=null))),
                     built,pass,elf_sha256:.artifact.sha256,exit_statuses:[.runs[]?.status]}]}
            else error("incomplete comparison or unexpected application regression") end
        ' "$out/raw/$key-apps.json" >"$out/$key.json"
    done
done
jq -se 'if length==4 and (map([.cases[]|{id,built,pass,exit_statuses}])|unique|length)==1
        then {format:1,scope:"No --root or --resource. Frozen application inputs and reference.",
              combinations:.}
        else error("review target differences") end' "$out"/*-generic.json "$out"/*-optimized.json >"$out/summary.json"
jq -c '.combinations[]|{target,mode,total,built,passed,misses:[.cases[]|select(.pass==false)|.id]}' "$out/summary.json"
