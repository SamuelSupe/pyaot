#!/usr/bin/env bash
# Exercise installed compilers, not worktree binaries. Run inside Linux with
# both target toolchains and binfmt support for the other architecture.
set -euo pipefail
export LC_ALL=C
unset PYAOT_LIB PYAOT_LLD PYAOT_LLVM_BIN PYAOT_CACHE_DIR PYAOT
root=$(cd "$(dirname "$0")"/.. && pwd)
dist=$(realpath "${1:?directory from assemble-kits.sh}")
out=${2:?fresh report directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'echo "kit test failed at $LINENO ($BASH_COMMAND)" >&2' ERR
(cd "$dist";sha256sum -c SHA256SUMS)
(cd "$root";sha256sum docs/{KIT,MIGRATION,DEMOS}.md docs/support.json) >"$out/packaging.sha256"
printf 'compiler\ttarget\tmode\tcompiler_sha256\truntime_sha256\telf_sha256\n' >"$out/results.tsv"
mkdir "$out/dispatch"
printf 'compiler\ttarget\tmode\telf_sha256\tscenario\toutput_sha256\n' >"$out/dispatch/results.tsv"
printf '8\n(2, 1)\n265252859812191058636308480000000\n' >"$work/expected.txt"
digest() { sha256sum "$1"|cut -d' ' -f1; }
check_product() {
    local path=$1
    jq -e --arg cc "$compiler" --arg lib "$runtime" --arg elf "$(digest "$path")" --arg target "$target" \
        --arg mode "$mode" '.compiler_sha256==$cc and .runtime_sha256==$lib and .artifact.sha256==$elf
         and .artifact.arch==$target and .artifact.python_link_detected==false and
         .artifact.problems==[] and .release==($mode=="optimized")' "$path.build.json" >/dev/null
}
check_dispatch() {
    local id=$1 sum=$2 x=$3 y=$4 left=$5 right=$6 log="$out/dispatch/$name-$1"
    timeout 30 env -i PATH=/nonexistent LANG=C.UTF-8 "${runner[@]}" "$add" "$x" "$y" "$left" "$right" \
        >"$log.out" 2>"$log.err"
    test ! -s "$log.err"
    cmp "$log.out" <(printf '%s\n' "$sum" "$left$right" "$left/$right")
    printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$host" "$target" "$mode" "$add_hash" "$id" \
        "$(digest "$log.out")" >>"$out/dispatch/results.tsv"
}
runner_for() {
    runner=()
    if [[ $1 != "$(uname -m)" ]];then
        lib="/usr/$1-linux-gnu/lib"
        case "$1" in
            x86_64) loader=ld-linux-x86-64.so.2;;
            aarch64) loader=ld-linux-aarch64.so.1;;
        esac
        runner=("$lib/$loader" --library-path "$lib")
    fi
}
for host in aarch64 x86_64;do
    cd "$work"
    files=("$dist"/*-"$host"-linux-gnu.tar.xz)
    [[ ${#files[@]} == 1 ]]
    mkdir "$host installation"
    tar -xf "${files[0]}" -C "$host installation"
    cd "$host installation"/pyaot-*
    sha256sum --quiet -c SHA256SUMS
    (cd notices;sha256sum --quiet -c SHA256SUMS)
    cmp "$root/docs/KIT.md" README.md
    cmp "$root/docs/MIGRATION.md" MIGRATION.md
    cmp "$root/docs/support.json" compatibility/support.json
    diff -r "$root/examples" examples
    cp notices/SHA256SUMS "$out/$host.notices.sha256"
    runner_for "$host"
    if (( ${#runner[@]} ));then runner+=(--argv0 unrelated-program-name);fi
    cc=("${runner[@]}" "$PWD/bin/pyaot")
    compiler=$(digest bin/pyaot)
    # Use the shipped example verbatim, with operands supplied only after linking.
    awk '/^cat > add\.py <</ {body=1;next} body && /^PY$/ {exit} body' README.md >"$work/add.py"
    test -s "$work/add.py"
    if [[ $host == aarch64 ]];then cp "$work/add.py" "$out/dispatch/add.py"
    else cmp "$work/add.py" "$out/dispatch/add.py";fi
    "${cc[@]}" modules >"$out/$host.modules.json"
    cmp compatibility/modules.json "$out/$host.modules.json"
    "${cc[@]}" check examples/integers.py --report "$out/$host.check.json" >/dev/null
    jq -e '.status=="lowered"' "$out/$host.check.json" >/dev/null
    for failure in runtime tools;do
        rc=0
        if [[ $failure == runtime ]];then
            code=E503
            "${cc[@]}" doctor --runtime "$work/no-runtime.a" >"$out/$host.$failure.json" 2>"$out/$host.$failure.err" || rc=$?
        else
            code=E502
            PYAOT_LLVM_BIN="$work/no-llvm" "${cc[@]}" doctor >"$out/$host.$failure.json" 2>"$out/$host.$failure.err" || rc=$?
        fi
        test "$rc" = 1
        jq -e --arg code "$code" '.status=="failed" and .stage=="build" and
            .executed==false and .diagnostics[0].code==$code' "$out/$host.$failure.json" >/dev/null
    done
    for target in aarch64 x86_64;do
        runtime=$(digest "lib/$target-unknown-linux-gnu/libpyaot_runtime.a")
        runner_for "$target"
        probe=(--target "$target")
        if [[ $target == "$(uname -m)" ]];then probe+=(--run);fi
        "${cc[@]}" doctor "${probe[@]}" >"$out/$host-$target.doctor.json"
        jq -e --arg host "$host" --arg arch "$target" --arg machine "$(uname -m)" \
            --arg cc "$compiler" --arg lib "$runtime" '
            .status=="ready" and .host==$host and .target==($arch+"-unknown-linux-gnu") and
            .executed==($arch==$machine) and .run_requested==.executed and
            .compiler_sha256==$cc and .runtime_sha256==$lib and
            .artifact.arch==$arch and .artifact.python_link_detected==false and .artifact.problems==[]
        ' "$out/$host-$target.doctor.json" >/dev/null
        for mode in generic optimized;do
            name=$host-$target-$mode
            file="$work/$name app"
            args=()
            if [[ $mode == optimized ]];then args+=(--release);fi
            if [[ $target != "$host" ]];then args+=(--target "$target");fi
            "${cc[@]}" build examples/integers.py "${args[@]}" -o "$file" --emit-dir "$file.ir" \
                >"$out/$name.log" 2>&1
            "${cc[@]}" inspect "$file" --manifest "$file.build.json" --evidence-dir "$file.ir" \
                >"$out/$name.inspect.json"
            cp "$file.build.json" "$out/$name.build.json"
            elf=$(digest "$file")
            check_product "$file"
            timeout 30 env -i PATH=/nonexistent "${runner[@]}" "$file" 7 >"$file.out" 2>"$file.err"
            test ! -s "$file.err"
            cmp "$file.out" "$work/expected.txt"
            if [[ $host == x86_64 ]];then cmp "$file" "$work/aarch64-$target-$mode app";fi
            printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$host" "$target" "$mode" "$compiler" "$runtime" "$elf" >>"$out/results.tsv"
            add="$work/$name add"
            "${cc[@]}" build "$work/add.py" "${args[@]}" -o "$add" >"$out/dispatch/$name.log" 2>&1
            check_product "$add"
            cp "$add.build.json" "$out/dispatch/$name.build.json"
            add_hash=$(digest "$add")
            if [[ $host == x86_64 ]];then cmp "$add" "$work/aarch64-$target-$mode add";fi
            check_dispatch overflow 9223372036854775808 9223372036854775807 1 观测 云
            check_dispatch negative -4 -7 3 north west
            check_dispatch runtime 36893488147419103232 18446744073709551616 18446744073709551616 \
                "${add_hash:0:32}" "${add_hash:32:32}"
        done
    done
    runner_for "$host"
    bash "$root/scripts/check-kit-projects.sh" "$PWD" "$host" "$out/projects-$host" "${runner[@]}"
    sha256sum --quiet -c SHA256SUMS
done
test "$(wc -l <"$out/results.tsv")" -eq 9
test "$(wc -l <"$out/dispatch/results.tsv")" -eq 25
echo '8 installed compiler/target/mode combinations passed'
# Run only files extracted from the companion archives. The expected output
# comes from the checked-in examples and frozen reference, not the package.
printf 'target\tcase\texit\telf_sha256\n' >"$out/demos.tsv"
check_demo() {
    local id=$1 command=$2 status=$3 rc=0
    shift 3
    local log="$out/$host-$id"
    timeout 60 env -i PATH=/nonexistent LANG=C.UTF-8 "${runner[@]}" \
        "$PWD/bin/$command" "$@" >"$log.out" 2>"$log.err" || rc=$?
    test "$rc" -eq "$status"
    if [[ $status == 0 || $id == mismatch ]];then
        test ! -s "$log.err"
        cmp "$log.out" "$work/$id.expected"
    else
        test ! -s "$log.out"
        cmp "$log.err" "$work/$id.expected"
    fi
    printf '%s\t%s\t%s\t%s\n' "$host" "$id" "$rc" "$(digest "bin/$command")" >>"$out/demos.tsv"
}
cp "$work/expected.txt" "$work/integers.expected"
printf '%s\n' 9223372036854775808 观测云 3.5 TypeError done >"$work/dispatch.expected"
printf 'OK hello.txt\n' >"$work/validate.expected"
printf 'missing: absent.json\n' >"$work/missing.expected"
mkdir "$work/bad input"
for name in a.txt b.txt manifest.json;do
    jq -je --arg file "data/$name" '.cases[]|select(.id=="validate")|.runs[1].files[$file]' \
        "$root/tests/demos.json" >"$work/bad input/$name"
done
jq -je '.cases[]|select(.id=="validate")|.runs[3].files["data/manifest.json"]' \
    "$root/tests/demos.json" >"$work/bad input/invalid.json"
jq -je '.results.validate.runs[1].stdout' "$root/tests/demos.reference.json" >"$work/mismatch.expected"
jq -je '.results.validate.runs[3].stderr' "$root/tests/demos.reference.json" >"$work/invalid.expected"
jq -je '.results.validate.runs[4].stderr' "$root/tests/demos.reference.json" >"$work/usage.expected"
jq -je '.results.log_summary.runs[2].stdout' "$root/tests/demos.reference.json" >"$work/log_summary.expected"
jq -je '.results.backends.runs[1].stdout' "$root/tests/demos.reference.json" >"$work/backends.expected"
for host in aarch64 x86_64;do
    cd "$work"
    files=("$dist"/demos/*-"$host"-linux-gnu.tar.xz)
    [[ ${#files[@]} == 1 ]]
    mkdir "$host programs"
    tar -xf "${files[0]}" -C "$host programs"
    cd "$host programs"/pyaot-demos-*
    sha256sum --quiet -c SHA256SUMS
    (cd notices;sha256sum --quiet -c SHA256SUMS)
    cmp "$root/docs/DEMOS.md" README.md
    cmp "$out/$host.notices.sha256" notices/SHA256SUMS
    jq -e --arg arch "$host-unknown-linux-gnu" \
        '(.programs|length)==5 and all(.programs[]; .target==$arch and .release==true)' programs.json >/dev/null
    jq -r '.programs[]|.artifact.sha256+"  bin/"+.name' programs.json |sha256sum --quiet -c -
    runner_for "$host"
    check_demo integers integers 0 7
    check_demo dispatch dispatch 0
    check_demo log_summary log_summary 0 <data/requests.jsonl
    check_demo validate validate 0 data/example.json
    check_demo mismatch validate 1 "$work/bad input/manifest.json"
    check_demo missing validate 2 absent.json
    check_demo invalid validate 3 "$work/bad input/invalid.json"
    check_demo usage validate 64
    check_demo backends backends 0 missing upper retry retry
    sha256sum --quiet -c SHA256SUMS
done
test "$(wc -l <"$out/demos.tsv")" -eq 19
echo '18 installed demo scenarios passed'
