#!/usr/bin/env bash
# D suite. Successful rejections are never counted as application passes.
set -euo pipefail
cd "$(dirname "$0")"/..
out=${1:-reports/diagnostics}
mkdir -p "$out"
out=$(realpath "$out")
target=${CARGO_TARGET_DIR:-$PWD/target}
cc=${PYAOT:-$target/release/pyaot}
fixtures=$PWD/tests/boundary
w=$(mktemp -d)
trap 'rm -rf "$w"' EXIT
trap 'echo "D failure at line $LINENO ($BASH_COMMAND)" >&2' ERR
cp tests/reject/extension.py "$w"
: >"$w/native_ext.so"
echo 'input' >"$w/data.txt"
printf 'arch\tmode\ttest\tresult\n' >"$out/results.tsv"
pass() {
    printf '%s\t%s\t%s\tpass\n' "$arch" "$mode" "$1" >>"$out/results.tsv"
}
expect_exit() {
    local wanted=$1; shift
    local status=0
    timeout 90 "$@" >"$w/output" 2>"$w/error" || status=$?
    if test "$status" != "$wanted";then
        echo "expected $wanted, got $status from $*" >&2
        head -c 900 "$w/error" >&2
        return 1
    fi
}
check_reject() {
    local name=$1 file=$2 code=$3; shift 3
    expect_exit 1 "$cc" check "$file" --report "$data/$name.json" "$@"
    jq -e --arg code "$code" '.status=="failed" and .diagnostics[0].code==$code' "$data/$name.json" >/dev/null
}
build() {
    "$cc" build "$1" -o "$w/app" "${opts[@]}" "${@:2}" >>"$data/build.log" 2>&1
}
native() {
    local expected=$1; shift
    expect_exit "$expected" "${runner[@]}" "$w/app" "$@"
}
for arch in ${PYAOT_ARCHES:-aarch64 x86_64}; do
    runner=()
    cross=gcc
    if test "$arch" != "$(uname -m)";then
        cross="$arch-linux-gnu-gcc"
        lib="/usr/$arch-linux-gnu/lib"
        case "$arch" in
            x86_64) ld=ld-linux-x86-64.so.2 ;;
            aarch64) ld=ld-linux-aarch64.so.1 ;;
            *) exit 2;;
        esac
        runner=("$lib/$ld" --library-path "$lib")
    fi
    "$cross" -fPIC -c "$fixtures/mock.c" -o "$w/mock.o"
    ar rcs "$w/mock.a" "$w/mock.o"
    "$cross" "$fixtures/main.c" "$w/mock.a" -o "$w/static-control"
    "$cross" -shared "$w/mock.o" -Wl,-soname,libpython-test.so -o "$w/libpython-test.so"
    "$cross" "$fixtures/main.c" -L"$w" -lpython-test -o "$w/dynamic-control"
    for mode in ${PYAOT_MODES:-generic optimized};do
        opts=(--target "$arch")
        if [[ -n ${PYAOT_CACHE_DIR:-} ]];then opts+=(--cache-dir "$PYAOT_CACHE_DIR" --jobs "${PYAOT_COMPILER_JOBS:-4}");fi
        if test "$mode" = optimized;then opts+=(--release);fi
        data=$out/$arch-$mode
        mkdir -p "$data"
        : >"$data/build.log"
        echo "D $arch $mode"
        while read -r id code line col;do
            check_reject "$id" "tests/reject/$id.py" "$code"
            jq -e --arg file "$id.py" --argjson line "$line" --argjson col "$col" \
                '.diagnostics[0]|.file==$file and .line==$line and .column==$col' "$data/$id.json" >/dev/null
            expect_exit 1 "$cc" build "tests/reject/$id.py" -o "$w/invalid" "${opts[@]}"
            test ! -e "$w/invalid" && test ! -e "$w/invalid.build.json" || exit 1
            pass "$id"
        done <"$fixtures/reject.tsv"
        check_reject chain "$fixtures/chain/main.py" E301
        jq -e '.diagnostics[0]|.file=="p.py" and .line==2 and .import_chain==["__main__","dependency","p"]' "$data/chain.json" >/dev/null
        pass chain
        guard="$fixtures/type_guard"
        expect_exit 0 "$cc" check "$guard/main.py" --report "$data/type-only.json"
        jq -e '[.imports[]|select(.target=="static_analysis" and .resolution=="type-only")]|length==2' "$data/type-only.json" >/dev/null
        check_reject guarded_include "$guard/main.py" E301 --include static_analysis
        check_reject guarded_rebind "$guard/rebound.py" E301
        check_reject guarded_write "$guard/modified.py" E301
        pass type_only_imports
        check_reject extension "$w/extension.py" E302
        pass extension
        check_reject required "$fixtures/optional.py" E201 --include nonexistent_package
        pass required
        check_reject resource "$fixtures/optional.py" E205 --resource "../invalid=$w/data.txt"
        pass resource
        check_reject data_code "$fixtures/optional.py" E205 --resource "plugin.py=$w/data.txt"
        pass data_code
        build "$fixtures/user_names.py"
        native 0
        printf '11 17\napplication error\n' | cmp - "$w/output"
        test ! -s "$w/error"
        pass shadowed_names
        build "$fixtures/optional.py" --include plugin
        native 0 plugin absent_module
        printf '81\nmissing absent_module\n' | cmp - "$w/output"
        jq -e 'any(.diagnostics[];.code=="W202" and .line==6)' "$w/app.build.json" >/dev/null
        pass dynamic_import
        for id in bare exception_group;do
            build "$fixtures/$id.py"
            native 78
            printf 'released\n' | cmp - "$w/output"
            jq -e '.code=="R301" and .site.line==3 and .target=="eval"' "$w/error" >/dev/null
            cp "$w/error" "$data/$id.json"
            pass "$id"
        done
        build "$fixtures/indirect.py"
        for builtin in eval exec compile;do
            native 78 "$builtin"
            printf 'enter\nexit\nfinally\n' | cmp - "$w/output"
            jq -e --arg n "$builtin" '.kind=="Unsupported" and .code=="R301" and .target==$n and
                .site.file=="indirect.py" and .site.line==6 and (.stack|length)==3' "$w/error" >/dev/null
            cp "$w/error" "$data/indirect-$builtin.json"
            pass "indirect-$builtin"
        done
        build tests/apps/Python/data_structures/linked_list/sorted_linked_list.py
        native 1 <<<'2'
        cmp "$fixtures/O02.stdout" "$w/output"
        grep -qE 'sorted_linked_list.py", line 320, in <module>' "$w/error"
        grep -qE "^AttributeError: 'SortedLinkedList' object has no attribute 'display'" "$w/error"
        cp "$w/error" "$data/O02.err"
        pass O02_missing_method
        build "$fixtures/divide.py" --emit-dir "$w/evidence"
        native 1 0
        grep -q 'divide.py", line 4, in fraction' "$w/error"
        grep -q '^ZeroDivisionError:' "$w/error"
        cp "$w/error" "$data/divide.err"
        pass zero
        native 0 -7
        test "$(cat "$w/output")" = -8
        pass negative
        (cd "$w" && sha256sum app app.build.json evidence/* data.txt >previous)
        expect_exit 1 env PYAOT_LLVM_BIN="$w/absent" "$cc" build "$fixtures/divide.py" -o "$w/app" "${opts[@]}"
        grep -q 'E502' "$w/error"
        pass unavailable_tool
        expect_exit 1 env PYAOT_LLD="$w/absent" "$cc" build "$fixtures/divide.py" -o "$w/app" "${opts[@]}"
        grep -q 'E502' "$w/error"
        pass bad_linker
        expect_exit 1 "$cc" build "$fixtures/divide.py" -o "$w/app" "${opts[@]}" --runtime "$w/mock.a"
        grep -q 'E503' "$w/error"
        pass invalid_archive
        expect_exit 1 "$cc" build tests/reject/dynamic.py -o "$w/app" "${opts[@]}"
        expect_exit 1 "$cc" build "$fixtures/divide.py" -o "$w/data.txt" "${opts[@]}" --resource "asset=$w/data.txt"
        grep -q 'E501' "$w/error"
        # Cached and partitioned builds emit unit-NNNN.o instead of app.o.
        # Collide with an object this build actually publishes.
        object=$(jq -er '.evidence | keys | map(select(endswith(".o"))) | first' "$w/app.build.json")
        test -f "$w/evidence/$object"
        expect_exit 1 "$cc" build "$fixtures/divide.py" -o "$w/evidence/$object" --emit-dir "$w/evidence" "${opts[@]}"
        grep -q 'E501' "$w/error"
        (cd "$w" && sha256sum --quiet -c previous)
        pass preserve_outputs
        "$cc" inspect "$w/app" --manifest "$w/app.build.json" --evidence-dir "$w/evidence" >"$data/inspect.json"
        jq -e --arg arch "$arch" '.elf.arch==$arch and .elf.problems==[] and .elf.metadata.modules==["__main__","_osrecords"]' "$data/inspect.json" >/dev/null
        pass positive
        cp "$w/app" "$w/modified"
        printf 'changed' >> "$w/modified"
        expect_exit 1 "$cc" inspect "$w/modified" --manifest "$w/app.build.json"
        grep -q 'digest mismatch' "$w/error"
        pass tampered
        for control in static dynamic;do
            expect_exit 1 "$cc" inspect "$w/$control-control"
            jq -e '.elf.python_link_detected==true' "$w/output" >/dev/null
            if test "$control" = static;then
                jq -e '.elf.python_symbols|index("Py_Initialize")!=null' "$w/output" >/dev/null
            else
                jq -e '.elf.needed|index("libpython-test.so")!=null' "$w/output" >/dev/null
            fi
            cp "$w/output" "$data/$control-control.json"
            pass "$control-control"
        done
    done
done
echo "diagnostic checks passed $(( $(wc -l <"$out/results.tsv") - 1 ))"
