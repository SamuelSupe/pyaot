#!/usr/bin/env bash
# Independent fixture reproduction using a separate CPython source tree.
# No tracked reference or build input is rewritten.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")"/..
: "${ORACLE_PYTHON:?set ORACLE_PYTHON to CPython 3.15.3}"
"$ORACLE_PYTHON" -ISB -c 'import sys; assert sys.implementation.name == "cpython" and sys.version_info[:3] == (3, 15, 3)'
source_tree=$(realpath "${1:?path to CPython 3.15.3 with Lib/ and LICENSE}")
ref=$source_tree/Lib
out=${2:?fresh evidence directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
mkdir -p "$tmp/projection/test" "$tmp/restored"
manifest=$PWD/tests/psf/UPSTREAM.sha256
(cd tests/psf; sha256sum -c --quiet SHA256SUMS)
(cd compiler/stdlib/python315; sha256sum -c --quiet SHA256SUMS)
sha256sum tests/psf/{UPSTREAM.sha256,SHA256SUMS,support.patch} \
    compiler/stdlib/python315/SHA256SUMS >"$out/inputs.sha256"
cmp "$source_tree/LICENSE" compiler/stdlib/python315/LICENSE.txt
cmp "$source_tree/LICENSE" tests/psf/LICENSE.txt
cmp "$ref/abc.py" tests/psf/fixtures/abc.py
grep -v '  ./LICENSE.txt$' compiler/stdlib/python315/SHA256SUMS >"$out/stdlib.sha256"
(cd "$ref"; sha256sum -c --quiet "$out/stdlib.sha256"; sha256sum -c --quiet "$manifest")
# Reconstruct exactly the selected modules, data files and helper changes.
cut -c67- "$manifest" |tar -C "$ref" -cf - --verbatim-files-from -T - |tar -C "$tmp/restored" -xf -
patch --batch --fuzz=0 -d "$tmp/restored" -p1 <tests/psf/support.patch >"$out/patch.log"
(cd tests/psf
 find test -type f ! -path 'test/_linked_cases/*' ! -name test_re_table.py ! -name static_unpack.py \
    -print0 |sort -z|xargs -0 sha256sum) >"$out/patched.sha256"
(cd "$tmp/restored"; sha256sum -c --quiet "$out/patched.sha256")
diff -qr "$tmp/restored/multiprocessing" tests/psf/fixtures/multiprocessing
# test_re_table.py is a local test driver, covered by SHA256SUMS only.
cp "$ref/test/test_class.py" "$tmp/projection/test"
"$ORACLE_PYTHON" -ISB tests/psf/export_cases.py "$tmp/projection" >"$out/exports.log" 2>&1
"$ORACLE_PYTHON" -ISB tests/psf/export_class.py "$tmp/projection"
diff -qr "$tmp/projection/syntax" tests/psf/syntax
diff -qr "$tmp/projection/test/_linked_cases" tests/psf/test/_linked_cases
cmp "$tmp/projection/test/static_unpack.py" tests/psf/test/static_unpack.py
cmp "$tmp/projection/pep646_cases.py" tests/psf/pep646_cases.py
jq -n --argjson unchanged "$(wc -l <"$out/stdlib.sha256")" \
    --argjson upstream "$(wc -l <"$manifest")" --argjson restored "$(wc -l <"$out/patched.sha256")" \
    --argjson invalid "$(jq length tests/psf/syntax/manifest.json)" \
    '{reference:"CPython 3.15.3",stdlib:$unchanged,upstream_fixtures:$upstream,
      reconstructed_test_files:$restored,syntax_errors:$invalid,generated_sources_match:true}' \
    |tee "$out/summary.json"
