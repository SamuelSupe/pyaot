#!/usr/bin/env bash
# Run frozen PSF TestCase selections. CPython is only used in the explicit oracle mode.
set -euo pipefail

# An asynchronous shell job may inherit SIG_IGN for SIGINT. CPython keeps
# that disposition, which invalidates the interrupt and cancellation tests.
# Restore the reference runner's normal startup state before spawning workers.
if [[ ${PYAOT_PSF_BACKEND:-native} == oracle && ${1:-} != --worker &&
      $(trap -p INT) == "trap -- '' SIGINT" ]];then
    exec "${ORACLE_PYTHON:?set ORACLE_PYTHON}" -I -B -S -c '
import os, signal, sys
signal.signal(signal.SIGINT, signal.SIG_DFL)
if signal.getsignal(signal.SIGQUIT) == signal.SIG_IGN:
    signal.signal(signal.SIGQUIT, signal.SIG_DFL)
os.execv(sys.argv[1], sys.argv[1:])
' "$BASH" "$0" "$@"
fi

if [[ ${1:-} == --worker ]]; then
    group=$2
    name=$3
    log="$OUT/$name"
    opts=(--trace)
    while read -r flag;do opts+=("$flag");done < <(
        jq -r --arg n "$name" '.modules[]|select(.name==$n)|.exclude[].selector' "$MANIFEST")
    if [[ "$BACKEND" == oracle ]];then
        program=("$ORACLE_PYTHON" -B -S "$STAGE/run.py")
    else
        program=("$STAGE/native-$group")
        if [[ "$ARCH" != "$(uname -m)" ]];then
            lib=/usr/$ARCH-linux-gnu/lib
            case "$ARCH" in
                x86_64) ld=ld-linux-x86-64.so.2 ;;
                aarch64) ld=ld-linux-aarch64.so.1 ;;
                *) exit 2;;
            esac
            program=("$lib/$ld" --library-path "$lib" "${program[@]}")
        fi
        if jq -e --arg n "$name" '.modules[]|select(.name==$n)|.linked' "$MANIFEST" >/dev/null;then
            opts+=(--linked-snippets)
        fi
    fi
    # Work directories share a parent with run.py. A bare test name such
    # as "module" would become an importable namespace package on sys.path.
    mkdir "$STAGE/case-$name"
    cd "$STAGE/case-$name"
    limit=${PYAOT_PSF_TIMEOUT:-1500}
    if [[ "$group" == large ]];then limit=${PYAOT_PSF_LARGE_TIMEOUT:-7200};fi
    ulimit -c 0
    if [[ "$ARCH" == "$(uname -m)" ]];then
        # Mapping the sparse test fixture crosses the 4 GiB boundary.
        if [[ "$name" == mmap ]];then
            ulimit -v "${PYAOT_PSF_MMAP_MEMORY_KB:-8388608}"
        else
            ulimit -v "${PYAOT_PSF_MEMORY_KB:-4194304}"
        fi
    fi
    if [[ $group == multiprocessing ]];then
        # A timed-out helper must not leave workers, shared memory segments
        # or sockets in subsequent trials. Keep fixtures and the root read-only.
        program=(bwrap --die-with-parent --new-session --unshare-all --ro-bind / / \
                 --dev /dev --proc /proc --tmpfs /dev/shm --tmpfs /tmp \
                 --ro-bind "$STAGE" "$STAGE" --bind "$PWD" "$PWD" \
                 --setenv TMPDIR /tmp --setenv HOME "$PWD" \
                 --chdir "$PWD" "${program[@]}")
    fi
    start=$(date +%s)
    status=0
    timeout -k 10 "$limit" "${program[@]}" "$name" "${opts[@]}" >"$log.out" 2>"$log.err" || status=$?
    elapsed=$(($(date +%s)-start))
    # A TOTAL line isn't a pass count: subtest failures can share a method and
    # a skipped fixture can also skip a class before any method starts.
    awk -F '\t' -v name="$name" -v group="$group" -v rc="$status" -v seconds="$elapsed" '
        $1=="TOTAL" && $2==name {reports++; total=$3}
        /^(PASS|SKIP|FAIL|ERROR|XFAIL|XPASS|EXCLUDED)\t/ {counts[$1]++}
        END {
            good=(reports==1 && total>0 && rc==0 && !counts["FAIL"] && !counts["ERROR"] && !counts["XPASS"])
            printf "%s\t%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\n",group,name,rc,good,total,counts["PASS"],counts["SKIP"],counts["EXCLUDED"],counts["FAIL"],counts["ERROR"],counts["XFAIL"],counts["XPASS"],seconds,reports
        }' "$log.out" >"$log.tsv"
    cat "$log.tsv"
    exit 0
fi

