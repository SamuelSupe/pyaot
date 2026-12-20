#!/usr/bin/env bash
# Compare two independent build roots and the execution records. Only target
# ELF and tool binaries must match byte-for-byte. Timing and trace PIDs vary.
set -euo pipefail
export LC_ALL=C
a=$(realpath "${1:?first clean trial}")
b=$(realpath "${2:?second clean trial}")
out=${3:?fresh evidence directory}
[[ $a != "$b" && ! "$a/build/target" -ef "$b/build/target" ]]
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
cmp "$a/inputs.sha256" "$b/inputs.sha256"
cmp "$a/build/products.sha256" "$b/build/products.sha256"
cmp "$a/isolated/results.tsv" "$b/isolated/results.tsv"
cmp "$a/../toolchain.sha256" "$b/../toolchain.sha256"
for trial in "$a" "$b";do
    (
        cd "$trial"
        sha256sum --quiet -c inputs.sha256
        cd build
        sha256sum --quiet -c products.sha256
        test -s exec.log
        test -s build.strace
        if grep -Ei 'execve(at)?\([^"]*"([^"]*/)?(python([0-9.]+)?|pypy[0-9.]*|uv|pip[0-9.]*)"' exec.log;then exit 1;fi
        if grep -Ei 'openat\(.*"[^"]*libpython[^"]*"|connect\(.*AF_INET6?' build.strace;then exit 1;fi
        for arch in aarch64 x86_64;do
            for mode in generic optimized;do
                dir=artifacts/$arch-$mode
                test "$(grep -c "  $dir/" products.sha256)" -eq 15
                count=$(awk -v a="$arch" -v m="$mode" '$1==a&&$2==m{n++;seen[$3]++}
                    END{for(s in seen)if(seen[s]!=1)exit 1;print n+0}' ../isolated/results.tsv)
                test "$count" -eq 17
                for manifest in "$dir"/*.build.json;do
                    binary=${manifest%.build.json}
                    expected=$(awk -v f="$binary" '$2==f{print $1}' products.sha256)
                    jq -e --arg arch "$arch" --arg mode "$mode" --arg elf "$expected" \
                      '.artifact.arch==$arch and .release==($mode=="optimized") and .status=="built" and
                       .artifact.sha256==$elf and .artifact.python_link_detected==false and
                       .artifact.problems==[] and .artifact.executable_stack==false' "$manifest" >/dev/null
                    test -s "$binary.evidence/inspection.json"
                done
            done
        done
    )
done
test "$(wc -l <"$a/build/products.sha256")" -eq 64
test "$(wc -l <"$a/isolated/results.tsv")" -eq 69
cp "$a/inputs.sha256" "$a/build/products.sha256" "$a/isolated/results.tsv" \
   "$a/../toolchain.sha256" "$a/../symlinks.txt" "$out/"
for side in first second;do
    trial=$a
    if [[ $side == second ]];then trial=$b;fi
    mkdir "$out/$side"
    cp "$trial/build.log" "$trial/build/features.txt" "$trial/isolated/results.tsv" \
       "$trial/build/products.sha256" "$out/$side/"
    (cd "$trial/build";sha256sum build.strace exec.log >"$out/$side/trace.sha256")
    xz -T2 -3c "$trial/build/exec.log" >"$out/$side/exec.log.xz"
    (cd "$trial/isolated";tar -cf - -- */*.strace */*.out */*.err */loaded.txt) |
        xz -T2 -3 >"$out/$side/runs.tar.xz"
done
jq -n --arg products "$(sha256sum "$out/products.sha256"|cut -d' ' -f1)" \
    --arg inputs "$(sha256sum "$out/inputs.sha256"|cut -d' ' -f1)" \
    --arg toolchain "$(sha256sum "$out/toolchain.sha256"|cut -d' ' -f1)" \
    '{format:1, trials:2, inputs_sha256:$inputs, toolchain_sha256:$toolchain, products_sha256:$products,
      identical:{compilers:2,target_libraries:2,application_elf:60},
      isolated_runs_per_trial:68, isolated_results_equal:true}' |tee "$out/summary.json"
