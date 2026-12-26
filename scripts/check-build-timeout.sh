#!/usr/bin/env bash
# A quick failure with the same status as a killed process must stay distinct.
set -euo pipefail
cd "$(dirname "$0")"/..
verify=$(realpath "${PYAOT_VERIFY:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot-verify}")
out=${1:?evidence directory}
mkdir -p "$out"
out=$(realpath "$out")
w=$(mktemp -d)
trap 'rm -rf -- "$w"' EXIT
printf '#!/bin/sh\nexec sleep 60\n' >"$w/stall"
printf '#!/bin/sh\nexit 125\n' >"$w/fast"
chmod +x "$w"/{stall,fast}
case_id=$(jq -er '.cases[0].id' tests/semantics.json)
sha256sum "$verify" >"$out/verifier.sha256"
for test in stall fast;do
    rc=0
    limit=1
    if [[ $test == fast ]];then limit=30;fi
    "$verify" --compiler "$w/$test" --build-timeout "$limit" --jobs 1 --only "$case_id" \
        --suite tests/semantics.json --reference tests/semantics.reference.json \
        --output "$out/$test.json" >"$out/$test.log" 2>&1 || rc=$?
    [[ $rc == 1 ]]
    jq -e --arg case "$case_id" --argjson limit "$limit" '
        .passed==0 and .built==0 and .restricted==0 and .total==1 and
        (.results[$case]| .pass==false and .built==false and .build_timeout_seconds==$limit and
        (if $limit==1 then .build_limit_reached and .build_ms>=1000 and .build_status!=0
         else .build_limit_reached==false and .build_status==125 end))
    ' "$out/$test.json" >/dev/null
done
cat "$out"/{stall,fast}.log
