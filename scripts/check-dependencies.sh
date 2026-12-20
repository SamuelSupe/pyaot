#!/usr/bin/env bash
# Offline metadata checks. The target must be supplied to both check and build.
set -euo pipefail
cd "$(dirname "$0")"/..
cc=$(realpath "${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}")
out=${1:-reports/dependencies}
mkdir -p "$out"
out=$(realpath "$out")
w=$(mktemp -d)
trap 'rm -rf -- "$w"' EXIT
trap 'echo "dependency regression at $LINENO ($BASH_COMMAND)" >&2' ERR
real=()
for file in tests/ecosystem/archives/*.whl; do real+=(--root "$(realpath "$file")"); done
cd "$w"
echo 'print("ready")' >main.py
check() {
    local id=$1 expected=$2 status=0
    shift 2
    "$cc" check main.py --report "$out/$id.json" "$@" >stdout 2>"$out/$id.err" || status=$?
    if [[ $expected == ok ]];then
        test "$status" = 0
        jq -e '.status=="lowered" and .dependency_check.errors==[]' "$out/$id.json" >/dev/null
    else
        test "$status" = 1
        jq -e --arg code "$expected" '.status=="failed" and
          .diagnostics[0].code==$code and (.diagnostics|length)==(.dependency_check.errors|length)' "$out/$id.json" >/dev/null
    fi
    diff -u <(jq -Sc . stdout) <(jq -Sc . "$out/$id.json")
    printf '%s\t%s\n' "$id" "$expected" >>"$out/results.tsv"
}
printf 'case\texpected\n' >"$out/results.tsv"
check real ok "${real[@]}" --check-dependencies
jq -e '(.distributions|length)==13 and (.dependency_check.requirements|
  (map(select(.status=="satisfied"))|length)==7 and (map(select(.status=="inactive"))|length)==39)' "$out/real.json" >/dev/null
check conflicts E213 "${real[@]}" --require 'requests[socks]>=2.32,<3' --require 'python.dateutil~=2.10'
jq -e '.dependency_check|.enabled_extras.requests==["socks"] and (.errors|length)==2 and
    any(.requirements[]; .from=="requests" and .name=="pysocks" and .status=="missing") and
    any(.requirements[]; .name=="python-dateutil" and .status=="conflict" and .installed=="2.9.0.post0")' \
    "$out/conflicts.json" >/dev/null

mkdir a-1.4.dist-info b-2.2.post1.dist-info
cat >a-1.4.dist-info/METADATA <<'META'
Name: A
Version: 1.4
Requires-Python: >=3.10,
 <3.16
Provides-Extra: upload
Provides-Extra: cli
Requires-Dist: b[fast_path] ~= 2.2 ;
 extra == "cli"
Requires-Dist: ghost ; extra == "upload" and extra == "cli"
Requires-Dist: not-for-this-target ; sys_platform != "linux" or platform_system != "Linux" or os_name != "posix"
Requires-Dist: not-for-this-implementation ; platform_python_implementation != "PyAOT" or implementation_name != "pyaot"
Requires-Dist: not-for-this-version ; python_full_version != "3.15.3" or implementation_version < "3.15" or python_version != "3.15"
Requires-Dist: arm-extra ; platform_machine == "aarch64" and extra == "upload"
Requires-Dist: not-for-this-kernel ; platform_version == "abc" and sys_platform == "darwin"

Requires-Dist: ignored-description
META
cat >b-2.2.post1.dist-info/METADATA <<'META'
Name: B
Version: 2.2.post1
Provides-Extra: fast-path
Requires-Dist: A[cli] == 1.* ; extra == "fast.path"
META
both=(--distribution a --distribution B)
check cycle ok "${both[@]}" --target amd64 --require 'a[cli,upload]>=1.0'
jq -e '.dependency_check | .target=="x86_64-unknown-linux-gnu" and
    .enabled_extras=={"a":["cli","upload"],"b":["fast-path"]} and
    ([.requirements[] | select(.status=="satisfied") | .name] | sort)==["a","a","b"]' "$out/cycle.json" >/dev/null
check cross E213 "${both[@]}" --target arm64 --require 'a[cli,upload]>=1.0'
jq -e '.dependency_check|.target=="aarch64-unknown-linux-gnu" and (.errors|length)==1 and
    any(.requirements[]; .name=="arm-extra" and .status=="missing")' "$out/cross.json" >/dev/null
check base ok --distribution a --check-dependencies
check extra E213 "${both[@]}" --require 'a[unavailable]'
check kernel E213 "${both[@]}" --require 'b; "cloud" in platform_release'
check direct E213 "${both[@]}" --require 'b @ https://example.invalid/private/path'
if grep -F 'example.invalid' "$out/direct."*; then exit 1;fi
check invalid E212 "${both[@]}" --require 'b >=??'
check no_meta E212 --check-dependencies
check missing E213 --require 'not_installed == 1'
sed -i 's/<3.16/<3.15/' a-1.4.dist-info/METADATA
check wrong_python E213 "${both[@]}" --check-dependencies
grep -Fq 'requires Python' "$out/wrong_python.err"
# Absence of --check-dependencies keeps the ordinary import-only workflow.
"$cc" check main.py "${both[@]}" | jq -e '.status=="lowered" and .dependency_check==null' >/dev/null
printf 'previous executable\n' >program
printf 'previous manifest\n' >program.build.json
sha256sum program program.build.json >before
if "$cc" build main.py "${both[@]}" --check-dependencies --target x86_64 -o program >"$out/blocked.log" 2>&1; then exit 1;fi
grep -Fq E213 "$out/blocked.log"
sha256sum --check --quiet before
printf 'preserve_outputs\tE213\n' >>"$out/results.tsv"
cat "$out/results.tsv"
