#!/usr/bin/env bash
# Recompute the delayed rechecks from the original strace logs.
set -euo pipefail
export LC_ALL=C
parser=$(realpath "$(dirname "$0")/fork-recheck.awk")
cd "${1:?candidate report directory}/fork-replay"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
jq -se '
    length==3 and (map([.compiler_sha256,.runtime_sha256,.artifact.sha256,.sources[0].sha256])|unique|length)==1
    and all(.[]; .artifact.arch=="aarch64" and .release==false and .artifact.python_link_detected==false)
' {candidate,slow-directory,traced-attempts}/probe.json >/dev/null
printf 'pending request preserved\nresolver and fork 64\n' >"$tmp/expected"
check_output() {
    cmp "$tmp/expected" "$1"
    test ! -s "$2"
}
check_trace() {
    xz -dc "$1" |awk -v observations=1 -v summary="$tmp/count" -f "$parser" |cmp - "$2"
    cmp "$tmp/count" "$3"
    awk -F '\t' '$1!=64 || $3!=0 {exit 1} END{if(NR!=1)exit 1}' "$tmp/count"
}
printf 'round\tstatus\tforks\ttransient_reads\tlast_task_entries\n' >"$tmp/traced"
for n in {1..32};do
    check_output "candidate/$n.out" "candidate/$n.err"
    trace="traced-attempts/round-$n"
    check_output "$trace/stdout" "$trace/stderr"
    check_trace "$trace/trace.log.xz" "$trace/forks.tsv" "$trace/end.tsv"
    printf '%s\t0\t%s\n' "$n" "$(cat "$tmp/count")" >>"$tmp/traced"
done
cmp "$tmp/traced" traced-attempts/results.tsv
check_output candidate/traced.out candidate/traced.err
check_trace candidate/tasks.log.xz candidate/before-fork.tsv candidate/counts.tsv

cd slow-directory
printf 'round\tstatus\tforks\ttransient_reads\tlast_entries\n' >"$tmp/rechecked"
for n in {1..4};do
    check_output "$n.out" "$n.err"
    xz -dc "$n.log.xz" |awk -v summary="$tmp/count" -f "$parser" |cmp - "$n.tsv"
    cmp "$n.end" "$tmp/count"
    printf '%s\t0\t%s\n' "$n" "$(cat "$tmp/count")" >>"$tmp/rechecked"
done
cmp results.tsv "$tmp/rechecked"
jq -Rne '
    [inputs | split("\t") | select(.[0]!="round") | map(tonumber)] as $rows |
    if all($rows[]; .[2]==64 and .[4]==0) and ($rows|map(.[3])|add)>0 then
        {traced_rounds:33, delayed_rounds:($rows|length), delayed_forks:($rows|map(.[2])|add),
         delayed_transient_reads:($rows|map(.[3])|add)}
    else error("insufficient fork recheck evidence") end
' results.tsv
