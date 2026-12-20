#!/usr/bin/env bash
# Rebuild reference data outside the source tree. Never overwrite the frozen
# inputs or use the candidate to generate expected program behavior.
set -euo pipefail
cd "$(dirname "$0")"/..
: "${ORACLE_PYTHON:?set the path to CPython 3.15.3}"
out=${1:?fresh result directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
target=${CARGO_TARGET_DIR:-$PWD/target}
verify=${PYAOT_VERIFY:-$target/release/pyaot-verify}
generate=${PYAOT_GENERATE:-$target/release/pyaot-generate}
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
"$generate" --directory "$temp/inputs"
hashes=$PWD/tests/generated/inputs.sha256
(cd "$temp/inputs"; sha256sum --quiet -c "$hashes")
sha256sum "$ORACLE_PYTHON" "$verify" "$generate" >"$out/tools.sha256"
printf 'suite\tprograms\tinputs\tcomparison\tfrozen_sha256\treplay_sha256\n' >"$out/results.tsv"
rc=0
for name in semantics extra library ecosystem adapters upstream demos apps generated;do
    spec=tests/$name.json
    ref=tests/$name.reference.json
    if [[ $name == apps ]];then spec=tests/applications.json;fi
    if [[ $name == generated ]];then spec=$temp/inputs/suite.json;ref=tests/generated/reference.json;fi
    echo "Replaying $name"
    fresh=$out/$name.json
    "$verify" --oracle "$ORACLE_PYTHON" --suite "$spec" --output "$fresh" \
        --jobs "${PYAOT_JOBS:-2}" >"$out/$name.log" 2>&1 || rc=1
    matched=identical
    if ! cmp -s "$ref" "$fresh";then
        diff -u "$ref" "$fresh" >"$out/$name.diff" || [[ $? == 1 ]]
        # Older reference envelopes predate the aggregate count of
        # restricted native cases. The oracle never produces restrictions.
        # Permit only this exact top-level line to have been added.
        if jq -e 'has("restricted")|not' "$ref" >/dev/null &&
           jq -e '.restricted==0' "$fresh" >/dev/null &&
           cmp -s "$ref" <(sed '/^  "restricted": 0,$/d' "$fresh");then
            matched=added_zero_restricted
        else
            matched=different
            rc=1
        fi
    fi
    jq -er --arg name "$name" --arg result "$matched" \
        --arg expected "$(sha256sum "$ref"|cut -d' ' -f1)" \
        --arg actual "$(sha256sum "$fresh"|cut -d' ' -f1)" '
        select(.oracle==true and .passed==.total and .selected==[]) |
        [$name,.total,([.results[].runs|length]|add),$result,$expected,$actual]|@tsv' "$fresh" >>"$out/results.tsv" || rc=1
done
cut -f1-4 "$out/results.tsv"
exit "$rc"
