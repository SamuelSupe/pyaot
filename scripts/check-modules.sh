#!/usr/bin/env bash
# Exercise linked module entry points without shipping sources or an interpreter.
set -euo pipefail
cd "$(dirname "$0")"/..
target=${CARGO_TARGET_DIR:-$PWD/target}
cc=$(realpath "${PYAOT:-$target/release/pyaot}")
out=${1:-reports/modules}
mkdir -p "$out"
out=$(realpath "$out")
w=$(mktemp -d)
trap 'rm -rf "$w"' EXIT
trap 'echo "entry regression at $LINENO ($BASH_COMMAND)" >&2' ERR
mkdir -p "$w/src/pkg" "$w/src/broken" "$w/src/ns" "$w/ext/ns" "$w/run" "$w/build"
cat >"$w/src/pkg/__init__.py" <<'PY'
import __main__, sys
if __main__.__name__ == '__main__':
    assert sys.argv[0] == '-m'
    assert __main__.__spec__ is None
started = True
PY
cat >"$w/src/pkg/common.py" <<'PY'
def value(x):
    return x * 2
PY
cat >"$w/src/pkg/cli.py" <<'PY'
"""linked module"""
import sys
from . import started
from .common import value

def worker(connection, n):
    connection.send((__name__, __package__, __spec__.name, value(n)))
    connection.close()

if __name__ == '__main__':
    import __main__, multiprocessing as mp
    assert __main__.__dict__ is globals()
    assert __doc__ == 'linked module' and started
    assert __spec__.parent == __package__ == 'pkg'
    assert __spec__.origin == __file__ == sys.argv[0]
    assert __file__.endswith('/pkg/cli.py') and __loader__ is __spec__.loader
    assert __spec__.name not in sys.modules
    assert sys.argv[1:] == ['42', 'abc']
    for method in ('spawn', 'forkserver'):
        ctx = mp.get_context(method)
        r, w = ctx.Pipe(False)
        p = ctx.Process(target=worker, args=(w, int(sys.argv[1])))
        p.start()
        w.close()
        assert r.poll(20)
        print(method, *r.recv())
        r.close()
        p.join(20)
        assert p.exitcode == 0
        p.close()
PY
cat >"$w/src/pkg/__main__.py" <<'PY'
from .common import value
import __main__, sys, multiprocessing as mp
assert __name__ == '__main__'
assert __spec__.name == 'pkg.__main__'
assert __main__.__dict__ is globals()
assert __file__ == sys.argv[0] and __file__.endswith('/pkg/__main__.py')
with mp.get_context('spawn').Pool(1) as pool:
    print(__package__, __spec__.name, pool.map(value, [1, 2, 3]))
PY
echo 'constant = 39' >"$w/src/ns/base.py"
echo 'v = 3' >"$w/src/extra.py"
cat >"$w/ext/ns/launch.py" <<'PY'
import sys
from .base import constant
print(__name__, __spec__.name, __package__, constant + __import__(sys.argv[1]).v)
PY
echo 'import sys; print(__name__, __spec__.name, repr(__package__), sys.argv[1:])' >"$w/src/standalone.py"
touch "$w/src/broken/__init__.py"
(cd "$w/ext"; zip -q ../src/other.zip ns/launch.py)
(cd "$w/src"; zip -qr package.zip pkg)
cd "$w/src"
mkdir -p project/worker
cat >project/__main__.py <<'PY'
import multiprocessing as mp
import os
import sys
from importlib.resources import files
from worker import square
assert __name__ == '__main__' and __spec__.name == '__main__'
assert __package__ == '' and __spec__.parent == ''
assert __spec__.origin == __file__ and __file__.endswith('/__main__.py')
assert os.path.samefile(sys.argv[0], sys.executable)
assert sys.argv[1:] == ['8']
print(files('worker').joinpath('words.txt').read_text().strip())
for method in ('spawn', 'forkserver'):
    with mp.get_context(method).Pool(1) as pool:
        print(method, pool.apply(square, (int(sys.argv[1]),)))
PY
printf 'def square(n):\n    return n * n\n' >project/worker/__init__.py
printf 'native application ✓\n' >project/worker/words.txt
echo 'raise AssertionError("unselected initializer")' >project/unused.py
(cd project; zip -qr ../project.zip .)
# A zipapp may start with a shebang. Never execute that interpreter.
{ printf '#!/no/python/needed\n'; cat project.zip; } >cohort.pyz
for app in broken package.zip; do
    if "$cc" check "$app" >"$out/no-entry-$app.json" 2>"$w/stderr"; then exit 1; fi
    jq -e '.diagnostics[0].code=="E208"' "$out/no-entry-$app.json" >/dev/null
