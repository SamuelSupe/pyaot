#!/usr/bin/env bash
# Compile the exact same targets during isolated clean builds and local audits.
set -euo pipefail
compiler=$(realpath "$1")
fixtures=$(realpath "$2")
mkdir -p "$3"
cd "$3"
outroot=$PWD/artifacts
cache=${PYAOT_CACHE_DIR:-$PWD/objects}
sources=(
    examples/integers.py examples/dispatch.py examples/log_summary.py
    examples/validate/main.py examples/backends/main.py
    tests/cases/s14a.py tests/cases/s15.py
    tests/cases/lib_{xml_dtd,sql_functions,ssl_bio,digest_options,debugger_step,monitoring,spawn_reentry}.py
    slugify
)
for arch in aarch64 x86_64; do
    for mode in generic optimized;do
        opts=()
        if test "$mode" = optimized;then opts=(--release);fi
        out=$outroot/$arch-$mode
        mkdir -p "$out"
        for src in "${sources[@]}";do
            input=("$fixtures/$src")
            extra=()
            testname=${src##*/}
            testname=${testname%.py}
            case "$src" in
                slugify)
                    input=(--console-script slugify
                        --root "$fixtures"/tests/ecosystem/archives/python_slugify-*.whl
                        --root "$fixtures"/tests/ecosystem/archives/text_unidecode-*.whl)
                    ;;
                examples/validate/*) testname=validate;;
                examples/backends/*) testname=backends;extra=(--include engines.upper --include engines.retry --resource defaults.json);;
            esac
            case "$testname" in
                integers|dispatch|s15) ;;
                *) extra+=(--cache-dir "$cache" --jobs 5);;
            esac
            prog="$out/$testname"
            "$compiler" build "${input[@]}" --target "$arch" "${opts[@]}" "${extra[@]}" --emit-dir "$prog.evidence" -o "$prog"
            "$compiler" inspect "$prog" --manifest "$prog.build.json" --evidence-dir "$prog.evidence" > "$prog.evidence/inspection.json"
            readelf -lWd "$prog" > "$prog.evidence/elf.txt"
            nm -an "$prog" > "$prog.evidence/symbols.txt"
            if [[ -f $prog.evidence/app.o ]];then
                llvm-objdump -dr "$prog.evidence/app.o" >"$prog.evidence/disassembly.txt"
            else
                llvm-objdump -dr "$prog.evidence/unit-0000.o" "$prog.evidence/unit-0001.o" >"$prog.evidence/entry-disassembly.txt"
            fi
        done
    done
done
