#!/usr/bin/env bash
# Selection must use target metadata only. Test with real packages and small
# conflicting graphs not present in the pinned application matrix.
set -euo pipefail
cd "$(dirname "$0")"/..
cc=$(realpath "${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}")
out=${1:?evidence directory}
mkdir -p "$out"
out=$(realpath "$out")
w=$(mktemp -d)
trap 'rm -rf -- "$w"' EXIT
trap 'echo "wheelhouse regression at $LINENO ($BASH_COMMAND)" >&2' ERR
real=$(realpath tests/ecosystem/archives)
sha256sum tests/ecosystem/archives/*.whl >"$out/inputs.sha256"
cd "$w"
mkdir pool other
printf 'print("ok")\n' >main.py
printf 'case\texpected\n' >"$out/results.tsv"
check() {
    local id=$1 expected=$2 rc=0
    shift 2
    "$cc" check --report "$out/$id.json" "$@" >stdout 2>"$out/$id.err" || rc=$?
    diff -u <(jq -Sc . stdout) <(jq -Sc . "$out/$id.json")
    if [[ $expected == ok ]];then
        test "$rc" = 0
        jq -e '.status=="lowered" and .dependency_check.errors==[]' "$out/$id.json" >/dev/null
    else
        test "$rc" = 1
        jq -e --arg code "$expected" '.status=="failed" and any(.diagnostics[]; .code==$code)' "$out/$id.json" >/dev/null
    fi
    printf '%s\t%s\n' "$id" "$expected" >>"$out/results.tsv"
}
check closure ok main.py --require 'requests>=2.32,<3' --wheelhouse "$real"
jq -e '([.distributions[].name|ascii_downcase|gsub("_";"-")]|sort)==
  ["certifi","charset-normalizer","idna","requests","urllib3"] and (.archives|length)==5' "$out/closure.json" >/dev/null
check console ok --console-script slugify --distribution python_slugify --wheelhouse "$real"
jq -e '.console_script.name=="slugify" and [.distributions[].name]==["python-slugify","text-unidecode"]' "$out/console.json" >/dev/null
check extra E213 main.py --require 'requests[socks]' --wheelhouse "$real"
jq -e 'any(.dependency_check.requirements[]; .name=="pysocks" and .status=="missing")' "$out/extra.json" >/dev/null
check absent E216 main.py --require nothing --wheelhouse not-here

# A newer branch adds stale and conflicts only after b adds a constraint.
# The surviving cycle must reactivate c's extra, then select d only on ARM.
make_wheel() {
    local name=$1 version=$2 tag=${TAG:-py3} build=${BUILD:+$BUILD-} dir=$1-$2.dist-info
    shift 2
    local file="$w/${POOL:-pool}/$name-$version-$build$tag-none-any.whl"
    mkdir "$dir"
    printf 'Wheel-Version: 1.0\nRoot-Is-Purelib: true\nTag: %s\n' "${INSIDE:-$tag-none-any}" >"$dir/WHEEL"
    printf '%s\n' "Name: $name" "Version: $version" "$@" >"$dir/METADATA"
    printf 'VERSION = "%s"\n' "$version" >"$name.py"
    zip -q "$file" "$dir/"{METADATA,WHEEL} "$name.py"
    rm -- "$name.py"
    rm -r -- "$dir"
}
make_wheel a 3 'Requires-Python: >=3.16'
make_wheel a 2 'Requires-Dist: stale' 'Requires-Dist: c>=2'
make_wheel a 1 'Requires-Dist: c<2'
make_wheel stale 1
make_wheel b 1 'Requires-Dist: c[cli]<2'
make_wheel c 2
make_wheel c 1 'Provides-Extra: cli' 'Requires-Dist: a; extra=="cli"' \
    'Requires-Dist: d; extra=="cli" and platform_machine=="aarch64"'
make_wheel d 1
make_wheel d 2rc1
BUILD=4 make_wheel d 1 'Summary: build 4'
BUILD=10 make_wheel d 1 'Summary: build 10'
POOL=other BUILD=10 make_wheel d 1 'Summary: other directory'
touch pool/{unrelated-1-py3-none-any,d-9-py316-none-any,d-8-py3-none-linux_x86_64,d-7-cp315-abi3-any}.whl
ln -s d-1-py3-none-any.whl pool/d-6-py3-none-any.whl
both=(main.py --require a --require b --wheelhouse pool)
check backtrack ok "${both[@]}" --wheelhouse other --target aarch64
jq -e --arg digest "$(sha256sum pool/d-1-10-*.whl|cut -d' ' -f1)" '
    [.distributions[]|[.name,.version]]==[["a","1"],["b","1"],["c","1"],["d","1"]] and
    .dependency_check.enabled_extras.c==["cli"] and .archives[-1].sha256==$digest and
    [.archives[].root]==[1,2,3,4]' "$out/backtrack.json" >/dev/null
check inactive ok "${both[@]}" --target x86_64
jq -e '[.distributions[].name]==["a","b","c"]' "$out/inactive.json" >/dev/null
check priority ok main.py --require d --wheelhouse other --wheelhouse ./other --wheelhouse pool
jq -e --arg digest "$(sha256sum other/*.whl|cut -d' ' -f1)" '.archives[0].sha256==$digest' "$out/priority.json" >/dev/null
check prerelease ok main.py --require d==2rc1 --wheelhouse pool
jq -e '.distributions[0].version=="2rc1"' "$out/prerelease.json" >/dev/null
check pinned E213 "${both[@]}" --root pool/a-2-py3-none-any.whl
check conflict E213 "${both[@]}" --require 'a>1'
check unreferenced E201 "${both[@]}" --include stale
cp pool/d-1-py3-none-any.whl pool/x-1-py3-none-any.whl
check wrong_name E216 main.py --require x --wheelhouse pool
INSIDE=cp315-abi3-any make_wheel y 1
check wrong_tag E216 main.py --require y --wheelhouse pool
check corrupt E206 main.py --require unrelated --wheelhouse pool
ln -s pool alias
sha256sum pool/*.whl >before
for action in check build;do
    destination=--report
    if [[ $action == build ]];then destination=-o;fi
    rc=0
    "$cc" "$action" main.py --wheelhouse pool --require absent "$destination" alias/stale-1-py3-none-any.whl \
        >"$out/$action.log" 2>&1 || rc=$?
    test "$rc" = 1
    grep -q E501 "$out/$action.log"
    sha256sum -c --quiet before
    printf 'preserve_%s\tE501\n' "$action" >>"$out/results.tsv"
done
cat "$out/results.tsv"
