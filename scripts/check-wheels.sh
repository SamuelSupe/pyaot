#!/usr/bin/env bash
# Use the original wheel bytes. Compare the two application programs with
# their frozen CPython results and exercise three real console entry points.
set -euo pipefail
cd "$(dirname "$0")"/..
cc=$(realpath "${PYAOT:-${CARGO_TARGET_DIR:-$PWD/target}/release/pyaot}")
out=${1:-reports/wheels}
mkdir -p "$out"
out=$(realpath "$out")
w=$(mktemp -d)
trap 'rm -rf -- "$w"' EXIT
trap 'echo "wheel regression at $LINENO ($BASH_COMMAND)" >&2' ERR
mkdir -p "$w/src" "$w/dists" "$w/run"
cp tests/ecosystem/{request_prepare,port_combined}.py "$w/src"
jq -jr '.results.request_prepare.runs[0].stdout' tests/ecosystem.reference.json >"$out/request.expected"
jq -jr '.results.combined.runs[0].stdout' tests/adapters.reference.json >"$out/combined.expected"
printf 'cafe-gong-zuo\n' >"$out/slugify.expected"
cp "$out/slugify.expected" "$out/unpacked.expected"
printf '<h1>Title</h1>\n<p><em>text</em> <strong>bold</strong></p>\n' >"$out/markdown-it.expected"
cat >"$out/tabulate.expected" <<'EOF'
| item   |   qty |
|:-------|------:|
| apple  |    12 |
| pear   |     3 |
EOF
printf '# Title\n\n*text* **bold**\n' >"$w/run/in.md"
printf 'item\tqty\napple\t12\npear\t3\n' >"$w/run/in.tsv"
cd tests/ecosystem
mkdir "$w/installed"
cp -R wheels/{python_slugify-8.0.4.dist-info,slugify,text_unidecode,text_unidecode-1.3.dist-info} "$w/installed/"
for file in archives/*.whl; do
    name=$(basename "$file")
    digest=$(awk -F '\t' -v f="$name" '$1==f {print $2}' SOURCES.tsv)
    printf '%s  %s\n' "$digest" "$file" | sha256sum --check --quiet
    cp "$file" "$w/dists"
done
cd "$w/src"
reject() {
    local id=$1 code=$2
    shift 2
    if "$cc" check "$@" >"$out/$id.json" 2>"$out/$id.err"; then exit 1; fi
    jq -e --arg code "$code" '.status=="failed" and .diagnostics[0].code==$code' "$out/$id.json" >/dev/null
}
make_wheel() {
    local name=$1 version=$2 pure=$3 command=$4 entry=$5
    local root="$w/sample-$version" dist="demo_dist-$version.dist-info"
    mkdir -p "$root/$dist"
    printf 'Wheel-Version: 1.0\nRoot-Is-Purelib: %s\n' "$pure" >"$root/$dist/WHEEL"
    printf 'Metadata-Version: 2.1\nName: %s\nVersion: %s\n\n' "$name" "$version" >"$root/$dist/METADATA"
    printf '[console_scripts]\n%s = %s\n' "$command" "$entry" >"$root/$dist/entry_points.txt"
    printf 'class App:\n    @staticmethod\n    def run():\n        return 23\n' >"$root/demo.py"
    (cd "$root"; zip -qr "$w/$version.whl" .)
}
make_wheel demo-dist 1 true demo demo:App.run
make_wheel Demo.Dist 2 true demo demo:App.run
make_wheel native 3 false native native:run
make_wheel malformed 4 true invalid 'demo:run()'
make_wheel other 5 true demo demo:App.run
reject conflict E209 request_prepare.py --root ../1.whl --root ../2.whl
reject native E302 request_prepare.py --root ../3.whl
reject syntax E210 --console-script invalid --root ../4.whl
reject ambiguous E210 --console-script demo --root ../1.whl --root ../5.whl
reject missing E210 --console-script missing --root ../1.whl
reject missing_dist E206 request_prepare.py --distribution not-installed
reject unpacked_conflict E209 request_prepare.py --root ../sample-1 --root ../2.whl --distribution demo-dist
reject bad_metadata E206 request_prepare.py --root ../sample-5 --distribution demo-dist
reject no_group E211 request_prepare.py --root ../1.whl --entry-point absent
reject bad_selector E211 request_prepare.py --entry-point console_scripts=
reject non_package E205 request_prepare.py --root ../sample-1 --collect-data demo
reject missing_package E201 request_prepare.py --collect-data unknown_module
installed=(--root ../installed --distribution Python.Slugify --distribution text-unidecode --collect-data text_unidecode)
ln -s ../slugify/__init__.py ../installed/text_unidecode/external.txt
reject data_link E205 request_prepare.py "${installed[@]}"
rm ../installed/text_unidecode/external.txt
printf 'local installation details\n' >../installed/python_slugify-8.0.4.dist-info/direct_url.json
printf 'private settings\n' >../installed/text_unidecode/.settings
for input in ../installed/{text_unidecode/data.bin,python_slugify-8.0.4.dist-info/METADATA};do
    digest=$(sha256sum "$input")
    if "$cc" check request_prepare.py "${installed[@]}" --entry-point missing --report "$input" \
        >"$w/discard" 2>"$out/protect-$(basename "$input").err";then exit 1;fi
    grep -Fq E501 "$out/protect-$(basename "$input").err"
    test "$(sha256sum "$input")" = "$digest"
done
echo 'raise AssertionError("shadowed entry")' >demo.py
reject shadow E210 --console-script demo --root ../1.whl
reject plugin_shadow E211 request_prepare.py --root ../1.whl --entry-point console_scripts=demo
rm demo.py
printf 'target\tmode\tprogram\tstatus\n' >"$out/results.tsv"
build_case() {
    local name=$1 roots=$2
    shift 2
    local opts=("$@")
    for pkg in $roots; do
        opts+=(--root "$w/dists/$pkg"-*.whl)
    done
    "$cc" build --check-dependencies "${opts[@]}" "${args[@]}" -o "$w/run/$name" >"$out/$id-$name.log" 2>&1
    jq -e --arg target "$arch-unknown-linux-gnu" \
        '.dependency_check.target==$target and .dependency_check.errors==[]' "$w/run/$name.build.json" >/dev/null
    jq '{target,release,compiler_sha256,runtime_sha256,defer_dynamic_code,elf:.artifact.sha256,
         entry_module,console_script,archives,distributions,entry_points,dependency_check,adapters,resources:[.resources[].name]}' \
        "$w/run/$name.build.json" >"$out/$id-$name.json"
}
run_case() {
    local name=$1 expected=$2 rc=0
    shift 2
    timeout 50 env -i PATH=/nonexistent "${runner[@]}" "./$name" "$@" \
        >"$out/$id-$name.stdout" 2>"$out/$id-$name.stderr" || rc=$?
    test "$rc" -eq "$expected"
    test ! -s "$out/$id-$name.stderr"
    if [[ $expected == 0 ]]; then
        diff -u "$out/${name%-auto}.expected" "$out/$id-$name.stdout"
    else
        test ! -s "$out/$id-$name.stdout"
    fi
    printf '%s\t%s\t%s\t%s\n' "$arch" "$mode" "$name" "$rc" >>"$out/results.tsv"
}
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
        cd "$w/src"
        id="$arch-$mode"
        args=(--target "$arch" --cache-dir "${PYAOT_CACHE_DIR:-$w/cache}" --jobs "${PYAOT_COMPILER_JOBS:-4}")
        if [[ "$mode" == optimized ]]; then args+=(--release); fi
        build_case demo '' --console-script demo --root ../1.whl
        build_case slugify 'python_slugify text_unidecode' --console-script slugify --require 'python-slugify~=8.0'
        build_case unpacked '' --console-script slugify "${installed[@]}"
        build_case markdown-it 'markdown_it_py mdurl' --console-script markdown-it --defer-dynamic-code
        build_case tabulate tabulate --console-script tabulate --defer-dynamic-code
        build_case request 'requests certifi charset_normalizer idna urllib3' request_prepare.py \
            --include charset_normalizer --defer-dynamic-code
        build_case combined 'attrs six python_dateutil' port_combined.py --adapter attrs --adapter six --defer-dynamic-code
        # Resolve the same graphs from requirements only. In particular,
        # six is selected through dateutil and must still get its adapter.
        build_case request-auto '' request_prepare.py --wheelhouse "$w/dists" --require 'requests~=2.32'
        build_case combined-auto '' port_combined.py --wheelhouse "$w/dists" --require attrs \
            --require python-dateutil --adapter attrs --adapter six
        build_case markdown-it-auto '' --console-script markdown-it --wheelhouse "$w/dists" --require markdown-it-py
        build_case tabulate-auto '' --console-script tabulate --wheelhouse "$w/dists" --require tabulate
        for name in request combined markdown-it tabulate;do
            jq -se 'length==2 and .[1].defer_dynamic_code==false and
                (map([.archives[].sha256]|sort)|unique|length)==1 and
                (map([.adapters[].adapted_sha256]|sort)|unique|length)==1' \
                "$out/$id-$name.json" "$out/$id-$name-auto.json" >/dev/null
        done
        jq -e '.console_script.module=="slugify.__main__" and .console_script.callable=="main"
            and .console_script.distribution=="python-slugify" and (.archives|length)==2
            and any(.resources[]; .=="text_unidecode/data.bin")' "$out/$id-slugify.json" >/dev/null
        jq -e '(.archives|length)==5 and any(.archives[].distribution;
            .name=="requests" and .version=="2.32.5" and (.requires_dist|length)>0)
            and any(.resources[]; .=="certifi/cacert.pem")' "$out/$id-request.json" >/dev/null
        jq -e '(.adapters|length)==2' "$out/$id-combined.json" >/dev/null
        jq -e '.console_script.distribution=="python-slugify" and .archives==[] and
            (.distributions|length)==2 and all(.distributions[]; .kind=="directory") and
            any(.dependency_check.requirements[]; .from=="python-slugify" and .name=="text-unidecode" and .status=="satisfied") and
            any(.resources[]; .=="text_unidecode/data.bin") and
            all(.resources[]; (endswith(".py") or endswith(".settings") or endswith("direct_url.json"))|not)' \
            "$out/$id-unpacked.json" >/dev/null
        cd "$w/run"
        mv ../src ../src.hidden
        mv ../dists ../dists.hidden
        mv ../installed ../installed.hidden
        mv ../1.whl ../1.hidden
        run_case demo 23
        run_case slugify 0 'Café & 工作'
        run_case unpacked 0 'Café & 工作'
        run_case markdown-it 0 in.md
        run_case tabulate 0 --header -f pipe <in.tsv
        run_case request 0
        run_case combined 0
        run_case request-auto 0
        run_case combined-auto 0
        run_case markdown-it-auto 0 in.md
        run_case tabulate-auto 0 --header -f pipe <in.tsv
        mv ../src.hidden ../src
        mv ../dists.hidden ../dists
        mv ../installed.hidden ../installed
        mv ../1.hidden ../1.whl
    done
done
cat "$out/results.tsv"
