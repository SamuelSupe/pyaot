#!/usr/bin/env bash
# Compare TestCase.id events, retaining repeated cases and skipped subtests.
set -euo pipefail
export LC_ALL=C
export_events() {
    local input=$1 module
    jq -e '.modules>0 and .modules==(.results|length)' "$input/summary.json" >/dev/null
    if [[ ${2:-} != diagnostics ]];then
        jq -e '(.incomplete|length)==0' "$input/summary.json" >/dev/null
    fi
    while read -r module; do
        awk -F '\t' -v m="$module" '
            /^(PASS|SKIP|EXCLUDED|FAIL|ERROR|XFAIL|XPASS)\t/ {
                # Multiple invocations of one test id are matched by status and occurrence.
                print m "\t" $2 "\t" $1
            }' "$input/$module.out"
    done < <(jq -r '.results[].module' "$input/summary.json") | sort
}
if [[ ${1:-} == --export ]]; then
    export_events "$2"
    exit 0
fi
if [[ $# != 3 ]]; then
    echo 'Usage: compare-psf.sh CPYTHON_DIR_OR_EVENTS NATIVE_DIR OUTPUT_DIR' >&2
    exit 2
fi
reference=$1
native=$2
out=$3
mkdir -p "$out"
if [[ -d $reference ]];then
    export_events "$reference" >"$out/oracle.tsv"
elif [[ $reference == *.xz ]]; then
    xz -dc "$reference" >"$out/oracle.tsv"
else
    cat "$reference" >"$out/oracle.tsv"
fi
# Write a comparison even for a failed run. Incomplete modules still fail
# this command and can never become a frozen reference via --export.
export_events "$native" diagnostics >"$out/native.tsv"
for kind in oracle native; do
    test -s "$out/$kind.tsv"
    cut -f1 "$out/$kind.tsv" | uniq >"$out/$kind.modules"
    # A test can be re-exported by another module. Keep the enclosing suite.
    awk -F '\t' 'BEGIN {OFS="\t"}
        NF!=3 {exit 2}
        {k=$1 OFS $2; ids[k]=1; c[k,$3]++}
        END {
            for(k in ids)
                print k,c[k,"PASS"]+0,c[k,"SKIP"]+0,c[k,"EXCLUDED"]+0,c[k,"XFAIL"]+0,c[k,"FAIL"]+c[k,"ERROR"]+c[k,"XPASS"]
        }' "$out/$kind.tsv" | sort >"$out/$kind.counts"
done
cmp "$out/oracle.modules" "$out/native.modules"
{
    printf 'module\ttest_id\tmatched_pass\toracle_pass_only\tnative_pass_only\toracle_skip\tnative_skip\toracle_excluded\tnative_excluded\toracle_xfail\tnative_xfail\toracle_failure\tnative_failure\n'
    awk -F '\t' 'BEGIN {OFS="\t"}
        {k=$1 OFS $2; ids[k]=1; side=(FILENAME==ARGV[1]?1:2)
         for(i=3;i<=7;i++) c[k,side,i]=$i+0}
        END{
            for(k in ids){
                a=c[k,1,3]+0; b=c[k,2,3]+0; common=(a<b?a:b)
                print k,common,a-common,b-common,c[k,1,4]+0,c[k,2,4]+0,c[k,1,5]+0,c[k,2,5]+0,c[k,1,6]+0,c[k,2,6]+0,c[k,1,7]+0,c[k,2,7]+0
            }
        }' "$out/oracle.counts" "$out/native.counts" | sort
} >"$out/by-test.tsv"
awk -F '\t' 'NR==1 {for(i=3;i<=NF;i++) name[i]=$i;next}
    {for(i=3;i<=NF;i++) total[i]+=$i}
    END{for(i=3;i<=NF;i++) print name[i] "\t" total[i]}' "$out/by-test.tsv" |
    jq -Rn '[inputs|split("\t")|{key:.[0],value:(.[1]|tonumber)}]|from_entries' >"$out/summary.json"
jq --slurpfile run "$native/summary.json" '. + {incomplete_modules:$run[0].incomplete}' "$out/summary.json" >"$out/comparison.json"
mv "$out/comparison.json" "$out/summary.json"
cat "$out/summary.json"
jq -e '.matched_pass>0 and .oracle_failure==0 and .native_failure==0 and (.incomplete_modules|length)==0' "$out/summary.json" >/dev/null

