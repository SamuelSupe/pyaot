#!/usr/bin/env bash
# Extra seeds are independent of the fixed generated suite in verify.sh.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")"/..
out=${1:?fresh output directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
compiler=$(realpath "${PYAOT:?}")
verify=$(realpath "${PYAOT_VERIFY:?}")
oracle=$(realpath "${ORACLE_PYTHON:?}")
gen=$(realpath "${PYAOT_GENERATE:?}")
reduce=$(realpath "${PYAOT_REDUCE:-$(dirname "$gen")/pyaot-reduce}")
cache=()
if [[ -n ${PYAOT_CACHE_DIR:-} ]];then
    cache=(--cache-dir "$PYAOT_CACHE_DIR" --compiler-jobs "${PYAOT_COMPILER_JOBS:-1}")
fi
sha256sum verify/src/{main.rs,bin/pyaot-{reduce,generate}.rs} >"$out/inputs.sha256"
sha256sum "$compiler" "$gen" "$reduce" "$verify" "$oracle" >"$out/tools.sha256"
for seed in 314159 271828 161803 141421;do
    dir="$out/$seed"
    "$gen" --directory "$dir" --seed "$seed" --batches 16 --batch-size 64
    (cd "$dir"; sha256sum suite.json generated_*.py >sources.sha256)
    args=(--suite "$dir/suite.json" --jobs "${PYAOT_JOBS:-2}")
    echo "seed $seed, reference"
    "$verify" "${args[@]}" --oracle "$oracle" --output "$dir/reference.json"
    for arch in aarch64 x86_64;do
        runner=()
        if [[ $arch != "$(uname -m)" ]];then
            lib="/usr/$arch-linux-gnu/lib"
            loader=ld-linux-x86-64.so.2
            if [[ $arch == aarch64 ]];then loader=ld-linux-aarch64.so.1;fi
            runner=(--loader "$lib/$loader" --libdir "$lib")
        fi
        for mode in generic optimized;do
            id=$arch-$mode
            echo "seed $seed, $id"
            "$verify" "${args[@]}" --compiler "$compiler" --reference "$dir/reference.json" \
                --target "$arch" --mode "$mode" "${runner[@]}" "${cache[@]}" \
                --keep "$tmp/images" --output "$dir/$id.json"
            jq -cs 'map({compiler_sha256,runtime_sha256,elf:.artifact.sha256})' \
                "$tmp"/images/*.build.json >"$dir/$id-builds.json"
            rm -rf -- "$tmp/images"
        done
    done
    (cd "$dir"; sha256sum --quiet -c sources.sha256)
done

# A deliberately unsupported call checks that the reducer can isolate one
# failing specimen. It is never added to the successful differential runs.
control="$out/control"
mkdir "$control"
printf '%s\n' '# specimen control' 'print(eval("6*7"))' >"$control/expected.py"
awk -v block="$control/expected.py" '
    /^# specimen 4$/ {while ((getline line <block)>0) print line}
    /^# specimen 8$/ {exit}
    {print}
' "$out/314159/generated_000.py" >"$control/batch.py"
"$reduce" "$control/batch.py" --oracle "$oracle" --compiler "$compiler" \
    --output "$control/reduced.py" |tee "$control/reduce.log"
cmp "$control/expected.py" "$control/reduced.py"
if "$compiler" check "$control/reduced.py" >"$control/diagnostic.log" 2>&1;then exit 1;fi
grep -q 'E301' "$control/diagnostic.log"
sha256sum --quiet -c "$out/tools.sha256"
bash scripts/summarize-generated.sh "$out" >"$out/summary.json"
jq '{batches,specimens,combinations}' "$out/summary.json"
