#!/usr/bin/env bash
# Prepare a minimal Ubuntu/arm64 sysroot from local, preinstalled tools. There
# is no package manager, Python binary or general-purpose host mount in it.
set -euo pipefail
cd "$(dirname "$0")"/..
test "$(uname -m)" = aarch64 || { echo "this audit fixture expects an arm64 Linux host"; exit 2; }
work=${1:?supply a fresh, absolute scratch directory}
test "${work#/}" != "$work"
mkdir -p "$work"
work=$(realpath "$work")
root="$work/root"
mkdir "$root"
mkdir -p "$root"/{dev,proc,tmp,src,build,fixtures,opt/rust/{bin,lib/rustlib},usr/{bin,lib/aarch64-linux-gnu}}
ln -s usr/lib "$root/lib"
ln -s usr/bin "$root/bin"
rust=$(rustc --print sysroot)
triple=aarch64-unknown-linux-gnu
cp -a "$rust"/bin/{cargo,rustc,rustdoc} "$root/opt/rust/bin/"
cp -a "$rust"/lib/*.so* "$root/opt/rust/lib/"
for arch in aarch64 x86_64; do
    src="$rust/lib/rustlib/$arch-unknown-linux-gnu"
    mkdir -p "$root/opt/rust/lib/rustlib/$arch-unknown-linux-gnu"
    cp -a "$src/lib" "$root/opt/rust/lib/rustlib/$arch-unknown-linux-gnu/"
done
llddir="opt/rust/lib/rustlib/$triple/bin"
mkdir -p "$root/$llddir/gcc-ld"
cp "$rust/lib/rustlib/$triple/bin/rust-lld" "$root/$llddir/"
cp "$rust/lib/rustlib/$triple/bin/gcc-ld/ld.lld" "$root/$llddir/gcc-ld/"
# Resolve dynamic dependencies of these specific trusted tool binaries only.
declare -A copied
deps() {
    while read -r lib;do
        case "$lib" in "$rust"/*) continue;; esac
        name=$(basename "$lib")
        if [[ -n "${copied[$name]:-}" ]];then continue;fi
        cp -L "$lib" "$root/usr/lib/aarch64-linux-gnu/$name"
        copied[$name]=1
    done < <(ldd "$1" | awk '/=> \//{print $3} /^\s*\// {print $1}')
}
for tool in "$rust"/bin/{cargo,rustc,rustdoc} "$root/$llddir/"{rust-lld,gcc-ld/ld.lld};do deps "$tool";done
for tool in bash sh cat ls head sort find xargs grep awk sed wc mkdir cp chmod ln sha256sum tee env tar date sleep \
            readelf ar ranlib nm llvm-objdump opt llc clang strace cmp timeout \
            perl make rm mv touch basename dirname pwd uname tr cut expr install rmdir printf true false \
            tail realpath which gzip diff dd stat od readlink mktemp;do
    binary=$(type -P "$tool")
    cp -L "$binary" "$root/usr/bin/$tool"
    if readelf -h "$binary" >/dev/null 2>&1;then deps "$binary";fi
done
# The vendored OpenSSL Configure script uses Perl and Make. Only include
# core Perl libraries, leaving unrelated interpreters outside the namespace.
mkdir -p "$root/usr/share"
cp -a /usr/share/perl "$root/usr/share/"
cp -a /usr/lib/aarch64-linux-gnu/{perl,perl-base} "$root/usr/lib/aarch64-linux-gnu/"
ln -s ranlib "$root/usr/bin/x86_64-linux-gnu-ranlib"
# Only C toolchain headers needed by native dependencies enter the sysroot.
while IFS= read -r header; do
    case "$header" in
        /usr/include/*|/usr/x86_64-linux-gnu/include/*)
            if test -f "$header";then printf '%s\0' "${header#/}";fi ;;
    esac
done < <(dpkg-query -L libc6-dev linux-libc-dev libc6-dev-amd64-cross linux-libc-dev-amd64-cross) |
    (cd / && tar --null --files-from=- -cf -) | tar -C "$root" -xf -
resource=$(clang -print-resource-dir)
mkdir -p "$root/usr/lib/clang"
cp -r "$resource" "$root/usr/lib/clang/${resource##*/}"
ln -s ar "$root/usr/bin/x86_64-linux-gnu-ar"
ln -s clang "$root/usr/bin/cc"
ln -s "/$llddir/gcc-ld/ld.lld" "$root/usr/bin/ld.lld"
ln -s ld.lld "$root/usr/bin/ld"
gcc_major=$(gcc -dumpversion | cut -d. -f1)
cross_major=$(x86_64-linux-gnu-gcc -dumpversion | cut -d. -f1)
for base in /usr/lib/gcc/aarch64-linux-gnu/$gcc_major /usr/lib/gcc-cross/x86_64-linux-gnu/$cross_major;do
    mkdir -p "$root$base"
    cp -L "$base"/{crt*.o,libgcc.a,libgcc_eh.a,libgcc_s.so} "$root$base/"
done
for base in /usr/lib/aarch64-linux-gnu /usr/x86_64-linux-gnu/lib;do
    mkdir -p "$root$base"
    cp -L "$base"/{*crt*.o,libc.so,libc.so.6,libc_nonshared.a,libm.so,libm.so.6,libmvec.so.1,libgcc_s.so.1,libdl.a,librt.a,libpthread.a,libutil.a,ld-linux-*.so.*} "$root$base/"
done
ln -s aarch64-linux-gnu/ld-linux-aarch64.so.1 "$root/usr/lib/ld-linux-aarch64.so.1"
mkdir "$root/usr/x86_64-linux-gnu/lib64"
ln -s ../lib/ld-linux-x86-64.so.2 "$root/usr/x86_64-linux-gnu/lib64/ld-linux-x86-64.so.2"
cargo vendor --locked --offline --versioned-dirs "$root/vendor" >"$work/vendor.toml" 2>"$work/vendor.log"
sed -i "s|$root/vendor|/vendor|g" "$work/vendor.toml"
# Inventory includes non-executable Python fixtures shipped in upstream source
# archives. They are not placed on PATH, nor is there an interpreter to run them.
(cd "$root";find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum) >"$work/toolchain.sha256"
(cd "$root";find . -type l -printf '%p -> %l\n' | LC_ALL=C sort) >"$work/symlinks.txt"
if find "$root" -type f \( -name 'python' -o -name 'python[23]' -o -name 'python[23].[0-9]*' -o -name 'libpython*' -o -name 'pypy*' \) |grep .;then exit 1;fi
sha256sum Cargo.lock >"$work/lock.sha256"
echo "$work"
