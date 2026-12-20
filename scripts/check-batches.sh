#!/usr/bin/env bash
# Exercise the default large-program path without using an object cache.
set -euo pipefail
cd "$(dirname "$0")"/..
cc=${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}
out=${1:-reports/batches}
mkdir -p "$out"
out=$(realpath "$out")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
trap 'echo "batch verification failed at $LINENO ($BASH_COMMAND)" >&2' ERR

# Enough independent functions to cross several LLVM batch boundaries. Use
# every function, including those on both sides of each partition boundary.
mkdir "$tmp/src"
awk -v root="$tmp/src" 'BEGIN {
    n=0
    print "total = 0"
    for (m=0; m<32; ++m) {
        mod="part" m
        path=root "/" mod ".py"
        tuple="operations = ("
        for (j=0; j<48; ++j) {
            ++n
            print "def f" j "(x):" > path
            print "    if x < 0: return -" n > path
            print "    return (x + 1) * " n > path
            tuple=tuple "f" j ","
        }
        print tuple ")" > path
        close(path)
        print "import " mod
        print "for op in " mod ".operations: total += op(4) + op(-1)"
    }
    print "print(total)"
    print 4*n*(n+1)/2 > (root "/expected")
}' >"$tmp/src/main.py"
printf 'arch\tmode\tworkers\tunits\tbytes\tsha256\n' >"$out/results.tsv"
for arch in ${PYAOT_ARCHES:-aarch64 x86_64}; do
    runner=()
    if [[ "$arch" != "$(uname -m)" ]]; then
        lib=/usr/$arch-linux-gnu/lib
        case "$arch" in
            x86_64) ld=ld-linux-x86-64.so.2 ;;
            aarch64) ld=ld-linux-aarch64.so.1 ;;
            *) exit 2 ;;
        esac
        runner=("$lib/$ld" --library-path "$lib")
    fi
    for mode in ${PYAOT_MODES:-generic optimized}; do
        opts=(--target "$arch")
        if [[ "$mode" == optimized ]]; then opts+=(--release); else test "$mode" = generic; fi
        key=$arch-$mode
        echo "Batch verification $key"
        for jobs in 3 1; do
            app="$tmp/$key-$jobs"
            report="$out/$key-$jobs"
            "$cc" build "$tmp/src/main.py" "${opts[@]}" --jobs "$jobs" --emit-dir "$app.files" -o "$app" >"$report.log" 2>&1
            cp "$app.build.json" "$report.json"
            jq -e --argjson jobs "$jobs" '.cache == null and .batches.workers == $jobs and
                (.batches.units|length) >= 3 and (.batches.units[0].batch == "<entry>")' "$report.json" >/dev/null
            "$cc" inspect "$app" --manifest "$report.json" --evidence-dir "$app.files" >"$report.inspect.json"
            "${runner[@]}" "$app" >"$report.out" 2>"$report.err"
            cmp "$tmp/src/expected" "$report.out"
            test ! -s "$report.err"
            jq -r --arg a "$arch" --arg m "$mode" '[$a,$m,.batches.workers,(.batches.units|length),
                .artifact.bytes,.artifact.sha256] | @tsv' "$report.json" >>"$out/results.tsv"
            if [[ "$jobs" == 1 ]]; then
                cmp "$app" "$tmp/$key-3"
                # Keep the evidence index intact but break its link to a unit.
                jq '.batches.units[1].object_sha256="wrong"' "$report.json" >"$app.bad.json"
                if "$cc" inspect "$app" --manifest "$app.bad.json" --evidence-dir "$app.files" >"$report.altered" 2>&1; then exit 1; fi
                grep -q E505 "$report.altered"
            fi
        done
    done
done
cat "$out/results.tsv"
