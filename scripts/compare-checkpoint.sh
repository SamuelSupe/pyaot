#!/usr/bin/env bash
# Compare event multisets. The old native run did not finish successfully,
# so read its actual events rather than claiming those modules passed.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")"/..
psf=$(realpath "${1:?summarize-psf.sh output}")
out=${2:?fresh comparison directory}
mkdir "$out"
# A relocated report may carry the four original baseline files. Keep
# their recorded names independent of the machine used for verification.
base=${3:-.}
relative=reports/checkpoint-abi18/psf
old=$(realpath "$base/$relative")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
(cd "$base";sha256sum "$relative"/{all42-events.tar.gz,ref42-events.tar.gz,summary.json,ref42.json}) >"$out/inputs.sha256"
extract() {
    local name=$1 file=$2 summary=$3 dir="$tmp/$1"
    mkdir "$dir"
    tar -C "$dir" -xzf "$old/$file" --wildcards summary.json '*.out'
    cmp "$old/$summary" "$dir/summary.json"
    awk -F '\t' '$1~/^(PASS|SKIP|ERROR|FAIL|XFAIL|XPASS|EXCLUDED)$/ {
        m=FILENAME;sub(/^.*\//,"",m);sub(/\.out$/,"",m)
        print m "\t" $2 "\t" $1
    }' "$dir"/*.out |sort >"$tmp/$name.events"
    awk -F '\t' '$3=="PASS" {print $1 "\t" $2}' "$tmp/$name.events" >"$tmp/$name.pass"
    test "$(wc -l <"$tmp/$name.pass")" = "$(jq -er .totals.pass "$dir/summary.json")"
}
passes() {
    xz -dc "$1" |awk -F '\t' '$3=="PASS" {print $1 "\t" $2}' |sort
}
extract before all42-events.tar.gz summary.json
extract reference ref42-events.tar.gz ref42.json
comm -12 "$tmp/before.pass" "$tmp/reference.pass" >"$tmp/old-both"
awk -F '\t' '$3=="ERROR"' "$tmp/before.events" >"$out/previous-errors.tsv"
jq -r '.results[].module' "$old/summary.json" |sort -u >"$tmp/old-modules"
jq -r '.results[].module' "$psf/oracle.json" |sort -u >"$tmp/current-modules"
comm -13 "$tmp/old-modules" "$tmp/current-modules" >"$out/added-modules.txt"
comm -23 "$tmp/old-modules" "$tmp/current-modules" >"$out/removed-modules.txt"
passes "$psf/oracle.tsv.xz" >"$tmp/oracle"
for key in aarch64-generic aarch64-optimized x86_64-generic x86_64-optimized;do
    passes "$psf/$key/native.tsv.xz" >"$tmp/native"
    comm -12 "$tmp/oracle" "$tmp/native" >"$tmp/current"
    comm -23 "$tmp/old-both" "$tmp/current" >"$out/$key-lost.tsv"
    comm -13 "$tmp/old-both" "$tmp/current" >"$tmp/added"
    awk -F '\t' 'BEGIN{OFS="\t"}
        FILENAME==ARGV[1]{modules[$1]=1;next}
        FILENAME==ARGV[2]{
            k=$1 FS $2
            if(k in seen) seen[k]=seen[k] "," $3
            else seen[k]=$3
            next
        }
        {print $1,$2,($1 in modules ? ($0 in seen ? seen[$0] : "NO_EXACT_ID") : "NEW_MODULE")}
    ' "$tmp/old-modules" "$tmp/before.events" "$tmp/added" >"$out/$key-added.tsv"
    jq -nce --arg key "$key" --argjson previous "$(wc -l <"$tmp/old-both")" \
        --argjson current "$(wc -l <"$tmp/current")" --argjson missing "$(wc -l <"$out/$key-lost.tsv")" \
        --rawfile added "$out/$key-added.tsv" --slurpfile report "$psf/summary.json" '
        ($added|split("\n")|map(select(length>0)|split("\t")[2])) as $status |
        ([$report[0].combinations[]|select(.architecture+"-"+.mode==$key)]) as $run |
        if ($run|length)==1 and $run[0].comparison.matched_pass==$current and
           $current==$previous-$missing+($status|length)
        then {combination:$key,previous_matched:$previous,current_matched:$current,
              retained:($previous-$missing),lost:$missing,added:($status|length),
              previous_native_events:($status|group_by(.)|map({key:.[0],value:length})|from_entries)}
        else error("event mismatch for "+$key) end' >>"$tmp/rows"
done
jq -se --argjson before "$(wc -l <"$tmp/old-modules")" --argjson current "$(wc -l <"$tmp/current-modules")" \
    --argjson errors "$(wc -l <"$out/previous-errors.tsv")" '
    {previous_run:"ABI 17, AArch64 generic, archived at ABI 18",previous_modules:$before,
     current_modules:$current,previous_error_events:$errors,combinations:.}' "$tmp/rows" >"$out/summary.json"
test ! -s "$out/removed-modules.txt"
jq -e 'all(.combinations[]; .lost==0)' "$out/summary.json" >/dev/null
