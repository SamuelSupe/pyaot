#!/usr/bin/env bash
# Compare all modules by enclosing module, TestCase.id and occurrence. Neither
# a skip on one side nor an expected failure contributes to matched passes.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")"/..
oracle=$(realpath "${1:?oracle verify-psf.sh output}")
native=$(realpath "${2:?directory containing ARCH-MODE runs}")
out=${3:?fresh output directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
(cd tests/psf && sha256sum --quiet -c SHA256SUMS)
sha256sum tests/psf/{selection.json,SHA256SUMS} >"$out/inputs.sha256"
validate() {
    jq -e --arg backend "$2" --slurpfile cases tests/psf/selection.json '
        (.backend==$backend) and .modules==(.results|length) and .modules>0 and
        (([.results[] | [.group,.module]] | sort)==([$cases[0].modules[] | [.group,.name]] | sort)) and
        (.incomplete==[]) and
        all(.results[]; .ok==1 and .rc==0 and .end_markers==1 and .methods>0 and
                         .fail==0 and .error==0 and .xpass==0) and
        (. as $run | all(.totals|to_entries[]; . as $total |
                      $total.value==([$run.results[][$total.key]] | add)))
    ' "$1/summary.json" >/dev/null
}
validate_builds() {
    local src=$1 arch=$2 mode=$3 output=$4 group
    while read -r group;do
        jq -ce --arg arch "$arch" --arg mode "$mode" --arg group "$group" '
            if (.build.status=="built" and .build.target==($arch+"-unknown-linux-gnu") and
                .build.release==($mode=="optimized") and .build.abi==.elf.metadata.abi and
                .elf==.build.artifact and .elf.arch==$arch and
                .elf.python_link_detected==false and .elf.problems==[] and
                (.build.compiler_sha256|test("^[a-f0-9]{64}$")) and
                (.build.runtime_sha256|test("^[a-f0-9]{64}$")))
            then .build | {group:$group,mode:$mode,target,compiler,abi,compiler_sha256,
                 runtime_sha256,elf_sha256:.artifact.sha256,integer_guards}
            else error("invalid group build: "+$group) end
        ' "$src/$group.inspect.json"
    done < <(jq -r '[.modules[].group]|unique[]' tests/psf/selection.json) >"$output"
    jq -se --slurpfile cases tests/psf/selection.json '
        (length==([$cases[0].modules[].group]|unique|length)) and
        (map([.compiler_sha256,.runtime_sha256,.abi])|unique|length)==1' "$output" >/dev/null
}
export_skips() {
    awk -F '\t' '$1=="SKIP" {
        if(NF!=3)exit 1
        module=FILENAME; sub(/^.*\//,"",module); sub(/\.out$/,"",module)
        print module "\t" $2 "\t" $3
    }' "$1"/*.out |sort >"$2"
}
compare_inputs() {
    # Only these skipped subtests include process-specific function addresses.
    # Keep untouched event lists and every modified ID alongside the comparison.
    awk -F '\t' -v OFS='\t' -v changed="$3" '
        ($1=="io.test_general" || $1=="urlparse") && $3=="SKIP" &&
        $2 ~ /<function [._<>[:alnum:]]+ at 0x[[:xdigit:]]{8,16}>/ {
            raw=$2
            sub(/ at 0x[[:xdigit:]]{8,16}>/," at <address>>",$2)
            print $1,raw,$2 > changed
        }
        {print}
    ' "$1" |sort >"$2"
}
validate "$oracle" oracle
export_skips "$oracle" "$temp/oracle-skips.tsv"
bash scripts/compare-psf.sh --export "$oracle" >"$temp/oracle.tsv"
xz -T2 -3c "$temp/oracle.tsv" >"$out/oracle.tsv.xz"
cp "$oracle/summary.json" "$out/oracle.json"
jq -Rn --slurpfile selection tests/psf/selection.json -f scripts/psf-exclusions.jq \
    "$temp/oracle.tsv" >"$out/exclusions.json"
jq -e --slurpfile ref "$out/oracle.json" '
    .excluded==$ref[0].totals.excluded and ([.counts[].count]|add)==.excluded
' "$out/exclusions.json" >/dev/null
for arch in aarch64 x86_64;do
    for mode in generic optimized;do
        key=$arch-$mode
        src=$native/$key
        validate "$src" native
        jq -e --arg arch "$arch" --arg mode "$mode" \
            '.architecture==$arch and .mode==$mode' "$src/summary.json" >/dev/null
        cmpdir=$temp/$key
        bash scripts/compare-psf.sh "$temp/oracle.tsv" "$src" "$cmpdir" >/dev/null
        jq -e --slurpfile oracle "$oracle/summary.json" --slurpfile run "$src/summary.json" '
            .matched_pass+.oracle_pass_only==$oracle[0].totals.pass and
            .matched_pass+.native_pass_only==$run[0].totals.pass and
            .native_skip==$run[0].totals.skip and .oracle_skip==$oracle[0].totals.skip and
            .native_excluded==$run[0].totals.excluded and .oracle_excluded==$oracle[0].totals.excluded and
            .native_xfail==$run[0].totals.xfail and .oracle_xfail==$oracle[0].totals.xfail
        ' "$cmpdir/summary.json" >/dev/null
        mkdir "$out/$key"
        export_skips "$src" "$cmpdir/skips.tsv"
        awk -f scripts/psf-differences.awk "$temp/oracle-skips.tsv" "$cmpdir/skips.tsv" \
            "$cmpdir/by-test.tsv" >"$out/$key/one-sided.tsv"
        jq -Rne --slurpfile comparison "$cmpdir/summary.json" '
            [inputs|split("\t")|select(.[0]!="module")|
             {passing_side:.[2],passes:(.[3]|tonumber),related_skip:.[4],reason:.[6]}] as $cases |
            if all(["oracle","native"][]; . as $side |
               ([$cases[]|select(.passing_side==$side)|.passes]|add//0)==
               $comparison[0][$side+"_pass_only"])
            then $cases|group_by(.passing_side,.related_skip,.reason)|
                 map(.[0]+{passes:(map(.passes)|add)})|sort_by(-.passes)
            else error("one-sided pass count mismatch") end
        ' "$out/$key/one-sided.tsv" >"$out/$key/reasons.json"
        compare_inputs "$cmpdir/native.tsv" "$cmpdir/mode.tsv" "$out/$key/normalized-skips.tsv"
        validate_builds "$src" "$arch" "$mode" "$out/$key/groups.jsonl"
        cp "$src/summary.json" "$out/$key/native.json"
        cp "$cmpdir/summary.json" "$out/$key/comparison.json"
        awk -F '\t' 'NR==1 || $8!=$9' "$cmpdir/by-test.tsv" >"$out/$key/exclusion-differences.tsv"
        xz -T2 -3c "$cmpdir/by-test.tsv" >"$out/$key/by-test.tsv.xz"
        xz -T2 -3c "$cmpdir/native.tsv" >"$out/$key/native.tsv.xz"
        jq -n --slurpfile r "$src/summary.json" --slurpfile c "$cmpdir/summary.json" \
            --slurpfile builds "$out/$key/groups.jsonl" '
            $r[0] | {architecture,mode,modules,totals,comparison:$c[0],groups:($builds|length),
                     compiler_sha256:$builds[0].compiler_sha256,runtime_sha256:$builds[0].runtime_sha256}' >"$temp/$key.json"
        echo "Verified $key"
    done
    # Preserve any status differences across optimization levels for review.
    rc=0
    diff -u --label generic --label optimized "$temp/$arch-generic/mode.tsv" \
        "$temp/$arch-optimized/mode.tsv" >"$out/$arch-mode.diff" || rc=$?
    test "$rc" -le 1
done
jq -s --slurpfile ref "$out/oracle.json" --slurpfile selection tests/psf/selection.json '
    {format:1,reference:$selection[0].source,scope:$selection[0].scope,
     counting:"Events keyed by suite, TestCase.id and occurrence. Subtests and skipped fixtures can affect counts.",
     oracle:($ref[0] | {architecture,modules,totals}),combinations:.}
' "$temp"/*.json >"$out/summary.json"
jq -e '(.combinations|length)==4 and
    ([.combinations[].compiler_sha256]|unique|length)==1 and
    ([.combinations[]|[.architecture,.runtime_sha256]]|unique|length)==2' "$out/summary.json" >/dev/null
for arch in aarch64 x86_64;do
    if [[ -s "$out/$arch-mode.diff" ]];then
        echo "Review status differences in $out/$arch-mode.diff" >&2
        exit 1
    fi
done
