#!/usr/bin/env bash
# Build directly from an upstream wheel and compressed package roots. Only the
# resulting ELF survives in the application's directory. This uses no Python.
set -euo pipefail
cd "$(dirname "$0")"/..
target=${CARGO_TARGET_DIR:-$PWD/target}
cc=${PYAOT:-$target/release/pyaot}
out=${1:-reports/archives}
mkdir -p "$out"
out=$(realpath "$out")
w=$(mktemp -d)
trap 'rm -rf "$w"' EXIT
trap 'echo "archive regression at $LINENO ($BASH_COMMAND)" >&2' ERR
mkdir -p "$w/src/values/data" "$w/src/shared" "$w/other/shared" "$w/app"
whl=example-21.12-py3-none-any.whl
cp "tests/psf/test/test_importlib/metadata/data/$whl" "$w/"
cat >"$w/src/values/__init__.py" <<'PY'
from .reader import fetch
PY
cat >"$w/src/values/reader.py" <<'PY'
from importlib.resources import files
def fetch():
    return files('values').joinpath('data/label.txt').read_text().rstrip()
PY
printf 'archive data ✓\n' >"$w/src/values/data/label.txt"
printf 'raise AssertionError("unselected module was imported")\n' >"$w/src/values/unused.py"
echo 'a = 19' >"$w/src/shared/one.py"
echo 'b = 23' >"$w/other/shared/two.py"
cat >"$w/main.py" <<'PY'
from importlib import metadata
from shared.one import a
from shared.two import b
import sys
import values
entry, = metadata.entry_points(group='console_scripts', name='Example')
assert 'example' not in sys.modules
print(entry.load()(), metadata.version('example'))
print(entry.load()())
print(values.fetch(), a + b)
PY
(cd "$w/src"; zip -q -9 -r ../values.zip values shared)
(cd "$w/other"; zip -q -0 ../other.zip shared/two.py)
roots=(--root "$w/$whl" --root "$w/values.zip" --root "$w/other.zip"
       --entry-point console_scripts=Example)
"$cc" check "$w/main.py" "${roots[@]}" --report "$out/check.json" >"$w/stdout"
jq -e '(.archives|length)==3 and .archives[0].kind=="wheel" and
    any(.entry_points[]; .group=="console_scripts" and .name=="Example" and .module=="example") and
    any(.imports[]; .kind=="entry-point" and .target=="example" and .lazy) and
    any(.sources[]; .module=="shared" and .roots==[2,3]) and
    (all(.resources[]; (.name | endswith(".py") | not))) and
    any(.resources[]; .name=="values/data/label.txt") and
    (all(.sources[]; .module!="values.unused"))' "$out/check.json" >/dev/null
test "$(sha256sum "$w/$whl" | cut -d' ' -f1)" = "$(jq -r '.archives[0].sha256' "$out/check.json")"
if "$cc" check "$w/main.py" "${roots[@]}" --report "$w/$whl" 2>"$out/overwrite.log"; then exit 1; fi
grep -q E501 "$out/overwrite.log"
reject() {
    local id=$1 code=$2
    shift 2
    if "$cc" check "$w/main.py" "$@" --report "$out/$id.json" >"$w/stdout" 2>"$w/stderr";then exit 1;fi
    jq -e --arg code "$code" '.diagnostics[0].code==$code' "$out/$id.json" >/dev/null
}
ln -s reader.py "$w/src/values/link.py"
(cd "$w/src"; zip -yq ../link.zip values/link.py)
reject link E206 --root "$w/link.zip"
(cd "$w/src"; zip -q ../escape.zip ../main.py)
reject escape E206 --root "$w/escape.zip"
echo bad >"$w/broken.zip"
reject broken E206 --root "$w/broken.zip"
cp "$w/values.zip" "$w/fake.whl"
reject metadata E206 --root "$w/fake.whl"
touch "$w/src/embedded.cpython-315-aarch64-linux-gnu.so"
(cd "$w/src"; zip -q ../native.zip embedded.*.so)
reject native E302 --root "$w/native.zip" --include embedded
reject duplicate E205 "${roots[@]}" --resource "values/data/label.txt=$w/src/values/data/label.txt"
reject missing_plugin E211 "${roots[@]}" --entry-point console_scripts=missing
printf 'example 21.12\nexample\narchive data ✓ 42\n' >"$w/expected"
printf 'arch\tmode\tsha256\n' >"$out/passed.tsv"
for arch in ${PYAOT_ARCHES:-aarch64 x86_64}; do
    runner=()
    if test "$arch" != "$(uname -m)";then
        lib="/usr/$arch-linux-gnu/lib"
        case "$arch" in
            aarch64) ld=ld-linux-aarch64.so.1;;
            x86_64) ld=ld-linux-x86-64.so.2;;
            *) exit 2;;
        esac
        runner=("$lib/$ld" --library-path "$lib")
    fi
    for mode in ${PYAOT_MODES:-generic optimized};do
        opts=()
        if test "$mode" = optimized; then opts+=(--release);fi
        id="$arch-$mode"
        "$cc" build "$w/main.py" "${roots[@]}" --target "$arch" "${opts[@]}" --jobs 4 \
            --cache-dir "${PYAOT_CACHE:-$w/cache}" -o "$w/app/linked" >"$out/$id.log" 2>&1
        cp "$w/app/linked.build.json" "$out/$id.json"
        for item in "$w"/*.{whl,zip,py};do mv "$item" "$item.hidden";done
        (cd "$w/app"; env -i PATH=/nonexistent "${runner[@]}" ./linked) >"$out/$id.stdout" 2>"$out/$id.stderr"
        cmp "$w/expected" "$out/$id.stdout"
        test ! -s "$out/$id.stderr"
        for item in "$w"/*.hidden;do mv "$item" "${item%.hidden}";done
        printf '%s\t%s\t%s\n' "$arch" "$mode" "$(sha256sum "$w/app/linked"|cut -d' ' -f1)" >>"$out/passed.tsv"
    done
done
cat "$out/passed.tsv"
