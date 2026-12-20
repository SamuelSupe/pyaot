#!/usr/bin/env bash
# Isolated target execution. strace stays outside the sandbox. Start analysis at
# the target exec boundary so namespace setup is not mistaken for target I/O.
set -euo pipefail
cd "$(dirname "$0")"/..
trial=$(realpath "$1")
work="$trial/${2:-isolated}"
mkdir "$work"
exec 3>"$work/results.tsv"
printf 'arch\tmode\tcase\texit\tsha256\n' >&3
run() {
    caseid=$1; shift
    prefix="$out/$caseid"
    prog=$1;shift
    expected_status=$1;shift
    test -f "$prefix.in" || : >"$prefix.in"
    test -f "$prefix.expected-err" || : >"$prefix.expected-err"
    cp "$build/$prog" "$root/app"
    test "$(sha256sum "$root/app" |cut -d' ' -f1)" = "$(jq -r .artifact.sha256 "$build/$prog.build.json")"
    alias_file="$build/$prog.evidence/elf.txt"
    if grep -E '\((RPATH|RUNPATH)\)|libpython|PyEval_|Py_Initialize' "$alias_file";then exit 1;fi
    grep -q 'Requesting program interpreter: ' "$alias_file"
    expected_libs=libc.so.6,libgcc_s.so.1,libm.so.6
    # GNU ld and lld can differ in whether they record the target loader
    # explicitly. No additional runtime library is permitted.
    local loader=ld-linux-aarch64.so.1
    if [[ $arch = x86_64 ]];then loader=ld-linux-x86-64.so.2;fi
    if jq -e --arg loader "$loader" '.artifact.needed | index($loader)!=null' "$build/$prog.build.json" >/dev/null;then
        expected_libs=$loader,$expected_libs
    fi
    test "$(jq -r '.artifact.needed|sort|join(",")' "$build/$prog.build.json")" = "$expected_libs"
    set +e
    timeout 30 strace -f -qq -s 384 -e trace=execve,execveat,open,openat,openat2,connect,socket,clone,clone3,access,readlink \
        -o "$prefix.setup" bwrap --unshare-all --die-with-parent --new-session --clearenv \
        --ro-bind "$root" / --dev /dev --proc /proc --tmpfs /tmp --chdir /data \
        --setenv LC_ALL C --setenv TZ UTC /app "$@" <"$prefix.in" >"$prefix.out" 2>"$prefix.err" 3>&-
    status=$?
    set -e
    if [[ "$status" != "$expected_status" ]]; then
        echo "$arch-$mode $caseid exit $status, expected $expected_status" >&2; head -12 "$prefix.err" >&2; exit 1
    fi
    cmp "$prefix.out" "$prefix.expected"
    cmp "$prefix.err" "$prefix.expected-err"
    sed -n '/execve("\/app",/,$p' "$prefix.setup" >"$prefix.strace"
    test -s "$prefix.strace"
    # Linux binfmt may hand each x86-64 image to the translator once.
    # spawn_reentry starts one resource tracker and one application child,
    # both using the verified image and the native worker argument.
    awk -v arch="$arch" -v host="$(uname -m)" -v name="$caseid" '
        BEGIN {expected = name=="spawn_reentry" ? 3 : 1}
        /execve\(/ {
            if (++starts > expected || !/execve\("\/app",/ || seen[$1]++) bad=1
            if (starts > 1 && !/execve\("\/app", \["\/app", "--pyaot-multiprocessing-worker"\]/) bad=1
        }
        /execveat\(/ {
            if (arch!="x86_64" || host!="aarch64" || !seen[$1] || ++handoffs[$1]>1 ||
                !/execveat\([0-9]+, "\/app",/) bad=1
        }
        END {exit (bad || starts != expected)}' "$prefix.strace" || {
        echo "unexpected execution, see $prefix.strace" >&2; exit 1
    }
    if grep -Ei '(libpython|/python[0-9.]*"|\.py[co]?"|connect\(.*AF_INET)' "$prefix.strace";then exit 1;fi
    printf '%s\t%s\t%s\t%s\t%s\n' "$arch" "$mode" "$caseid" "$status" "$(sha256sum "$prefix.out"|cut -d' ' -f1)" >&3
}
for arch in aarch64 x86_64;do
    for mode in generic optimized;do
        build="$trial/build/artifacts/$arch-$mode"
        out="$work/$arch-$mode"
        root="$out/root"
        mkdir -p "$root"/{lib,lib64,data,proc,dev,tmp}
        if [[ $arch = aarch64 ]];then
            cp -L /lib/aarch64-linux-gnu/{ld-linux-aarch64.so.1,libc.so.6,libgcc_s.so.1,libm.so.6} "$root/lib/"
        else
            cp -L /usr/x86_64-linux-gnu/lib/ld-linux-x86-64.so.2 "$root/lib64/"
            cp -L /usr/x86_64-linux-gnu/lib/{libc.so.6,libgcc_s.so.1,libm.so.6} "$root/lib/"
        fi
        cp "$trial/fixtures/examples/validate/"{example.json,hello.txt} "$root/data"
        mkdir -p "$root/data/certdata"
        cp "$trial/fixtures/tests/cases/certdata/"{pycacert,keycert3}.pem "$root/data/certdata/"
        (cd "$root";find . -type f -print0| LC_ALL=C sort -z |xargs -0 sha256sum) >"$out/system.sha256"
        echo "isolated $arch $mode"
        printf '%s\n' -6 '(-3, 2)' 265252859812191058636308480000000 >"$out/negative.expected"
        run negative integers 0 -7
        printf '%s\n' 9223372036854775808 '(3074457345618258602, 1)' 265252859812191058636308480000000 >"$out/overflow.expected"
        run overflow integers 0 9223372036854775807
        printf '%s\n' 9223372036854775808 观测云 3.5 TypeError done >"$out/dispatch.expected"
        run dispatch dispatch 0
        for id in s14a s15;do
            jq -j --arg id "$id" '.results[$id].runs[0].stdout' "$trial/fixtures/tests/semantics.reference.json" >"$out/$id.expected"
            run "$id" "$id" 0
        done
        for id in xml_dtd sql_functions ssl_bio digest_options debugger_step monitoring spawn_reentry; do
            jq -je --arg id "$id" '.results[$id].runs[0].stdout' "$trial/fixtures/tests/library.reference.json" >"$out/$id.expected"
            run "$id" "lib_$id" 0
        done
        printf 'cafe-gong-zuo\n' >"$out/slugify.expected"
        run slugify slugify 0 'Café & 工作'
        jq -j '.cases[0].runs[2].stdin' "$trial/fixtures/tests/demos.json" >"$out/json.in"
        jq -j '.results.log_summary.runs[2].stdout' "$trial/fixtures/tests/demos.reference.json" >"$out/json.expected"
        run json log_summary 0
        printf 'OK hello.txt\n' >"$out/checksum.expected"
        run checksum validate 0 example.json
        : >"$out/missing.expected"
        printf 'missing: absent.json\n' >"$out/missing.expected-err"
        run missing validate 2 absent.json
        jq -j '.results.backends.runs[1].stdout' "$trial/fixtures/tests/demos.reference.json" >"$out/plugins.expected"
        run plugins backends 0 missing upper retry retry
        # The target loader is invoked only with the already verified target.
        loader=/lib/ld-linux-aarch64.so.1
        if [[ $arch = x86_64 ]];then loader=/lib64/ld-linux-x86-64.so.2;fi
        bwrap --unshare-all --clearenv --ro-bind "$root" / --dev /dev --proc /proc "$loader" --list /app >"$out/loaded.txt"
        if grep -i 'python\|not found' "$out/loaded.txt";then exit 1;fi
    done
done
echo "isolated target runs verified: $(( $(wc -l < "$work/results.tsv") - 1 ))"
