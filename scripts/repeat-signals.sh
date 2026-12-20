#!/usr/bin/env bash
# The first two expectations come from CPython. Overlap is a PyAOT-specific
# policy check. Run the unmodified upstream interval test as a separate case.
set -euo pipefail
cd "$(dirname "$0")"/..
out=${1:?fresh output directory}
rounds=${2:-12}
virtual_rounds=${3:-48}
[[ $rounds =~ ^[1-9][0-9]*$ && $virtual_rounds =~ ^[1-9][0-9]*$ ]]
compiler=$(realpath "${PYAOT:?set the path to the compiler}")
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cache=()
if [[ -n ${PYAOT_CACHE_DIR:-} ]];then
    cache=(--cache-dir "$PYAOT_CACHE_DIR" --jobs "${PYAOT_COMPILER_JOBS:-1}")
fi
sha256sum tests/cases/lib_signal_{generator,origins}.py tests/library.reference.json \
    tests/boundary/timer_overlap.py tests/psf/{run.py,test/test_signal.py,selection.json} >"$out/inputs.sha256"
for id in signal_generator signal_origins;do
    digest=$(sha256sum "tests/cases/lib_$id.py"|cut -d' ' -f1)
    jq -je --arg id "$id" --arg sha "$digest" '.results[$id] |
        select(.source_sha256==$sha and .pass and (.runs|length)==1 and
               .runs[0].status==0 and .runs[0].stderr=="") |
        .runs[0].stdout' tests/library.reference.json >"$out/$id.expected"
done
printf 'start send explicit return\nstart send explicit return repeat\n' >"$out/timer_overlap.expected"
test_id=test.test_signal.ItimerTest.test_itimer_virtual
printf 'PASS\t%s\nTOTAL\tsignal\t1\t0\t0\t0\t0\t0\n' "$test_id" >"$out/itimer_virtual.expected"
printf 'RUN %s\n' "$test_id" >"$out/itimer_virtual.trace"
printf 'target\tmode\tcase\tround\texit\toutput_sha256\n' >"$out/results.tsv"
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
        for id in signal_generator signal_origins timer_overlap itimer_virtual;do
            key=$arch-$mode-$id
            opts=()
            if [[ $mode == optimized ]];then opts+=(--release);fi
            count=$rounds
            args=()
            case "$id" in
                timer_overlap) src=tests/boundary/timer_overlap.py;;
                itimer_virtual)
                    src=tests/psf/run.py
                    opts+=(--defer-dynamic-code --include test.test_signal)
                    args=(signal --trace --only=test_itimer_virtual)
                    count=$virtual_rounds;;
                *) src=tests/cases/lib_$id.py;;
            esac
            "$compiler" build "$src" --target "$arch" "${opts[@]}" "${cache[@]}" -o "$work/main" >"$out/$key.log" 2>&1
            jq -ce --arg elf "$(sha256sum "$work/main"|cut -d' ' -f1)" --arg arch "$arch" --arg mode "$mode" '
                select(.status=="built" and .artifact.sha256==$elf and .artifact.arch==$arch and
                       .artifact.python_link_detected==false and .artifact.problems==[] and
                       .release==($mode=="optimized")) |
                {target,release,abi,compiler_sha256,runtime_sha256,elf_sha256:.artifact.sha256}' \
                "$work/main.build.json" >"$out/$key.json"
            for ((i=1;i<=count;i++));do
                log=$out/$key-$i
                (cd "$work";timeout --kill-after=3 80 "${runner[@]}" ./main "${args[@]}") >"$log.out" 2>"$log.err"
                cmp "$out/$id.expected" "$log.out"
                if [[ $id == itimer_virtual ]];then
                    cmp "$out/$id.trace" "$log.err"
                else
                    test ! -s "$log.err"
                fi
                printf '%s\t%s\t%s\t%d\t0\t%s\n' "$arch" "$mode" "$id" "$i" \
                    "$(sha256sum "$log.out"|cut -d' ' -f1)" >>"$out/results.tsv"
            done
            echo "$key passed $count rounds"
        done
    done
done
