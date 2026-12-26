#!/usr/bin/env bash
# Build with a shipped compiler, local wheels and native tools only. Then run
# the copied application in a second namespace without the kit or the inputs.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")"/..
dist=$(realpath "${1:?directory from assemble-kits.sh}")
trial=$(realpath "${2:?completed audit-build.sh and audit-run.sh trial}")
out=${3:?fresh output directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
trap 'echo "Offline kit check failed on line $LINENO" >&2' ERR
[[ $(uname -m) == aarch64 ]]
(cd "$dist" && sha256sum --quiet -c SHA256SUMS)
tar -xf "$dist"/pyaot-[0-9]*-aarch64-linux-gnu.tar.xz -C "$work"
kit=$(realpath "$work"/pyaot-*)
(cd "$kit" && sha256sum --quiet -c SHA256SUMS)
sha256sum scripts/check-offline-kit.sh tests/ecosystem/archives/*.whl >"$out/inputs.sha256"
awk '/^cat > square[.]py <</ {copy=1; next} copy && $0=="PY" {exit} copy' README.md >"$out/square.py"
test -s "$out/square.py"
cat >"$out/build.sh" <<'SH'
set -euo pipefail
for tool in python python3 pypy pip cargo rustc;do
    if command -v "$tool";then exit 1;fi
done
cc=/src/bin/pyaot
"$cc" doctor --run >doctor.json
for arch in aarch64 x86_64;do
    "$cc" build square.py --release --target "$arch" --jobs 2 -o "$arch-square"
    "$cc" build --console-script slugify --require 'python-slugify~=8.0' \
        --wheelhouse /fixtures --target "$arch" --jobs 2 -o "$arch-slugify"
    for name in "$arch-square" "$arch-slugify";do
        "$cc" inspect "$name" --manifest "$name.build.json" >"$name.inspect.json"
    done
done
SH
mkdir "$work/build"
cp "$out"/{square.py,build.sh} "$work/build"
sandbox=(bwrap --unshare-all --die-with-parent --new-session --clearenv)
# Preserve the LLD executable and its shared libraries in the audit image.
"${sandbox[@]}" --ro-bind "$trial/../root" / --dev /dev --proc /proc --tmpfs /tmp \
    --tmpfs /opt/rust/bin --tmpfs /vendor \
    --tmpfs /opt/rust/lib/rustlib/aarch64-unknown-linux-gnu/lib \
    --tmpfs /opt/rust/lib/rustlib/x86_64-unknown-linux-gnu/lib \
    --ro-bind "$kit" /src --ro-bind "$PWD/tests/ecosystem/archives" /fixtures \
    --bind "$work/build" /build --setenv PATH /usr/bin:/bin --setenv LC_ALL C \
    --chdir /build /bin/bash build.sh >"$out/build.log" 2>&1
digest() { sha256sum "$1" |cut -d' ' -f1; }
compiler=$(digest "$kit/bin/pyaot")
cp "$work/build/doctor.json" "$out/"
jq -e --arg cc "$compiler" '.status=="ready" and .executed and .compiler_sha256==$cc' "$out/doctor.json" >/dev/null
printf 'arch\tprogram\tinput\tcompiler_sha256\truntime_sha256\telf_sha256\n' >"$out/results.tsv"
for arch in aarch64 x86_64;do
    runtime=$(digest "$kit/lib/$arch-unknown-linux-gnu/libpyaot_runtime.a")
    root="$work/$arch"
    mkdir -p "$root"/{proc,dev,tmp}
    cp -R "$trial/isolated/$arch-optimized/root"/{lib,lib64} "$root/"
    for program in square slugify;do
        name=$arch-$program
        cp "$work/build/$name" "$root/app"
        sha=$(digest "$root/app")
        jq -e --arg cc "$compiler" --arg lib "$runtime" --arg sha "$sha" --arg arch "$arch" '
            select(.elf.arch==$arch and .elf.sha256==$sha and .elf.problems==[] and
                .elf.python_link_detected==false and .build.compiler_sha256==$cc and
                .build.runtime_sha256==$lib and .build.artifact.sha256==$sha) |
            {elf:(.elf|{arch,sha256,python_link_detected,needed,interpreter}),
             build:(.build|{compiler_sha256,runtime_sha256,release,archives})}
        ' "$work/build/$name.inspect.json" >"$out/$name.json"
        if [[ $program == square ]];then
            args=(7 4294967296)
            expected=(50 18446744073709551617)
        else
            args=('Café & 工作')
            expected=('cafe-gong-zuo')
            jq -e '(.build.archives|map(.distribution.name)|sort)==["python-slugify","text-unidecode"]' \
                "$out/$name.json" >/dev/null
        fi
        for i in "${!args[@]}";do
            timeout 30 "${sandbox[@]}" --ro-bind "$root" / --dev /dev --proc /proc --tmpfs /tmp \
                --chdir / /app "${args[i]}" >"$out/$name-$i.out" 2>"$out/$name-$i.err"
            test ! -s "$out/$name-$i.err"
            printf '%s\n' "${expected[i]}" |cmp - "$out/$name-$i.out"
            test "$(digest "$root/app")" = "$sha"
            printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$arch" "$program" "${args[i]}" \
                "$compiler" "$runtime" "$sha" >>"$out/results.tsv"
        done
    done
done
echo "Relocated offline compiler and six standalone runs passed"
