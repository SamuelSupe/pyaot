#!/usr/bin/env bash
# Give an exiting thread time to disappear after the kernel copied a task list.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")"/..
parser=$PWD/scripts/fork-recheck.awk
test "$(uname -m)" = aarch64
source_file=tests/boundary/fork_after_io.py
cc=${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}
out=${1:?new output directory}
rounds=${2:-4}
[[ $rounds =~ ^[1-9][0-9]*$ ]]
mkdir "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"$cc" build "$source_file" --target aarch64 --cache-dir "${PYAOT_CACHE_DIR:-$work/cache}" \
  --jobs 1 -o "$work/probe" >"$out/build.log" 2>&1
sha256sum "$source_file" scripts/{check-fork-recheck.sh,fork-recheck.awk} \
    runtime/src/stdlib/{os/fork,net/jobs}.rs >"$out/inputs.sha256"
jq -e --arg hash "$(sha256sum "$work/probe"|cut -d' ' -f1)" --arg sha "$(sha256sum "$source_file"|cut -d' ' -f1)" '
    select(.artifact.sha256==$hash and .sources[0].sha256==$sha and .artifact.python_link_detected==false and
           .artifact.problems==[] and .release==false and .artifact.arch=="aarch64") |
    {compiler_sha256,runtime_sha256,target,release,abi,artifact,sources:[.sources[0]]}
' "$work/probe.build.json" >"$out/probe.json"
cd "$out"
printf 'pending request preserved\nresolver and fork 64\n' >expected
printf 'round\tstatus\tforks\ttransient_reads\tlast_entries\n' >results.tsv
failed=0
for ((n=1;n<=rounds;n++));do
    rc=0
    timeout -k 3 140 strace -f -ttt -T -yy -s 128 --seccomp-bpf -o "$n.log" \
        -e trace=clone,clone3,exit,exit_group,wait4,getdents64,prctl,futex,openat,clock_nanosleep \
        -e inject=getdents64:delay_exit=125ms \
        "$work/probe" --pending >"$n.out" 2>"$n.err" || rc=$?
    awk -v summary="$n.end" -f "$parser" "$n.log" >"$n.tsv"
    read -r forks changed last <"$n.end"
    printf '%s\t%s\t%s\t%s\t%s\n' "$n" "$rc" "$forks" "$changed" "$last" |tee -a results.tsv
    xz -T1 -2 "$n.log"
    if ((rc!=0 || forks!=64)) || ! cmp expected "$n.out" || test -s "$n.err";then
        failed=1
    fi
done
((failed==0)) || exit 1
awk -F '\t' 'NR>1{hits+=$4}END{if(!hits){print "No delayed transient read observed" > "/dev/stderr";exit 2}}' results.tsv
