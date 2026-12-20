#!/usr/bin/env bash
# Build relocatable Linux kits from an offline audit-build.sh trial. Each
# compiler ships with BOTH target archives and the same compatibility matrix.
set -euo pipefail
export LC_ALL=C
umask 022
cd "$(dirname "$0")"/..
trial=$(realpath "${1:?clean trial}")
notices=$(realpath "${2:?collect-notices.sh output}")
matrix=$(realpath "${3:?summarize-matrix.sh output}")
out=${4:?fresh output directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
(cd "$trial/build" && sha256sum --quiet -c products.sha256)
(cd "$notices" && sha256sum --quiet -c SHA256SUMS)
cmp "$trial/src/Cargo.lock" "$notices/Cargo.lock"
jq -e '(.combinations | map(.target+"-"+.mode) | sort) ==
       ["aarch64-generic","aarch64-optimized","x86_64-generic","x86_64-optimized"] and
       all(.combinations[]; (.suites|length)==9 and .passed>0 and .passed+.restricted==.total)' \
       "$matrix" >/dev/null
arm=$trial/build/target/release
x86=$trial/build/target/x86_64-unknown-linux-gnu/release
"$arm/pyaot" modules >"$stage/modules.json"
version=$(jq -er '.compiler' "$stage/modules.json")
abi=$(jq -er '.abi' "$stage/modules.json")
jq -r '.source_modules[]|.sha256+"  "+.path' "$stage/modules.json" >"$stage/stdlib.sha256"
(cd "$trial/src/compiler/stdlib" && sha256sum --quiet -c "$stage/stdlib.sha256")
seal_archive() {
    local name=$1 dest=$2
    (cd "$stage/$name"
     test -z "$(find . -type l -print -quit)"
     find . -type f ! -path ./SHA256SUMS -print0 |sort -z|xargs -0 sha256sum >SHA256SUMS
     sha256sum --quiet -c SHA256SUMS)
    tar --format=gnu --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
        --mode='u=rwX,go=rX' -C "$stage" -cf - "$name" |xz -T2 -4 >"$dest/$name.tar.xz"
}
mkdir "$out/demos"
for arch in aarch64 x86_64;do
    name="pyaot-$version-abi$abi-$arch-linux-gnu"
    kit=$stage/$name
    mkdir -p "$kit"/{bin,lib/{aarch64,x86_64}-unknown-linux-gnu,compatibility}
    host=$arm
    if [[ $arch == x86_64 ]];then host=$x86;fi
    install -m 0755 "$host/pyaot" "$kit/bin/"
    install -m 0644 "$arm/libpyaot_runtime.a" "$kit/lib/aarch64-unknown-linux-gnu/"
    install -m 0644 "$x86/libpyaot_runtime.a" "$kit/lib/x86_64-unknown-linux-gnu/"
    cp -R "$trial/fixtures/examples" "$kit/examples"
    cp -R "$notices" "$kit/notices"
    cp docs/KIT.md "$kit/README.md"
    cp docs/MIGRATION.md "$kit/"
    cp "$stage/modules.json" "$kit/compatibility/"
    cp "$matrix" "$kit/compatibility/matrix.json"
    cp docs/support.json "$kit/compatibility/"
    jq -e --argjson abi "$abi" '.abi==$abi' "$kit/compatibility/support.json" >/dev/null
    seal_archive "$name" "$out"
    # These executable examples are the actual optimized audit products. The
    # manifest selects deterministic fields, leaving timing in the raw report.
    name="pyaot-demos-$version-abi$abi-$arch-linux-gnu"
    demos=$stage/$name
    mkdir -p "$demos"/{bin,data}
    cp -R "$notices" "$demos/notices"
    cp docs/DEMOS.md "$demos/README.md"
    cp "$trial/fixtures/examples/validate/"{example.json,hello.txt} "$demos/data/"
    jq -je '.cases[] | select(.id=="log_summary") | .runs[2].stdin' \
        "$trial/fixtures/tests/demos.json" >"$demos/data/requests.jsonl"
    for program in integers dispatch log_summary validate backends;do
        exe="$trial/build/artifacts/$arch-optimized/$program"
        install -m 0755 "$exe" "$demos/bin/$program"
        digest=$(sha256sum "$exe"|cut -d' ' -f1)
        jq -ce --arg arch "$arch" --arg name "$program" --arg digest "$digest" '
            if .release and .status=="built" and .artifact.arch==$arch and
               .artifact.sha256==$digest and .artifact.problems==[] and
               .artifact.python_link_detected==false
            then {name:$name,compiler,abi,compiler_sha256,runtime_sha256,target,release,
                  artifact:(.artifact|{sha256,bytes,interpreter,needed})}
            else error("invalid demo: "+$name) end' "$exe.build.json"
    done >"$stage/$arch.programs"
    jq -s '{build_host:"aarch64-unknown-linux-gnu",programs:.}' "$stage/$arch.programs" >"$demos/programs.json"
    seal_archive "$name" "$out/demos"
done
(cd "$out";sha256sum ./*.tar.xz demos/*.tar.xz >SHA256SUMS;sha256sum -c SHA256SUMS)
