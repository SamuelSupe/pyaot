#!/usr/bin/env bash
# Ports are opt-in and pin the actual selected source, including in archives.
set -euo pipefail
cd "$(dirname "$0")"/..
cc=${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}
out=${1:-reports/adapter-inputs}
mkdir -p "$out"
out=$(realpath "$out")
w=$(mktemp -d)
trap 'rm -rf -- "$w"' EXIT
src=tests/ecosystem/optional
(cd "$src" && sha256sum --quiet -c ../optional.sha256)
mkdir -p "$w/shadow/attr"
cp "$src/attr/"{__init__,_make}.py "$w/shadow/attr/"
cp "$src/six.py" "$w/shadow/"
for path in six.py attr/_make.py; do
    printf '\n# modified\n' >>"$w/shadow/$path"
done
reject() {
    local id=$1 rc=0
    shift
    "$cc" check "$@" >"$out/$id.json" 2>"$out/$id.err" || rc=$?
    test "$rc" -eq 1
    jq -e '.status=="failed" and .diagnostics[0].code=="E207"' "$out/$id.json" >/dev/null
}
printf 'print("no dependencies")\n' >"$w/empty.py"
reject absent "$w/empty.py" --adapter attrs
for module in six attrs; do
    entry="$w/$module-test.py"
    echo "import $module" >"$entry"
    reject "$module-changed" "$entry" --root "$w/shadow" --root "$src" --adapter "$module"
    "$cc" check "$entry" --root "$src" --root "$w/shadow" --adapter "$module" \
        >"$out/$module-original.json"
done
(cd "$src" && zip -Xqr "$w/packages.zip" attr attrs six.py dateutil -x '*/__pycache__/*')
"$cc" check tests/ecosystem/port_combined.py --root "$w/packages.zip" \
    --adapter six --adapter attrs >"$out/combined.json"
jq -e '.defer_dynamic_code==false and .status=="lowered" and
    (.adapters|map(.name)|sort)==["attrs","six"] and
    all(.adapters[]; .source_sha256!=.adapted_sha256) and
    (.archives|length)==1' "$out/combined.json" >/dev/null
for module in six attrs; do
    jq -e --arg name "$module" --slurpfile orig "$out/$module-original.json" \
        '(.adapters[]|select(.name==$name))==$orig[0].adapters[0]' "$out/combined.json" >/dev/null
done
(cd "$src" && sha256sum --quiet -c ../optional.sha256)
wheels=tests/ecosystem/wheels
reject typing-absent "$w/empty.py" --adapter typing-extensions
reject pygments-absent "$w/empty.py" --adapter pygments

# A package can require several independent source pins. A modified second
# file must fail even when the other one is a valid input.
mkdir -p "$w/shadow/pygments"/{lexers,formatters}
cp "$wheels/pygments/__init__.py" "$w/shadow/pygments/"
for item in typing_extensions pygments.lexers pygments.formatters;do
    if [[ $item == typing_extensions ]];then
        path=typing_extensions.py
        option=typing-extensions
    else
        path=pygments/${item#*.}/__init__.py
        option=pygments
    fi
    printf 'import %s\n' "$item" >"$w/check.py"
    cp "$wheels/$path" "$w/shadow/$path"
    printf '\n# modified\n' >>"$w/shadow/$path"
    reject "$item-changed" "$w/check.py" --root "$w/shadow" --root "$wheels" --adapter "$option"
    cp "$wheels/$path" "$w/shadow/$path"
done
(cd "$wheels" && zip -Xqr "$w/ports.zip" typing_extensions.py pygments -x '*/__pycache__/*')
cat >"$w/port.py" <<'PY'
import typing_extensions
from pygments.lexers import load_lexer_from_file
from pygments.formatters import load_formatter_from_file
from pygments.util import ClassNotFound

for loader in (load_lexer_from_file, load_formatter_from_file):
    try:
        loader("uncompiled.py")
    except ClassNotFound as exc:
        print("entry point" in str(exc))
PY
# The unadapted graph should describe every call, including both Pygments
# modules. Recommendations must disappear for a modified source file.
rc=0
"$cc" check "$w/port.py" --root "$w/ports.zip" >"$out/blocked.json" 2>"$out/blocked.err" || rc=$?
test "$rc" = 1
jq -e '.status=="failed" and .dynamic_code.scan_complete and .dynamic_code.calls==4 and
    (.diagnostics | length)==4 and
    all(.diagnostics[]; .code=="E301" and .import_chain[-1]==.module) and
    (.diagnostics|map(.builtin)|sort)==["eval","eval","exec","exec"] and
    (.dynamic_code.adapter_candidates|map([.module,.sites])|sort)==
      [["pygments.formatters",1],["pygments.lexers",1],["typing_extensions",2]]' \
    "$out/blocked.json" >/dev/null
printf 'import typing_extensions\n' >"$w/check.py"
printf '\n# alternate version\n' >>"$w/shadow/typing_extensions.py"
rc=0
"$cc" check "$w/check.py" --root "$w/shadow" >"$out/unpinned.json" 2>"$out/unpinned.err" || rc=$?
test "$rc" = 1
jq -e '.status=="failed" and .dynamic_code.calls==2 and
     .dynamic_code.adapter_candidates==[]' "$out/unpinned.json" >/dev/null
args=(--adapter typing-extensions --adapter pygments)
"$cc" check "$w/port.py" --root "$wheels" "${args[@]}" >"$out/ports.json"
"$cc" check "$w/port.py" --root "$w/ports.zip" "${args[@]}" >"$out/ports-archive.json"
jq -e --slurpfile plain "$out/ports.json" '
    .status=="lowered" and .defer_dynamic_code==false and
    (.archives|length)==1 and
    (.adapters|map(.module)|sort)==["pygments.formatters","pygments.lexers","typing_extensions"] and
    all(.adapters[]; .source_sha256!=.adapted_sha256) and
    (.adapters|sort_by(.module))==($plain[0].adapters|sort_by(.module))
' "$out/ports-archive.json" >/dev/null

"$cc" build "$w/port.py" --root "$w/ports.zip" "${args[@]}" -o "$w/port" \
    --cache-dir "${PYAOT_CACHE_DIR:-$w/cache}" --jobs "${PYAOT_COMPILER_JOBS:-3}" >"$out/ports.log" 2>&1
cat >"$w/uncompiled.py" <<'PY'
open("executed", "w").close()
PY
(cd "$w"; timeout 30 ./port) >"$out/loaders.txt"
cmp "$out/loaders.txt" <(printf 'True\nTrue\n')
test ! -e "$w/executed"
echo "PASS pinned versions, search order, unused option, archive, loader boundaries and input integrity"
