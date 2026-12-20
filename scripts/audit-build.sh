#!/usr/bin/env bash
# Rebuild in a private mount, network, IPC and PID namespace. The input snapshot
# contains the compiler and fixtures; the target directory starts empty.
set -euo pipefail
cd "$(dirname "$0")"/..
work=$(realpath "${1:?path from audit-prepare.sh}")
name=${2:-first}
[[ "$name" =~ ^[A-Za-z0-9_-]+$ ]]
trial="$work/$name"
root="$work/root"
sha256sum -c "$work/lock.sha256"
(cd "$root" && sha256sum --quiet -c "$work/toolchain.sha256")
mkdir "$trial"
mkdir -p "$trial"/{src,build/cargo,fixtures}
cp "$work/vendor.toml" "$trial/build/cargo/config.toml"
cp Cargo.toml Cargo.lock "$trial/src"
for crate in abi compiler runtime verify unicode;do
    mkdir "$trial/src/$crate"
    cp -r "$crate/src" "$crate/Cargo.toml" "$trial/src/$crate/"
done
cp -r runtime/build.rs runtime/vendor "$trial/src/runtime/"
cp -r unicode/data unicode/build.rs "$trial/src/unicode/"
cp -r compiler/stdlib compiler/adapters "$trial/src/compiler/"
if test -d compiler/tests;then cp -r compiler/tests "$trial/src/compiler/";fi
cp -r examples tests scripts/audit-{inner,targets}.sh "$trial/fixtures/"
(cd "$trial" && find src fixtures -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > inputs.sha256)
bwrap --unshare-all --die-with-parent --new-session --clearenv \
    --ro-bind "$root" / --dev /dev --proc /proc --tmpfs /tmp --ro-bind "$trial/src" /src \
    --ro-bind "$trial/fixtures" /fixtures --bind "$trial/build" /build \
    --setenv HOME /build --setenv PATH /opt/rust/bin:/usr/bin:/bin \
    --setenv CARGO_HOME /build/cargo --setenv CARGO_TARGET_DIR /build/target \
    --setenv LC_ALL C --setenv SOURCE_DATE_EPOCH 0 --setenv CARGO_NET_OFFLINE true \
    --setenv RANLIB_aarch64_unknown_linux_gnu ranlib --setenv RANLIB_x86_64_unknown_linux_gnu ranlib \
    --setenv CC_aarch64_unknown_linux_gnu clang --setenv AR_aarch64_unknown_linux_gnu ar \
    --setenv CC_x86_64_unknown_linux_gnu clang --setenv AR_x86_64_unknown_linux_gnu ar \
    --setenv CFLAGS_x86_64_unknown_linux_gnu '--target=x86_64-unknown-linux-gnu -isystem /usr/x86_64-linux-gnu/include' \
    --setenv CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER clang \
    --setenv CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER clang \
    --setenv CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS '-C link-arg=-fuse-ld=lld' \
    --setenv CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS '-C link-arg=--target=x86_64-unknown-linux-gnu -C link-arg=-fuse-ld=lld' \
    --chdir /src /usr/bin/strace -f -qq -s 350 -e trace=execve,execveat,openat,connect -o /build/build.strace \
    /bin/bash /fixtures/audit-inner.sh 2>&1 |tee "$trial/build.log"
cd "$trial/build"
grep -E 'execve(at)?\(' build.strace > exec.log
if grep -Ei 'execve(at)?\([^"]*"([^"]*/)?(python([0-9.]+)?|pypy[0-9.]*|uv|pip[0-9.]*)"' exec.log;then exit 1;fi
if grep -Ei 'openat\(.*"[^"]*libpython[^"]*".*= [0-9]+$' build.strace;then exit 1;fi
if grep -E 'connect\(.*AF_INET6?' build.strace;then exit 1;fi
echo 'isolated build trace passed'
