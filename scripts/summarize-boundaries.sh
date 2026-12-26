#!/usr/bin/env bash
# Reduce a complete check-boundaries.sh run without trusting its summary.
set -euo pipefail
dir=$(realpath "${1:?boundary results directory}")
cd "$(dirname "$0")"/..
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cmp "$dir/reject-oracle.tsv" <(grep -v ' E301 ' tests/boundary/reject.tsv)
for arch in aarch64 x86_64;do
    for mode in generic optimized;do
        key=$arch-$mode
        file="$dir/syntax-$key/rejections.json"
        cmp "$file" "$dir/syntax-aarch64-generic/rejections.json"
        jq -ce -f scripts/syntax-columns.jq "$file" >/dev/null
        jq -ce --arg key "$key" '
            {id:$key,cases,rejected,matching_line,matching_location,
             different_columns:(.cases-.matching_location)}
        ' "$file" >>"$tmp/syntax"
    done
done
jq -ne --slurpfile syntax "$tmp/syntax" --rawfile results "$dir/results.tsv" \
    --rawfile diagnostics "$dir/diagnostics/results.tsv" --rawfile selection "$dir/wheelhouse/results.tsv" '
    def rows: split("\n") | map(select(length>0))[1:] | map(split("\t"));
    ($results | rows | map({name:.[0],status:(.[1]|tonumber),seconds:(.[2]|tonumber)})) as $runs |
    ($diagnostics | rows) as $checks |
    if any($runs[]; .status!=0 or .seconds<0) or any($checks[]; length!=4 or .[3]!="pass") or
       ([$runs[].name]|unique|length)!=($runs|length) or
       ([$syntax[].id| "syntax-"+.] - [$runs[].name])!=[]
    then error("incomplete or failed boundary results") else
      {results:$runs,syntax:$syntax,diagnostics:($checks|length),wheelhouse:($selection|rows|length)}
    end
'
