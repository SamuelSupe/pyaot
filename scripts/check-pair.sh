#!/usr/bin/env bash
# Run a server and a client in separate processes with no external endpoint.
set -euo pipefail
cd "$(dirname "$0")"/..
arch=${PYAOT_ARCH:-$(uname -m)}
mode=${PYAOT_MODE:-generic}
suite=$1
shift
case $suite in
    https) backend=${PYAOT_HTTPS_BACKEND:-native} ;;
    protocols) backend=${PYAOT_PROTOCOLS_BACKEND:-native} ;;
    *) exit 2 ;;
esac
out=${1:-reports/$suite/$arch-$mode}
mkdir -p "$out"
out=$(cd "$out" && pwd)
stage=$(mktemp -d)
server_pid=
cleanup() {
    if [[ -n $server_pid ]];then
        kill "$server_pid" 2>/dev/null || true
        wait "$server_pid" 2>/dev/null || true
    fi
    rm -rf -- "$stage"
}
trap cleanup EXIT
trap 'exit 130' INT TERM
extra_env=()
if [[ $suite == https ]];then
    (cd tests/cases/certdata && sha256sum -c --quiet SHA256SUMS)
    (cd tests/ecosystem/wheels && sha256sum -c --quiet ../wheels.sha256)
    cp -R tests/cases/certdata "$stage/"
fi
if [[ $backend == oracle ]];then
    : "${ORACLE_PYTHON:?set a CPython 3.15.3 reference executable}"
    "$ORACLE_PYTHON" -B -I -S -c 'import sys; assert sys.version_info[:3] == (3,15,3)'
    server=("$ORACLE_PYTHON" -B -S "$PWD/tests/$suite/server.py")
    client=("$ORACLE_PYTHON" -B -S "$PWD/tests/$suite/client.py")
    if [[ $suite == https ]];then extra_env=("PYTHONPATH=$PWD/tests/ecosystem/wheels");fi
else
    [[ $backend == native ]]
    compiler=${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}
    runner=()
    if [[ $arch != "$(uname -m)" ]];then
        case $arch in
            x86_64) loader=ld-linux-x86-64.so.2 ;;
            aarch64) loader=ld-linux-aarch64.so.1 ;;
            *) exit 2;;
        esac
        lib=/usr/$arch-linux-gnu/lib
        runner=("$lib/$loader" --library-path "$lib")
    fi
    args=(--target "$arch" --jobs "${PYAOT_COMPILER_JOBS:-4}" --cache-dir "${PYAOT_CACHE_DIR:-$stage/objects}")
    if [[ $mode == optimized ]];then args+=(--release);else [[ $mode == generic ]];fi
    for name in server client;do
        options=()
        if [[ $suite == https && $name == client ]];then
            options+=(--root tests/ecosystem/wheels --include charset_normalizer --include anyio._backends._asyncio
                --defer-dynamic-code --resource certifi/cacert.pem=../ecosystem/wheels/certifi/cacert.pem)
        fi
        "$compiler" build "tests/$suite/$name.py" "${args[@]}" "${options[@]}" -o "$stage/$name" >"$out/$name.build.log" 2>&1 || { tail -8 "$out/$name.build.log";exit 1; }
        "$compiler" inspect "$stage/$name" --manifest "$stage/$name.build.json" >"$out/$name.inspect.json"
    done
    server=("${runner[@]}" "$stage/server")
    client=("${runner[@]}" "$stage/client")
fi
cd "$stage"
# Prevent ambient proxies or local package installations from affecting results.
envargs=(env -i PATH=/nonexistent LANG=C.UTF-8 NO_PROXY='*' HOME="$stage" "${extra_env[@]}")
timeout -k 3 130 "${envargs[@]}" "${server[@]}" >"$out/server.port" 2>"$out/server.err" &
server_pid=$!
for ((i=0; i<400; i++));do
    if [[ -s $out/server.port ]] || ! kill -0 "$server_pid" 2>/dev/null;then break;fi
    sleep .05
done
port=$(head -n1 "$out/server.port")
[[ $port =~ ^[0-9]+(\ [0-9]+)*$ ]] || { tail -12 "$out/server.err";exit 1; }
read -r -a ports <<<"$port"
timeout -k 3 95 "${envargs[@]}" "${client[@]}" "${ports[@]}" >"$out/client.out" 2>"$out/client.err" || {
    cat "$out/client.out"; tail -22 "$out/client.err"; tail -12 "$out/server.err";exit 1;
}
wait "$server_pid" || { tail -18 "$out/server.err";exit 1; }
server_pid=
cat "$out/client.out"
if [[ $backend == native ]];then cmp "$OLDPWD/tests/$suite/expected.txt" "$out/client.out";fi
test ! -s "$out/server.err"
test ! -s "$out/client.err"
