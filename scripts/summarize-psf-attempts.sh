#!/usr/bin/env bash
# Report failed attempts separately from the completed inventory.
set -euo pipefail
export LC_ALL=C
cd "${1:?candidate report directory}"
shopt -s nullglob
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
: >"$tmp/attempts"
for groups in quality/{psf-attempts,psf-main-attempts}/*/groups.tsv;do
    dir=${groups%/*}
    id=${dir##*/}
    statuses=("$dir"/*.status)
    test "${#statuses[@]}" = 1
    rc=$(cat "${statuses[0]}")
    [[ $id =~ ^[a-zA-Z0-9_-]+$ && $rc =~ ^[1-9][0-9]*$ ]]
    test -s "raw/$id.tar.xz"
    key=$(jq -er 'select(.backend=="native") | .architecture+"-"+.mode' "$dir/summary.json")
    current="psf/$key"
    jq -r '[.group+".build.json",.compiler_sha256,.runtime_sha256,.target,.elf_sha256]|@tsv' \
        "$current/groups.jsonl" |sort |cmp - "$groups"
    if [[ $dir == quality/psf-main-attempts/* ]];then
        # A completed main run with failed assertions never enters the
        # reference set. Match the exact missing passes to reported failures.
        xz -dc "$dir/events.tsv.xz" >"$tmp/previous"
        awk -F '\t' '$3=="PASS"{print $1 "\t" $2}' "$tmp/previous" |sort >"$tmp/passed"
        awk -F '\t' '$3=="FAIL"{print $1 "\t" $2}' "$tmp/previous" |sort >"$tmp/failed"
        test -s "$tmp/failed"
        xz -dc "$current/native.tsv.xz" |awk -F '\t' '$3=="PASS"{print $1 "\t" $2}' |sort >"$tmp/current"
        comm -23 "$tmp/passed" "$tmp/current" |cmp - /dev/null
        comm -13 "$tmp/passed" "$tmp/current" |cmp - "$tmp/failed"
        jq -Rne --arg id "$id" --arg key "$key" --argjson rc "$rc" \
            --slurpfile old "$dir/summary.json" --slurpfile rerun "$current/native.json" '
            [inputs | split("\t") | {module:.[0],test:.[1],event:"FAIL"}] as $failed |
            ($failed | map(.module)) as $modules |
            def inventory: [.results[] | {module,group,methods,skip,excluded,xfail,end_markers,
                                         outcomes:(.pass+.fail)}];
            if ($old[0].incomplete|sort)==($modules|unique) and $rerun[0].incomplete==[] and
               ($old[0]|inventory)==($rerun[0]|inventory) and
               ($old[0].totals.fail==($failed|length)) and
               ($old[0].totals.pass+$old[0].totals.fail==$rerun[0].totals.pass) and
               all($old[0].results[]; .module as $m | .end_markers==1 and .error==0 and .xpass==0 and
                   .fail==([$modules[]|select(.==$m)]|length) and
                   (if .fail==0 then .ok==1 and .rc==0 else .ok==0 and .rc!=0 end))
            then {attempt:$id,combination:$key,exit:$rc,archive:("raw/"+$id+".tar.xz"),
                  same_group_binaries:true,same_main_passes:false,main_failures:$failed,
                  prior_totals:$old[0].totals,additional_failures:[]}
            else error("inconsistent main run: "+$id) end
        ' <"$tmp/failed" >>"$tmp/attempts"
        continue
    fi
    jq -se 'length==2 and .[0].incomplete==[] and (map(del(.results[].seconds))|unique|length)==1' \
        "$dir/summary.json" "$current/native.json" >/dev/null
    for events in "$dir/events.tsv.xz" "$current/native.tsv.xz";do
        xz -dc "$events" |grep $'\tPASS$' |sha256sum |cmp - "$dir/main-pass.sha256"
    done

    : >"$tmp/failures"
    for file in "$dir"/replays/*/[0-9]*/*.tsv;do
        round=${file%/*}
        round=${round##*/}
        IFS=$'\t' read -r group module exit_code ok _ <"$file"
        [[ $round =~ ^[1-9][0-9]*$ && $file == "$dir/replays/$module/$round/$module.tsv" ]]
        sed -n "${round}p" "$dir/replays/$module/results.tsv" |cmp - "$file"
        if [[ $ok == 1 && $exit_code == 0 ]];then continue;fi
        awk -F '\t' -v m="$module" -v n="$round" -v rc="$exit_code" -v g="$group" '
            NR==FNR {expected=$9+$10+$12; next}
            $1=="FAIL" || $1=="ERROR" || $1=="XPASS" {
                print g "\t" m "\t" n "\t" rc "\t" $1 "\t" $2; found++
            }
            END{if(!found || found!=expected)exit 1}
        ' "$file" "${file%.tsv}.out" >>"$tmp/failures"
    done
    test -s "$tmp/failures"
    jq -Rnc --arg id "$id" --arg key "$key" --argjson rc "$rc" '
        {attempt:$id,combination:$key,exit:$rc,archive:("raw/"+$id+".tar.xz"),
         same_group_binaries:true,same_main_passes:true,
         additional_failures:[inputs|split("\t")|
            {group:.[0],module:.[1],round:(.[2]|tonumber),exit:(.[3]|tonumber),event:.[4],test:.[5]}]}
    ' <"$tmp/failures" >>"$tmp/attempts"
done
jq -s 'if (map(.attempt)|unique|length)==length then . else error("duplicate attempt") end' "$tmp/attempts"
