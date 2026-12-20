#!/usr/bin/env bash
# Repeat both start methods under zero and tiny application socket timeouts.
set -euo pipefail
cd "$(dirname "$0")"/..
out=${1:?fresh output directory}
rounds=${2:-12}
[[ $rounds =~ ^[1-9][0-9]*$ ]]
: "${PYAOT:?set the path to the compiler}"
compiler=$(realpath "$PYAOT")
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
src=tests/cases/lib_mp_timeout_defaults.py
sha256sum "$src" tests/library.reference.json >"$out/inputs.sha256"
digest=$(sha256sum "$src"|cut -d' ' -f1)
jq -je --arg sha "$digest" '.results.mp_timeout_defaults |
    select(.source_sha256==$sha and .pass==true and (.runs|length)==1 and .runs[0].status==0 and .runs[0].stderr=="") |
    .runs[0].stdout' tests/library.reference.json >"$out/expected.txt"
test "$(wc -l <"$out/expected.txt")" -eq 4
cache=()
if [[ -n ${PYAOT_CACHE_DIR:-} ]];then
    cache=(--cache-dir "$PYAOT_CACHE_DIR" --jobs "${PYAOT_COMPILER_JOBS:-1}")
fi
printf 'target\tmode\tround\tprocesses\texit\toutput_sha256\n' >"$out/results.tsv"
for arch in aarch64 x86_64;do
    runner=()
    if [[ $arch != "$(uname -m)" ]];then
        lib="/usr/$arch-linux-gnu/lib"
        case "$arch" in
            aarch64) loader=ld-linux-aarch64.so.1;;
            x86_64) loader=ld-linux-x86-64.so.2;;
        esac
        runner=("$lib/$loader" --library-path "$lib")
    fi
    for mode in generic optimized;do
        key=$arch-$mode
        opts=()
        if [[ $mode == optimized ]];then opts+=(--release);fi
        "$compiler" build "$src" --target "$arch" "${opts[@]}" "${cache[@]}" -o "$work/main" >"$out/$key.log" 2>&1
        jq -ce --arg elf "$(sha256sum "$work/main"|cut -d' ' -f1)" --arg mode "$mode" --arg arch "$arch" '
          select(.status=="built" and .artifact.sha256==$elf and .artifact.arch==$arch and
                 .artifact.python_link_detected==false and .artifact.problems==[] and
                 .release==($mode=="optimized")) |
          {target,release,abi,compiler_sha256,runtime_sha256,elf_sha256:.artifact.sha256}' \
            "$work/main.build.json" >"$out/$key.json"
        for ((i=1;i<=rounds;i++));do
            log=$out/$key-$i
            (cd "$work"; timeout 100 "${runner[@]}" ./main) >"$log.out" 2>"$log.err"
            test ! -s "$log.err"
            cmp "$out/expected.txt" "$log.out"
            printf '%s\t%s\t%d\t4\t0\t%s\n' "$arch" "$mode" "$i" \
                "$(sha256sum "$log.out"|cut -d' ' -f1)" >>"$out/results.tsv"
        done
        echo "$key passed $rounds rounds"
    done
done