cd "$(dirname "$0")"/..
script="$PWD/scripts/verify-psf.sh"
target=${CARGO_TARGET_DIR:-$PWD/target}
compiler=${PYAOT:-$target/release/pyaot}
export BACKEND=${PYAOT_PSF_BACKEND:-native}
export ARCH=${PYAOT_ARCH:-$(uname -m)}
mode=${PYAOT_MODE:-generic}
out=${1:-reports/psf/$ARCH-$mode}
mkdir -p "$out"
export OUT=$(cd "$out" && pwd)
export MANIFEST="$PWD/tests/psf/selection.json"
export PYTHONDONTWRITEBYTECODE=1
export STAGE=$(mktemp -d)
trap 'rm -rf -- "$STAGE"' EXIT
case "$BACKEND" in
    oracle)
        : "${ORACLE_PYTHON:?Set the absolute path to the CPython 3.15.3 reference executable}"
        "$ORACLE_PYTHON" -B -I -S -c 'import sys; assert sys.implementation.name == "cpython" and sys.version_info[:3] == (3, 15, 3)'
        ;;
    native) ;;
    *) echo "bad backend: $BACKEND" >&2;exit 2;;
esac
case "$mode" in generic|optimized) ;; *) exit 2;; esac
(cd tests/psf && sha256sum -c --quiet SHA256SUMS)
cp -R tests/psf/{test,run.py} "$STAGE/"
# Native modules use paths relative to the executable. CPython instead
# locates this namespace via DirsOnSysPath in the original fixture tree.
if [[ "$BACKEND" == native ]]; then
    cp -R tests/psf/test/test_unittest/namespace_test_pkg "$STAGE/"
