#!/usr/bin/env bash
# Verify rejection without ever asking the compiled application to parse or run source.
set -euo pipefail
cd "$(dirname "$0")"/..
root=tests/psf
out=${1:-reports/psf-syntax}
mkdir -p "$out"
out=$(cd "$out" && pwd)
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
compiler=${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}
arch=${PYAOT_ARCH:-$(uname -m)}
(cd "$root" && sha256sum -c --quiet SHA256SUMS)
while read -r f;do
    rc=0
    "$compiler" check "$root/syntax/$f" >"$stage/$f.json" 2>"$stage/$f.err" || rc=$?
    jq -c --arg name "$f" --argjson rc "$rc" '
        .diagnostics[0] as $first |
        {path:$name,status:$rc,code:$first.code,line:$first.line,column:$first.column,message:$first.message,
        rejected:($rc==1 and .status=="failed" and ($first.code=="E100" or $first.code=="E101" or $first.code=="E102")
           and $first.file==$name and $first.line>0 and $first.column>0)}' "$stage/$f.json"
done < <(jq -r '.[].path' "$root/syntax/manifest.json") >"$stage/rejections"
jq -s --slurpfile expected "$root/syntax/manifest.json" '
    INDEX(.[];.path) as $reports |
    [$expected[0][]|. as $e|$reports[$e.path] + {original:$e}] as $all |
    {cases:($all|length),rejected:([$all[]|select(.rejected)]|length),
    matching_line:([$all[]|select(.line==.original.line)]|length),
    matching_location:([$all[]|select(.line==.original.line and .column==.original.column)]|length),
    missed:[$all[]|select(.rejected!=true)|.original.path],details:$all}' "$stage/rejections" >"$out/rejections.json"
jq 'del(.details)' "$out/rejections.json"
args=(build "$root/pep646_cases.py" -o "$stage/pep646" --target "$arch" --cache-dir "${PYAOT_CACHE_DIR:-$stage/cache}" --jobs "${PYAOT_COMPILER_JOBS:-4}")
if [[ ${PYAOT_MODE:-generic} == optimized ]];then args+=(--release);fi
"$compiler" "${args[@]}" >"$out/pep646.build.log" 2>&1
"$compiler" inspect "$stage/pep646" --manifest "$stage/pep646.build.json" >"$out/pep646.inspect.json"
program=("$stage/pep646")
if [[ "$arch" != "$(uname -m)" ]];then
    case "$arch" in x86_64) ld=ld-linux-x86-64.so.2;; aarch64) ld=ld-linux-aarch64.so.1;; *) exit 2;; esac
    lib=/usr/$arch-linux-gnu/lib
    program=("$lib/$ld" --library-path "$lib" "${program[@]}")
fi
timeout 90 "${program[@]}" | tee "$out/pep646.out"
test "$(cat "$out/pep646.out")" = 'PEP 646: 103 outputs verified'
jq -e '.cases>0 and .cases==.rejected and (.missed|length)==0' "$out/rejections.json" >/dev/null

