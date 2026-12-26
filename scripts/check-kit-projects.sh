#!/usr/bin/env bash
# Exercise the quick-start projects from a relocated installation. Optional
# trailing arguments select a Linux loader for a translated compiler.
set -euo pipefail
export LC_ALL=C
unset PYAOT_LIB PYAOT_LLD PYAOT_LLVM_BIN PYAOT_CACHE_DIR PYAOT
root=$(cd "$(dirname "$0")"/.. && pwd)
kit=$(realpath "${1:?extracted compiler kit}")
arch=${2:?compiler architecture}
out=${3:?fresh result directory}
shift 3
runner=("$@")
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
trap 'echo "kit project failed at $LINENO ($BASH_COMMAND)" >&2' ERR
cd "$kit"
digest() { sha256sum "$1"|cut -d' ' -f1; }
compiler=$(digest bin/pyaot)
runtime=$(digest "lib/$arch-unknown-linux-gnu/libpyaot_runtime.a")
mkdir -p "$work/run here/examples/validate"
cp examples/validate/{example.json,hello.txt} "$work/run here/examples/validate"
wheels="$root/tests/ecosystem/archives"
input=("$wheels/python_slugify-8.0.4-py2.py3-none-any.whl" "$wheels/text_unidecode-1.3-py2.py3-none-any.whl")
idna="$wheels/idna-3.10-py3-none-any.whl"
(cd "$root";sha256sum "${input[@]#"$root"/}" "${idna#"$root"/}") >"$out/wheels.sha256"
printf '%s\n' '{"service":"api","status":503}' 'bad' >"$out/log-summary.in"
printf '%s\n' '{"errors": {"api": 1}, "invalid": 1}' >"$out/log-summary.expected"
printf 'OK hello.txt\n' >"$out/validate.expected"
printf '%s\n' 'upper > HELLO, 观测云' 'retry retry' 'retry > 云测观 ,olleH' 'missing > Hello, 观测云' >"$out/backends.expected"
printf 'cafe-gong-zuo\n' >"$out/slugify.expected"
printf '你好 STRASSE!\n' >"$out/text-filters.expected"
printf '%s\n' xn--fsqu00a.xn--fiqs8s xn--caf-dma.example www.example.org >"$out/domain.expected"
project() {
    local name=$1
    shift
    local file="$work/run here/$name" log="$out/$name"
    local -a args=()
    case "$name" in
        validate) args=(examples/validate/example.json);;
        backends) args=(upper retry missing);;
        slugify) args=('Café & 工作');;
        text-filters) args=(shout '你好 Straße');;
        domain) args=('例子.中国' 'café.example' 'www.example.org');;
    esac
    "${runner[@]}" "$kit/bin/pyaot" build "$@" --cache-dir "$work/object cache" --jobs 2 -o "$file" >"$log.log" 2>&1
    [[ -e $log.in ]] || : >"$log.in"
    (cd "$work/run here"; timeout 60 env -i PATH=/nonexistent LANG=C.UTF-8 "${runner[@]}" "./$name" "${args[@]}") \
        <"$log.in" >"$log.out" 2>"$log.err"
    test ! -s "$log.err"
    cmp "$log.expected" "$log.out"
    jq -ce --arg name "$name" --arg arch "$arch" --arg cc "$compiler" --arg lib "$runtime" --arg sha "$(digest "$file")" '
        select(.target==($arch+"-unknown-linux-gnu") and .compiler_sha256==$cc and .runtime_sha256==$lib and
               .artifact.sha256==$sha and .artifact.problems==[] and .artifact.python_link_detected==false and
               .status=="built" and .release==false) |
        {name:$name, target, abi, compiler_sha256, runtime_sha256, elf:.artifact.sha256,
         needed:.artifact.needed, cache:(.cache|{hits,misses,recovered})}
    ' "$file.build.json" >>"$out/results.jsonl"
    echo "$arch installed $name passed"
}
project log-summary examples/log_summary.py
project validate examples/validate/main.py
project backends examples/backends/main.py --include engines.upper --include engines.retry --resource defaults.json
project text-filters --pyproject examples/text_filters/pyproject.toml --project-root src \
    --console-script pyaot-text --entry-point pyaot_text.filters --collect-data text_filters
rc=0
(cd "$work/run here"; timeout 60 env -i PATH=/nonexistent LANG=C.UTF-8 "${runner[@]}" ./text-filters slug hello) \
    >"$out/without-extra.stdout" 2>"$out/without-extra.stderr" || rc=$?
test "$rc" = 1
test ! -s "$out/without-extra.stdout"
printf 'rebuild with the slug extra and its wheels\n' |cmp - "$out/without-extra.stderr"
project slugify --console-script slugify --require python-slugify --wheelhouse "$wheels"
project domain examples/domain.py --script-metadata --wheelhouse "$wheels"