fi
mkdir -p "$STAGE/test/data" "$STAGE/test/archivetestdata" "$STAGE/<stdlib>"
# test_linecache reads these files as text. abc is a native module, so its
# neighboring source fixture is drawn from the upstream library explicitly.
cp tests/psf/fixtures/abc.py "$STAGE/<stdlib>/"
# _TestImportStar enumerates the reference Lib/multiprocessing tree, including
# the opposite platform's source name. These files are read only by glob.
cp -R tests/psf/fixtures/multiprocessing "$STAGE/<stdlib>/"
cp compiler/stdlib/python315/{contextlib,argparse,_pydecimal,_collections_abc,linecache}.py compiler/stdlib/{inspect,importlib,os}.py "$STAGE/<stdlib>/"
mkdir -p "$STAGE/<stdlib>/"{urllib,unittest,importlib}
cp compiler/stdlib/importlib.py "$STAGE/<stdlib>/importlib/__init__.py"
cp compiler/stdlib/python315/unittest/case.py "$STAGE/<stdlib>/unittest/"
cp compiler/stdlib/python315/urllib/request.py "$STAGE/<stdlib>/urllib/"
# Resolve local hosts only. External endpoint tests are outside this suite.
export RES_OPTIONS="attempts:0 timeout:1"
groups=${PYAOT_PSF_GROUPS:-$(jq -r '[.modules[].group]|unique|join(" ")' "$MANIFEST")}
: >"$STAGE/tasks"
for group in $groups;do
    jq -r --arg g "$group" '.modules[]|select(.group==$g)|[.group,.name]|@tsv' "$MANIFEST" >"$STAGE/$group.tsv"
    [[ -s "$STAGE/$group.tsv" ]] || { echo "Unknown group: $group" >&2;exit 2; }
    if [[ "$BACKEND" == native ]];then
        bin="$STAGE/native-$group"
        args=(build tests/psf/run.py -o "$bin" --target "$ARCH" --defer-dynamic-code --jobs "${PYAOT_COMPILER_JOBS:-4}" --cache-dir "${PYAOT_CACHE_DIR:-$STAGE/objects}")
        if [[ "$mode" == optimized ]];then args+=(--release);fi
        while IFS=$'\t' read -r _ name;do
            case "$name" in
                datetimetester|_test_atexit) args+=(--include "test.$name");;
                importlib.metadata.test_zip)
                    args+=(--include "test.test_$name" --include test.test_importlib.metadata.data)
                    for data in tests/psf/test/test_importlib/metadata/data/*.{whl,egg};do
                        args+=(--resource "${data#tests/psf/}")
                    done;;
                nturl2path) args+=(--include test.test_nturl2path --include nturl2path);;
                uuid) args+=(--include test.test_uuid --include uuid);;
                module) args+=(--include test.test_module --include test.typinganndata.ann_module4);;
                type_annotations) args+=(--include test.test_type_annotations --include test.typinganndata.partialexecution);;
                grammar) args+=(--include test.test_grammar --include test.typinganndata.ann_module3);;
                unittest.test_loader) args+=(--include "test.test_$name" --include test.test_unittest.dummy);;
                unittest.test_discovery)
                    args+=(--include "test.test_$name" --root tests/psf/test/test_unittest
                           --include namespace_test_pkg.test_foo --include namespace_test_pkg.bar.test_bar);;
                pkgutil|unittest.testmock.testpatch)
                    args+=(--include "test.test_$name" --root tests/psf/test/test_import/data
                           --include package3.submodule --include package4.submodule);;
                *) args+=(--include "test.test_$name");;
            esac
        done <"$STAGE/$group.tsv"
        if jq -e --arg g "$group" '.modules[]|select(.group==$g and .linked)|.name' "$MANIFEST" >/dev/null;then
            args+=(--include test._linked_cases)
        fi
        for path in tests/psf/test/mathdata/*.txt;do args+=(--resource "${path#tests/psf/}");done
        echo "Building $group on $ARCH in $mode mode"
        "$compiler" "${args[@]}" >"$OUT/$group.build.log" 2>&1 || { tail -10 "$OUT/$group.build.log";exit 1; }
        "$compiler" inspect "$bin" --manifest "$bin.build.json" >"$OUT/$group.inspect.json"
        jq '{abi,target,compiler,compiler_sha256,runtime_sha256,artifact,integer_guards,cache,
             mode:(if .release then "optimized" else "generic" end)}' "$bin.build.json" >"$OUT/$group.build.json"
    fi
    cat "$STAGE/$group.tsv" >>"$STAGE/tasks"
done
# Keep the longest modules at the head of the work queue.
awk -F '\t' '$1=="large" {print}' "$STAGE/tasks" >"$STAGE/ordered"
awk -F '\t' '$1!="large" {print}' "$STAGE/tasks" >>"$STAGE/ordered"
xargs -r -n 2 -P "${PYAOT_PSF_JOBS:-3}" bash "$script" --worker <"$STAGE/ordered"
printf 'group\tmodule\trc\tok\tmethods\tpass\tskip\texcluded\tfail\terror\txfail\txpass\tseconds\tend_markers\n' >"$OUT/results.tsv"
while IFS=$'\t' read -r _ name;do cat "$OUT/$name.tsv" >>"$OUT/results.tsv";done <"$STAGE/tasks"
jq -Rn --arg backend "$BACKEND" --arg arch "$ARCH" --arg mode "$mode" '
    [inputs|split("\t")] as $v |
    [$v[1:][] as $r | [range(0; $r|length) as $i |
        {key:$v[0][$i],value:(if $i<2 then $r[$i] else ($r[$i]|tonumber) end)}] | from_entries] as $rows |
    {backend:$backend,architecture:$arch,mode:$mode,modules:($rows|length),
     totals:([["methods","pass","skip","excluded","fail","error","xfail","xpass"][] as $k |
        {key:$k,value:([$rows[][$k]]|add)}]|from_entries),
     incomplete:[$rows[]|select(.ok!=1)|.module],results:$rows}' <"$OUT/results.tsv" >"$OUT/summary.json"
jq '{backend,architecture,mode,modules,totals,incomplete}' "$OUT/summary.json"
jq -e '.modules>0 and (.incomplete|length)==0' "$OUT/summary.json" >/dev/null

# Reuse the exact executable and selection. Replays are separate from the
# module inventory and start in a fresh work directory on every invocation.
for request in ${PYAOT_PSF_REPLAYS:-};do
    [[ $request =~ ^([[:alnum:]_.]+)=([1-9][0-9]*)$ ]] || {
        echo "Expected module=rounds, got $request" >&2; exit 2; }
    name=${BASH_REMATCH[1]}
    rounds=${BASH_REMATCH[2]}
    group=$(awk -F '\t' -v name="$name" '$2==name {print $1; n++} END{if(n!=1)exit 1}' "$STAGE/tasks") ||
        { echo "Unknown or duplicate replay module $name" >&2; exit 2; }
    replay="$OUT/replays/$name"
    mkdir -p "$replay"
    for ((round=1;round<=rounds;round++));do
        next="$replay/$round"
        mkdir "$next"
        mv "$STAGE/case-$name" "$STAGE/previous-$name-$round"
        OUT="$next" bash "$script" --worker "$group" "$name" >>"$replay/results.tsv"
        # Match status counts except for elapsed seconds and check the
        # individual passing test IDs, including their multiplicities.
        cmp <(cut -f1-12,14 "$OUT/$name.tsv") <(cut -f1-12,14 "$next/$name.tsv")
        cmp <(grep $'^PASS\t' "$OUT/$name.out" | LC_ALL=C sort) \
            <(grep $'^PASS\t' "$next/$name.out" | LC_ALL=C sort)
    done
    echo "$name passed $rounds additional runs"
done

