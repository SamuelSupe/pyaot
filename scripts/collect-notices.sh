#!/usr/bin/env bash
# Collect the actual dependency notices from the locked, offline source tree.
# The output is independent of the local registry path and username.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")"/..
out=${1:?specify a fresh notices directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
trap 'echo "notices failed at $LINENO ($BASH_COMMAND)" >&2' ERR
mkdir "$out"/{cargo,native,rust,python}
cp Cargo.lock "$out"
cargo metadata --locked --offline --format-version 1 >"$scratch/dependencies.json"
for arch in aarch64 x86_64;do
    cargo tree --locked --offline --workspace --target "$arch-unknown-linux-gnu" \
        --prefix none --edges normal,build --format '{p}' | \
        awk '$2 ~ /^v/ && $1 !~ /^pyaot($|-)/ {print $1 "-" substr($2,2)}' |sort -u >"$scratch/$arch"
done
awk -F'"' '/^name = /{name=$2}/^version = /{version=$2}/^checksum = /{print name "-" version "\t" $2}' Cargo.lock >"$scratch/checksums"
declare -A checksum
while IFS=$'\t' read -r id digest;do checksum[$id]=$digest;done <"$scratch/checksums"
(cd docs/upstream && awk 'NR>1{print $2"  "$1}' SOURCES.tsv|sha256sum --quiet -c -)
cp docs/upstream/SOURCES.tsv "$out/cargo/upstream.tsv"
printf 'crate\tversion\tlicense\tchecksum\taarch64\tx86_64\trepository\tnotices\n' >"$out/cargo.tsv"
shopt -s nullglob
count=0
while IFS=$'\t' read -r name version manifest license repo;do
    id="$name-$version"
    source=${manifest%/*}
    dest="$out/cargo/$id"
    mkdir "$dest"
    digest=${checksum[$id]}
    for file in "$source"/{LICENSE*,LICENCE*,COPYING*,License*,license*,UNLICENSE*,NOTICE*,AUTHORS};do
        if test -f "$file";then cp "$file" "$dest";fi
    done
    case "$name" in
        ruff_python_ast|ruff_python_parser|ruff_python_trivia|ruff_source_file|ruff_text_size)
            notice=ruff.LICENSE;;
        blake2b_simd|blake2s_simd)
            notice=blake2_simd.LICENSE;;
        *) notice=;;
    esac
    if [[ -n $notice ]];then
        commit=$(jq -er '.git.sha1' "$source/.cargo_vcs_info.json")
        grep -Fqx "$repo/$commit/LICENSE" <(awk -v file="$notice" '$1==file{print $3}' docs/upstream/SOURCES.tsv |
            sed 's@^https://raw.githubusercontent.com/@https://github.com/@')
        cp "docs/upstream/$notice" "$dest/LICENSE"
    fi
    case "$name" in
        version-ranges)
            mkdir "$dest/source"
            cp -R "$source"/{Cargo.toml,Cargo.toml.orig,README.md,LICENSE,src} "$dest/source/";;
        openssl-src) cp "$source/openssl/LICENSE.txt" "$out/native/OpenSSL.txt";;
        libsqlite3-sys)
            sed -n '1,45p' "$source/sqlite3/sqlite3.c" >"$out/native/SQLite.txt"
            grep -q 'disclaims copyright' "$out/native/SQLite.txt";;
        liblzma-sys) mkdir "$out/native/xz";cp "$source"/xz/{AUTHORS,COPYING*} "$out/native/xz";;
        zstd-sys) mkdir "$out/native/zstd";cp "$source"/zstd/{LICENSE,COPYING} "$out/native/zstd";;
    esac
    files=("$dest"/*)
    if (( ${#files[@]} == 0 ));then echo "missing license for $id" >&2;exit 1;fi
    archs=()
    for arch in aarch64 x86_64;do
        if grep -Fxq "$id" "$scratch/$arch";then archs+=(yes);else archs+=(no);fi
    done
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$name" "$version" "$license" "$digest" "${archs[@]}" "$repo" "cargo/$id/" >>"$out/cargo.tsv"
    ((count+=1))
done < <(jq -r '.packages|sort_by(.name,.version)[]|select(.source!=null)|
                [.name,.version,.manifest_path,.license,.repository]|@tsv' "$scratch/dependencies.json")
test "$count" -eq "${#checksum[@]}"
rustdocs="$(rustc --print sysroot)/share/doc/rust"
cp -r "$rustdocs"/{COPYRIGHT-library.html,licenses} "$out/rust"
rustc -Vv >"$out/rust/version.txt"
cp runtime/vendor/expat/COPYING "$out/native/Expat.txt"
cp unicode/data/LICENSE.txt "$out/native/Unicode.txt"
cp compiler/stdlib/python315/LICENSE.txt "$out/python/PSF.txt"
cp compiler/stdlib/python315/SHA256SUMS "$out/python/stdlib.sha256"
cp tests/ecosystem/optional/attrs-25.4.0.dist-info/licenses/LICENSE "$out/python/attrs.txt"
cp tests/ecosystem/optional/six-1.17.0.dist-info/LICENSE "$out/python/six.txt"
cp tests/ecosystem/wheels/typing_extensions-4.15.0.dist-info/licenses/LICENSE "$out/python/typing_extensions.txt"
cp tests/ecosystem/wheels/pygments-2.19.2.dist-info/licenses/LICENSE "$out/python/pygments.txt"
cp docs/THIRD_PARTY.md "$out/README.md"
(cd "$out";find . -type f ! -path ./SHA256SUMS -print0|sort -z|xargs -0 sha256sum >SHA256SUMS;sha256sum --quiet -c SHA256SUMS)
printf 'Collected %s locked crates in %s\n' "$count" "$out"
