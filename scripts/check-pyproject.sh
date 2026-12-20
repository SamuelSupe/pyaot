#!/usr/bin/env bash
# Compare a local source project with a CPython console entry. Build tools
# and package installers are deliberately absent from the test workflow.
set -euo pipefail
cd "$(dirname "$0")"/..
cc=$(realpath "${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}")
py=$(realpath "${ORACLE_PYTHON:?set ORACLE_PYTHON to CPython 3.15.3}")
out=${1:?evidence directory}
mkdir -p "$out"
out=$(realpath "$out")
w=$(mktemp -d)
trap 'rm -rf -- "$w"' EXIT
trap 'echo "project regression at $LINENO ($BASH_COMMAND)" >&2' ERR
cp -R examples/text_filters "$w/project"
cp examples/domain.py tests/ecosystem/archives/{idna,python_slugify,text_unidecode}-*.whl "$w/"
wheels=$(realpath tests/ecosystem/wheels)
(cd "$wheels" && sha256sum --quiet -c ../wheels.sha256)
sha256sum examples/domain.py examples/text_filters/{pyproject.toml,src/text_filters/*} \
    tests/ecosystem/archives/{idna,python_slugify,text_unidecode}-*.whl >"$out/inputs.sha256"
cd "$w"
mkdir launch run
# This metadata resides solely on the reference interpreter's search path.
mkdir -p reference/pyaot_text-1.0.0.dist-info
printf 'Name: pyaot-text\nVersion: 1.0.0\n' >reference/pyaot_text-1.0.0.dist-info/METADATA
cat >reference/pyaot_text-1.0.0.dist-info/entry_points.txt <<'INI'
[console_scripts]
pyaot-text = text_filters.cli:main
[pyaot_text.filters]
initials = text_filters.transforms:initials
shout = text_filters.transforms:shout
slug = text_filters.transforms:slug
INI
cat >reference/run.py <<'PY'
import sys
from importlib.metadata import entry_points
sys.path[:0] = [sys.argv.pop(1) for _ in range(3)]
script, = entry_points(group="console_scripts", name="pyaot-text")
raise SystemExit(script.load()())
PY
manifest=project/pyproject.toml
cat >>"$manifest" <<'TOML'

[build-system]
requires = ["must-not-install-me"]
build-backend = "never_execute"
[tool.local]
private-setting = "not-for-runtime"
TOML
echo 'raise RuntimeError("build backend must not run")' >project/src/never_execute.py
echo 'raise AssertionError("unexpected import from cwd")' >text_filters.py
options=(--project-root src --console-script pyaot-text --entry-point pyaot_text.filters --collect-data text_filters)
main=(--pyproject "$manifest" "${options[@]}")
slug=(--extra SLUG --root python_slugify-*.whl --root text_unidecode-*.whl)
printf 'case\texpected\n' >"$out/checks.tsv"
check() {
    local id=$1 result=$2 rc=0
    shift 2
    "$cc" check "$@" >"$out/$id.json" 2>"$out/$id.err" || rc=$?
    if [[ $result == ok ]];then
        test "$rc" = 0
        jq -e '.status=="lowered" and .dependency_check.errors==[]' "$out/$id.json" >/dev/null
    else
        test "$rc" = 1
        jq -e --arg code "$result" '.status=="failed" and any(.diagnostics[]; .code==$code)' "$out/$id.json" >/dev/null
    fi
    printf '%s\t%s\n' "$id" "$result" >>"$out/checks.tsv"
}
check base ok "${main[@]}"
jq -e --arg sha "$(sha256sum "$manifest"|cut -d' ' -f1)" '
    .pyproject=={file:"project/pyproject.toml",sha256:$sha,root:0,extras:[]} and
    .distributions[0].kind=="pyproject" and .console_script.module=="text_filters.cli" and
    (.entry_points|length)==3 and all(.entry_points[]; .root==0) and
    .dependency_check.requirements[0].status=="inactive" and
    all(.sources[]; .module!="never_execute") and
    any(.resources[]; .name=="text_filters/suffix.txt")
' "$out/base.json" >/dev/null
check extra ok "${main[@]}" "${slug[@]}" --extra slug
jq -e '.pyproject.extras==["slug"] and .dependency_check.enabled_extras["pyaot-text"]==["slug"] and
    any(.dependency_check.requirements[]; .name=="text-unidecode" and .status=="satisfied")' "$out/extra.json" >/dev/null
check absent E213 "${main[@]}" --extra slug
check unknown E213 "${main[@]}" --extra unknown
check missing_src E214 --pyproject "$manifest" --project-root nosrc -m text_filters.cli
check module ok --pyproject "$manifest" --project-root src -m text_filters.cli
echo 'print("ready")' >launch/main.py
check script ok --pyproject "$manifest" --project-root src launch/main.py --entry-point pyaot_text.filters=initials
cp text_filters.py launch/
check shadow E211 --pyproject "$manifest" --project-root src launch/main.py --entry-point pyaot_text.filters
bad() {
    printf '[project]\nname="demo"\nversion="2"\n%s\n' "$3" >invalid.toml
    check "$1" "$2" --pyproject invalid.toml launch/main.py
}
bad invalid E214 'dependencies=[1,2]'
bad dynamic E214 'dynamic = ["dependencies"]'
bad reserved E214 'entry-points.console_scripts.bad = "cli:main"'
bad ambiguous E214 $'optional-dependencies.x_y=[]\noptional-dependencies.x-y=[]'
bad wrong_name E214 'scripts.bad="missing.attribute"'
bad injection E214 'description = "one\nRequires-Dist: injected"'
bad url E213 'dependencies=["thing @ https://example.invalid/private"]'
bad syntax E214 'version="https://example.invalid/private"'
bad malformed E212 'dependencies=["thing :> 3"]'
bad incompatible E213 'requires-python="<3"'
if grep -E 'example[.]invalid|not-for-runtime' "$out"/*.{json,err};then exit 1;fi
cat >markers.toml <<'TOML'
[project]
name="demo"
version="2"
[project.optional-dependencies]
test_fast=["absent ; platform_machine == 'x86_64' or sys_platform == 'darwin'"]
TOML
check disabled ok --pyproject markers.toml --target x86_64 launch/main.py
check inactive ok --pyproject markers.toml --target aarch64 --extra test-fast launch/main.py
check needed E213 --pyproject markers.toml --target x86_64 --extra test.fast launch/main.py
cat >groups.toml <<'TOML'
[dependency-groups]
Build_Test = ["idna>=3.9", {include-group="support"}]
support = ["idna==3.10", "idna>=3.9"]
cli = [{include-group="build.test"}, "idna<4"]
unused = [{unsupported-key="bar"}]
loop1 = [{include-group="loop2"}]
loop2 = [{include-group="loop1"}]
conflict = [{include-group="cli"}, "idna>4"]
missing = [{include-group="unknown"}]
TOML
inline=(domain.py --script-metadata --pyproject groups.toml --dependency-group cli --root idna-*.whl)
check inline ok "${inline[@]}"
jq -e '.distributions|length==1 and .[0].name=="idna"' "$out/inline.json" >/dev/null
jq -e '.script_metadata=={first_line:1,last_line:4,requires_python:">=3.10"} and
    [.dependency_check.requirements[] | select(.from=="<group:cli>")|.requirement]==
    ["idna>=3.9","idna==3.10","idna>=3.9","idna<4"] and
    any(.dependency_check.requirements[];.from=="<script>" and .status=="satisfied")' "$out/inline.json" >/dev/null
check group_cycle E214 launch/main.py --pyproject groups.toml --dependency-group loop1
check nested_missing E214 launch/main.py --pyproject groups.toml --dependency-group missing
check group_conflict E213 domain.py --pyproject groups.toml --dependency-group conflict --root idna-*.whl
check future_key E214 launch/main.py --pyproject groups.toml --dependency-group unused
printf '[dependency-groups]\nTest_A=[]\n"test.a"=[]\n' >duplicate.toml
check duplicate_group E214 launch/main.py --pyproject duplicate.toml --dependency-group test-a
printf '[dependency-groups]\ng0=[]\n' >fanout.toml
for i in {1..17};do
    printf 'g%d=[{include-group="g%d"}, {include-group="g%d"}]\n' "$i" "$((i-1))" "$((i-1))" >>fanout.toml
done
check expanded_limit E214 launch/main.py --pyproject fanout.toml --dependency-group g17
check no_wheel E213 domain.py --script-metadata
check no_metadata E215 launch/main.py --script-metadata
check module_metadata E215 -m text_filters --script-metadata
cat domain.py domain.py >twice.py
check duplicate_script E215 twice.py --script-metadata
printf '# /// script\n# requires-python="<3.12"\n# ///\n' >version.py
check script_python E213 version.py --script-metadata
printf '# /// script\n# dependencies=["name @ https://example.invalid/private"]\n# ///\n' >url.py
check script_url E213 url.py --script-metadata
printf '# /// script\n# dependencies = [4]\n# ///\n' >bad.py
check bad_inline E215 bad.py --script-metadata
jq -e '.diagnostics[0].line==2' "$out/bad_inline.json" >/dev/null
"$cc" check bad.py |jq -e '.status=="lowered" and .script_metadata==null' >/dev/null
printf '# /// script\n# requires-python="<3"\nprint(1)\n# /// script\n# requires-python=">=3"\n# ///\n' >unclosed.py
check unclosed_ignored ok unclosed.py --script-metadata
cat >embedded.py <<'PY'
# /// foreign
# this is not TOML
# ///
# /// script
# dependencies=[]
#
# [tool.notes]
# body="""
# ///
# keep this as a literal
# """
# ///
print(42)
PY
check embedded ok embedded.py --script-metadata
jq -e '.script_metadata.first_line==4 and .script_metadata.last_line==12' "$out/embedded.json" >/dev/null
printf '# coding: latin-1\r\n# /// script\r\n# [tool.example]\r\n# title="caf\351"\r\n# ///\r\n' >encoded.py
check encoded ok encoded.py --script-metadata
cp "$manifest" mixed.toml
cat groups.toml >>mixed.toml
check mixed ok launch/main.py --pyproject mixed.toml --dependency-group cli --root idna-*.whl
jq -e '.distributions[0].provides_extra==["slug"] and (.distributions[0].requires_dist|length)==1
    and .pyproject.dependency_groups==[{name:"cli"}]' "$out/mixed.json" >/dev/null
if grep -Fq 'example.invalid' "$out"/script_url.*;then exit 1;fi
domains=('例子.中国' 'café.example' 'www.example.org')
"$py" -ISB -c 'import sys,runpy;sys.path.insert(0,sys.argv.pop(1));runpy.run_path("domain.py",run_name="__main__")' \
    idna-*.whl "${domains[@]}" >"$out/oracle-domain.out" 2>"$out/oracle-domain.err"
test ! -s "$out/oracle-domain.err"
for input in "$manifest" project/src/text_filters/suffix.txt;do
    hash=$(sha256sum "$input")
    if "$cc" check "${main[@]}" --extra unknown --report "$input" >discard 2>err;then exit 1;fi
    grep -Fq E501 err
    if "$cc" build "${main[@]}" -o "$input" >discard 2>err;then exit 1;fi
    grep -Fq E501 err
    test "$(sha256sum "$input")" = "$hash"
done
# These diagnostics precede discovery. Preserve existing package inputs
# and never accidentally create the missing input with the failure report.
mkdir -p deps/tone-1.dist-info deps/tone
printf 'Name: tone\nVersion: 1\n' >deps/tone-1.dist-info/METADATA
printf 'red\n' >deps/tone/value.txt
ln -s deps alias
protect() {
    local dest=$1 before=absent
    shift
    if [[ -e $dest ]];then before=$(sha256sum "$dest");fi
    if "$cc" check "$@" --report "$dest" >discard 2>err;then exit 1;fi
    grep -Fq E501 err
    if [[ $before == absent ]];then
        test ! -e "$dest"
    else
        test "$(sha256sum "$dest")" = "$before"
    fi
}
protect alias/tone-1.dist-info/METADATA missing.py --root deps --distribution Tone
protect deps/tone/value.txt --console-script missing --pyproject "$manifest" \
    --project-root absent --root alias --collect-data tone
protect deps/tone/value.txt deps/missing.py --resource color=tone/value.txt
protect absent.py absent.py
protect missing/manifest.toml -m absent --pyproject missing/manifest.toml
protect deps/tone/out.json launch/main.py --resource data=../alias/tone/out.json
protect alias/tone/new.json launch/main.py --root deps --collect-data tone
test ! -e missing
rc=0
"$cc" check missing.py --root deps --distribution Tone --report diagnostics/entry.json >discard 2>err || rc=$?
test "$rc" = 1
jq -e '.status=="failed" and .diagnostics[0].code=="E200"' diagnostics/entry.json >/dev/null
rc=0
"$cc" check --console-script missing --pyproject "$manifest" --project-root absent \
    --root alias --collect-data tone --report diagnostics/project.json >discard 2>err || rc=$?
test "$rc" = 1
jq -e '.status=="failed" and .diagnostics[0].code=="E214"' diagnostics/project.json >/dev/null
printf 'previous\n' >program
if "$cc" build "${main[@]}" --extra slug -o program >discard 2>err;then exit 1;fi
grep -Fq E213 err
test "$(cat program)" = previous
# Record the oracle without a compiler, built program, backend or installer.
scenario() {
    local name=$1 expect=$2 rc=0
    shift 2
    if [[ $id == oracle ]];then
        "$py" -ISB reference/run.py "$w/reference" "$w/project/src" "$wheels" "$@" \
            >"$out/oracle-$name.out" 2>"$out/oracle-$name.err" || rc=$?
    else
        timeout 45 env -i PATH=/nonexistent LANG=C.UTF-8 "${runner[@]}" ./filters "$@" \
            >"$out/$id-$name.out" 2>"$out/$id-$name.err" || rc=$?
        for stream in out err;do diff -u "$out/oracle-$name.$stream" "$out/$id-$name.$stream";done
    fi
    test "$rc" == "$expect"
    printf '%s\t%s\t%d\n' "$id" "$name" "$rc" >>"$out/results.tsv"
}
scenarios() {
    scenario version 0 --version
    scenario initials 0 initials A native command
    scenario shout 0 shout 你好 Straße
    scenario slug 0 slug 'Café & 工作'
    scenario missing 2 unknown abc
}
printf 'variant\tcase\texit\n' >"$out/results.tsv"
id=oracle
scenarios
for arch in ${PYAOT_ARCHES:-aarch64 x86_64};do
    runner=()
    if [[ $arch != "$(uname -m)" ]];then
        lib="/usr/$arch-linux-gnu/lib"
        ld=ld-linux-x86-64.so.2
        [[ $arch != aarch64 ]] || ld=ld-linux-aarch64.so.1
        runner=("$lib/$ld" --library-path "$lib")
    fi
    for mode in ${PYAOT_MODES:-generic optimized};do
        id=$arch-$mode
        args=(--target "$arch" --cache-dir "${PYAOT_CACHE_DIR:-$w/cache}" --jobs "${PYAOT_COMPILER_JOBS:-3}")
        if [[ $mode == optimized ]];then args+=(--release);fi
        "$cc" build "${main[@]}" "${slug[@]}" "${args[@]}" -o run/filters >"$out/$id.log" 2>&1
        "$cc" build "${inline[@]}" "${args[@]}" -o run/domain >"$out/$id-domain.log" 2>&1
        jq '{target,release,compiler_sha256,runtime_sha256,artifact,script_metadata,pyproject,dependency_check}' \
            run/domain.build.json >"$out/$id-domain.build.json"
        jq '{target,release,compiler_sha256,runtime_sha256,artifact,pyproject,console_script,entry_points,dependency_check,
            resources:[.resources[].name]}' run/filters.build.json >"$out/$id.build.json"
        if grep -aFq 'not-for-runtime' run/filters;then exit 1;fi
        mv project project.off
        mv ./*.whl domain.py groups.toml reference/
        cd run
        scenarios
        timeout 45 env -i PATH=/nonexistent LANG=C.UTF-8 "${runner[@]}" ./domain "${domains[@]}" \
            >"$out/$id-domain.out" 2>"$out/$id-domain.err"
        test ! -s "$out/$id-domain.err"
        diff -u "$out/oracle-domain.out" "$out/$id-domain.out"
        cd ..
        mv reference/*.whl reference/{domain.py,groups.toml} .
        mv project.off project
    done
done
echo 'PASS static projects, dependency selection, input protection and standalone console scripts'
