#!/usr/bin/env bash
# Verify cache reuse against actual program output. Preserve the machine-readable
# timings, object digests and invalidation reasons for every build.
set -euo pipefail
cd "$(dirname "$0")"/..
target=${CARGO_TARGET_DIR:-$PWD/target}
cc=${PYAOT:-$target/release/pyaot}
out=${1:-reports/cache}
mkdir -p "$out"
out=$(realpath "$out")
w=$(mktemp -d)
trap 'rm -rf "$w"' EXIT
printf 'arch mode step hits misses recovered codegen_us link_us bytes sha256\n' >"$out/timings.tsv"
cat >"$w/main.py" <<'PY'
import left
import right
print(left.compute(6), right.compute(3))
PY
build() {
    local key=$1 expected=$2
    shift 2
    local app=$wd/$key
    "$cc" build "$w/main.py" -o "$app" --target "$arch" "${opts[@]}" "$@" >"$report/$key.build.log" 2>&1
    cp "$app.build.json" "$report/$key.json"
    printf '%s\n' "$expected" >"$wd/expected"
    "${runner[@]}" "$app" >"$report/$key.stdout" 2>"$report/$key.stderr"
    cmp "$wd/expected" "$report/$key.stdout"
    test ! -s "$report/$key.stderr"
    jq -r --arg a "$arch" --arg m "$mode" --arg s "$key" \
        '[$a,$m,$s,(.cache.hits//0),(.cache.misses//0),(.cache.recovered//0),.timings_us.opt_and_codegen,
        .timings_us.link,.artifact.bytes,.artifact.sha256]|@tsv' "$app.build.json" >>"$out/timings.tsv"
}
for arch in ${PYAOT_ARCHES:-aarch64 x86_64};do
    runner=()
    if test "$arch" != "$(uname -m)";then
        lib="/usr/$arch-linux-gnu/lib"
        case "$arch" in
            aarch64) ld=ld-linux-aarch64.so.1;;
            x86_64) ld=ld-linux-x86-64.so.2;;
            *) exit 2;;
        esac
        runner=("$lib/$ld" --library-path "$lib")
    fi
    for mode in generic optimized;do
        wd="$w/$arch-$mode"
        report="$out/$arch-$mode"
        mkdir -p "$wd" "$report"
        opts=()
        if test "$mode" = optimized;then opts+=(--release);fi
        cache=(--cache-dir "$wd/cache" --jobs 3)
        printf 'def compute(x): return x + 10\n' >"$w/left.py"
        printf 'def compute(x): return x * 5\n' >"$w/right.py"
        build monolithic '16 15'
        build cold '16 15' "${cache[@]}" --emit-dir "$wd/evidence"
        jq -e '.cache.hits==0 and .cache.misses==4' "$wd/cold.build.json" >/dev/null
        "$cc" inspect "$wd/cold" --evidence-dir "$wd/evidence" >"$report/inspect.json"
        printf 'changed' >>"$wd/evidence/unit-0001.o"
        if "$cc" inspect "$wd/cold" --evidence-dir "$wd/evidence" 2>"$report/altered.err";then exit 1;fi
        grep -q 'E505.*unit-0001.o' "$report/altered.err"
        build warm '16 15' "${cache[@]}"
        cmp "$wd/cold" "$wd/warm"
        jq -e '.cache.hits==4 and .cache.misses==0' "$wd/warm.build.json" >/dev/null
        entry=$(find "$wd/cache" -name '*.entry' -print -quit)
        printf 'bad' >"$entry"
        build recovery '16 15' "${cache[@]}"
        cmp "$wd/cold" "$wd/recovery"
        jq -e '.cache.recovered==1 and .cache.hits==3' "$wd/recovery.build.json" >/dev/null
        printf 'def compute(x): return x * 7\n' >"$w/right.py"
        build literal '16 21' "${cache[@]}"
        jq -e 'any(.cache.units[];.module=="left" and .cache=="hit")' "$wd/literal.build.json" >/dev/null
        printf 'def compute(x): return x * x * 7\n' >"$w/right.py"
        build function '16 63' "${cache[@]}"
        jq -e 'any(.cache.units[];.module=="left" and .cache=="hit") and any(.cache.units[];.module=="right" and .cache=="miss")' "$wd/function.build.json" >/dev/null
        printf 'import delta\ndef compute(x): return x * delta.factor\n' >"$w/left.py"
        printf 'factor = 9\n' >"$w/delta.py"
        build dependency '54 63' "${cache[@]}"
        jq -e 'any(.cache.units[];.module=="delta" and .cache=="miss")' "$wd/dependency.build.json" >/dev/null
        printf 'factor = 12\n' >"$w/delta.py"
        build dependency_changed '72 63' "${cache[@]}"
        printf 'factor = 13\n' >"$w/delta.py"
        for key in one two;do
            "$cc" build "$w/main.py" -o "$wd/$key" --target "$arch" "${opts[@]}" "${cache[@]}" >"$report/concurrent-$key.log" 2>&1 &
            if test "$key" = one;then first=$!;else second=$!;fi
        done
        wait "$first";wait "$second"
        cmp "$wd/one" "$wd/two"
        build concurrent '78 63' "${cache[@]}"
        jq -e '.cache.misses==0' "$wd/concurrent.build.json" >/dev/null
        # Reordering imports, shifting function IDs, names, and non-immediate
        # literals must not evict an unrelated module or bind it to stale data.
        cp "$w/main.py" "$wd/original.py"
        cat >"$w/main.py" <<'PY'
title = "unrelated"
def before():
    return title
import right
import left
print(before(), right.compute(3), left.compute(6))
PY
        build relocate 'unrelated 63 78' "${cache[@]}"
        jq -e '[.cache.units[]|select(.module=="left" or .module=="right" or .module=="delta")|.cache]==["hit","hit","hit"]' "$wd/relocate.build.json" >/dev/null
        cat >"$w/right.py" <<'PY'
class Example:
    tag = "first"
    def __init__(self,x):
        self.number = x
    def show(self):
        return self.tag + str(self.number)
def compute(x):
    return Example(x).show()
PY
        build class 'unrelated first3 78' "${cache[@]}"
        sed -i 's/first/second/g' "$w/right.py"
        build constants 'unrelated second3 78' "${cache[@]}"
        jq -e 'any(.cache.units[];.module=="right" and .cache=="hit")' "$wd/constants.build.json" >/dev/null
        cp "$wd/original.py" "$w/main.py"
        echo "$arch $mode OK"
    done
done