done
if "$cc" check cohort.pyz --report cohort.pyz >"$w/stdout" 2>"$out/pyz-overwrite.log"; then exit 1; fi
grep -q E501 "$out/pyz-overwrite.log"
"$cc" check cohort.pyz >"$out/zipapp.json"
jq -e '.entry_module=="__main__" and .archives[0].root==0
    and any(.resources[]; .name=="worker/words.txt")
    and all(.sources[]; .module!="unused")' "$out/zipapp.json" >/dev/null
reject() {
    local id=$1 name=$2
    if "$cc" check -m "$name" --report "$out/$id.json" >"$w/stdout" 2>"$out/$id.log"; then exit 1; fi
    jq -e '.diagnostics[0].code=="E208"' "$out/$id.json" >/dev/null
}
reject missing nosuchmodule
reject missing_child broken
reject native sys
reject invalid ../unsafe
reject main __main__
if "$cc" check standalone.py -m pkg >"$w/stdout" 2>"$out/conflict.log"; then exit 1; fi
if "$cc" check -m pkg --report pkg/common.py >"$w/stdout" 2>"$out/overwrite.log"; then exit 1; fi
grep -q E501 "$out/overwrite.log"
"$cc" check -m ns.launch --root other.zip --include extra --report "$out/check.json" >"$w/stdout"
jq -e '.entry_module=="ns.launch" and any(.sources[]; .module=="ns" and .roots==[0,1])
    and any(.imports[]; .kind=="entry" and .target=="ns.launch")
    and any(.sources[]; .module=="extra") and all(.sources[]; .module!="__main__")' "$out/check.json" >/dev/null
cat >"$out/expected" <<'EOF'
spawn __mp_main__ pkg pkg.cli 84
forkserver __mp_main__ pkg pkg.cli 84
pkg pkg.__main__ [2, 4, 6]
__main__ ns.launch ns 42
__main__ standalone '' ['ok']
native application ✓
spawn 64
forkserver 64
native application ✓
spawn 64
forkserver 64
EOF
printf 'target\tmode\tmodule\tpackage\tnamespace\ttop_level\tdirectory\tzipapp\n' >"$out/results.tsv"
for arch in ${PYAOT_ARCHES:-aarch64 x86_64}; do
    runner=()
    if [[ "$arch" != "$(uname -m)" ]]; then
        lib="/usr/$arch-linux-gnu/lib"
        case "$arch" in
            aarch64) ld=ld-linux-aarch64.so.1 ;;
            x86_64) ld=ld-linux-x86-64.so.2 ;;
            *) exit 2 ;;
        esac
        runner=("$lib/$ld" --library-path "$lib")
    fi
    for mode in ${PYAOT_MODES:-generic optimized}; do
        args=(--target "$arch" --cache-dir "${PYAOT_CACHE_DIR:-$w/cache}" --jobs "${PYAOT_COMPILER_JOBS:-4}")
        if [[ "$mode" == optimized ]]; then args+=(--release); fi
        id="$arch-$mode"
        cd "$w/src"
        "$cc" build -m pkg.cli "${args[@]}" -o "$w/run/cli" >"$out/$id-cli.log" 2>&1
        "$cc" build -m ns.launch --root other.zip --include extra "${args[@]}" -o "$w/run/ns" >"$out/$id-ns.log" 2>&1
        "$cc" build --module standalone "${args[@]}" >"$out/$id-top.log" 2>&1
        mv standalone.bin "$w/run/top"
        "$cc" build project --resource worker/words.txt "${args[@]}" >"$out/$id-directory.log" 2>&1
        mv project.bin "$w/run/directory"
        "$cc" build cohort.pyz "${args[@]}" >"$out/$id-zipapp.log" 2>&1
        mv cohort "$w/run/zipapp"
        cd "$w/build"
        "$cc" build -m pkg --root ../src/package.zip "${args[@]}" -o "$w/run/package" >"$out/$id-package.log" 2>&1
        cp "$w/run/package.build.json" "$out/$id-package.json"
        cd "$w/run"
        mv ../src ../hidden
        {
            timeout 60 env -i PATH=/nonexistent "${runner[@]}" ./cli 42 abc
            timeout 60 env -i PATH=/nonexistent "${runner[@]}" ./package
            env -i PATH=/nonexistent "${runner[@]}" ./ns extra
            env -i PATH=/nonexistent "${runner[@]}" ./top ok
            timeout 60 env -i PATH=/nonexistent "${runner[@]}" ./directory 8
            timeout 60 env -i PATH=/nonexistent "${runner[@]}" ./zipapp 8
        } >"$out/$id.stdout" 2>"$out/$id.stderr"
        mv ../hidden ../src
        diff -u "$out/expected" "$out/$id.stdout"
        test ! -s "$out/$id.stderr"
        printf '%s\t%s\tpass\tpass\tpass\tpass\tpass\tpass\n' "$arch" "$mode" >>"$out/results.tsv"
    done
done
cat "$out/results.tsv"
