#!/usr/bin/env bash
# Offline consistency check for a delivered candidate. This reads the evidence
# and the packages. It does not execute packaged code or regenerate the tests.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")"/..
repo=$PWD
report=$(realpath "${1:-reports/candidate-abi22}")
dist=$(realpath "${2:-../pyaot-dist}")
trap 'echo "Candidate check failed on line $LINENO" >&2' ERR
echo 'Checking report, packages and source snapshots'
(cd "$report"; sha256sum --quiet -c SHA256SUMS)
(cd "$dist"; sha256sum --quiet -c SHA256SUMS)
cmp "$report/packages.sha256" "$dist/SHA256SUMS"
cmp "$report/summary.json" <(bash scripts/summarize-candidate.sh "$report")
cmp "$report/acceptance.json" <(bash scripts/summarize-acceptance.sh \
    "$report/matrix.json" "$report/boundaries/diagnostics.tsv")
cmp "$report/generated/summary.json" <(bash scripts/summarize-generated.sh "$report/generated")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
bash scripts/compare-checkpoint.sh "$report/psf" "$tmp/delta" "$report/baseline"
diff -r "$report/checkpoint-delta" "$tmp/delta"
if [[ -d reports/checkpoint-abi18/psf ]];then sha256sum -c --quiet "$tmp/delta/inputs.sha256";fi
cmp "$report/matrix-summary.json" <(jq -ef scripts/summarize-matrix.jq "$report/matrix.json")
cmp "$report/boundaries/summary.json" <(bash scripts/summarize-boundaries.sh "$report/boundaries")
cmp "$report/boundaries/syntax-columns.json" \
    <(jq -e -f scripts/syntax-columns.jq "$report/boundaries/rejections.json")
cmp "$report/performance/default-summary.json" \
    <(jq -ef scripts/summarize-bench.jq "$report/performance/default.json")
jq -e '.installed=={compiler_combinations:8,dispatch_scenarios:24,projects:12,demo_scenarios:18} and (.packages|length)==4' \
    "$report/summary.json" >/dev/null
for set in inputs matrix-inputs psf-inputs scripts extra;do
    sha256sum --quiet -c "$report/identities/$set.sha256"
done
for check in specialization spawn signals fork-replay queue-replay timerfd-replay apps-defaults ecosystem-policy generated;do
    sha256sum --quiet -c "$report/$check/inputs.sha256"
done
sha256sum --quiet -c "$report/installed/packaging.sha256"
sha256sum --quiet -c "$report/offline-kit/inputs.sha256"
sha256sum --quiet -c "$report/fork-replay/slow-directory/inputs.sha256"
awk '/^cat > square[.]py <</ {copy=1; next} copy && $0=="PY" {exit} copy' README.md |cmp - "$report/offline-kit/square.py"
for host in aarch64 x86_64;do
    sha256sum --quiet -c "$report/installed/projects-$host/wheels.sha256"
    cmp "$report/quality/notices.sha256" "$report/installed/$host.notices.sha256"
done
sha256sum --quiet -c "$report/boundaries/pyproject/inputs.sha256"
sha256sum --quiet -c "$report/boundaries/wheelhouse/inputs.sha256"
cd "$report"
# A long temporary directory can make both runners skip the same three
# Linux socket checks. Equal event counts alone would miss the lost coverage.
check_socket_paths() {
    xz -dc "$1" | awk -F '\t' -v file="$1" '
        $1=="pathlib.test_pathlib" &&
        $2 ~ /^test[.]test_pathlib[.]test_pathlib[.](PathTest|PathSubclassTest|PosixPathTest)[.]test_is_socket_true$/ {
            if ($3!="PASS" || seen[$2]++) bad=1
        }
        END {
            if (bad || length(seen)!=3) {
                print file ": expected all three Linux pathlib socket tests to pass. Check TMPDIR length." >"/dev/stderr"
                exit 1
            }
        }'
}
check_socket_paths psf/oracle.tsv.xz
verify_psf_replays() {
    local root="$1/candidate" group=$2 module=$3 rounds=$4
    local dir="$root/$key" round base digest
    jq -se --arg g "$group" --slurpfile build "$dir/$group.build.json" '
        map(select(.group==$g)) | length==1 and
        .[0].elf_sha256==$build[0].artifact.sha256 and
        .[0].compiler_sha256==$build[0].compiler_sha256 and
        .[0].runtime_sha256==$build[0].runtime_sha256
    ' "psf/$key/groups.jsonl" >/dev/null
    digest=$(grep $'^PASS\t' "$dir/$module.out" |sort |sha256sum |cut -d' ' -f1)
    awk -F '\t' -v a="$host" -v m="$mode" -v r="$rounds" -v sum="$digest" '
        $1==a && $2==m {if($3!=n++ || $8!=sum)exit 1}
        END{if(n!=r+1)exit 1}
    ' "$root/results.tsv"
    for ((round=0;round<=rounds;round++));do
        base="$dir"
        if ((round));then base="$dir/replays/$round";fi
        test "$(grep $'^PASS\t' "$base/$module.out" |sort |sha256sum |cut -d' ' -f1)" = "$digest"
        cmp <(cut -f1-12,14 "$dir/$module.tsv") <(cut -f1-12,14 "$base/$module.tsv")
        awk -F '\t' '$3!=0||$4!=1||$6<1||$9||$10||$12||$14!=1{exit 1}END{if(NR!=1)exit 1}' "$base/$module.tsv"
    done
}
# The preflight failed after the main inventory had passed. Its independent
# repeat was interrupted. Verify that record against the historical group
# identities, and compare the new full repeat only with the current build.
first=timerfd-replay/initial-extra
again=timerfd-replay/full-repeat
preflight=timerfd-replay/preflight
current=psf/x86_64-optimized
cmp "$first/results.tsv" "$first/1/os.test_os.tsv"
awk -F '\t' '$2!="os.test_os" || $3!=1 || $4!=0 || $9!=1 || $10!=0 || $14!=1 {exit 1}
    END{if(NR!=1)exit 1}' "$first/results.tsv"
grep -Fxq $'FAIL\ttest.test_os.test_os.TimerfdTests.test_timerfd_ns_TFD_TIMER_ABSTIME' "$first/1/os.test_os.out"
cmp "$first/summary.json" "$preflight/native.json"
test -s "$preflight/interrupted-psf-repeat.log"
jq -se --slurpfile build "$first/operating-system.build.json" '
    map(select(.group=="operating-system")) | length==1 and
    .[0].elf_sha256==$build[0].artifact.sha256 and
    .[0].compiler_sha256==$build[0].compiler_sha256 and
    .[0].runtime_sha256==$build[0].runtime_sha256
' "$preflight/groups.jsonl" >/dev/null
jq -r '[.group+".build.json",.compiler_sha256,.runtime_sha256,.target,.elf_sha256]|@tsv' \
    "$current/groups.jsonl" |sort |cmp - <(sort "$again/groups.tsv")
jq -se 'length==2 and (map(del(.results[].seconds))|unique|length==1) and
    .[1].architecture=="x86_64" and .[1].mode=="optimized" and
    .[1].incomplete==[] and .[1].totals.fail==0 and .[1].totals.error==0 and
    .[1].totals.xpass==0' "$current/native.json" "$again/summary.json" >/dev/null
xz -dc "$again/events.tsv.xz" |grep $'\tPASS$' | \
    cmp - <(xz -dc "$current/native.tsv.xz" |grep $'\tPASS$')
for module in os.test_os concurrent_futures.test_init;do
    case "$module" in
        os.test_os) suite=timerfd; rounds=2;;
        concurrent_futures.test_init) suite=queue; rounds=4;;
    esac
    dir="$suite-replay/candidate/x86_64-optimized"
    for ((n=1;n<=rounds;n++));do
        base="$again/replays/$module/$n/$module"
        cmp <(cut -f1-12,14 "$dir/$module.tsv") <(cut -f1-12,14 "$base.tsv")
        cmp <(grep $'^PASS\t' "$dir/$module.out"|sort) <(grep $'^PASS\t' "$base.out"|sort)
    done
done
for timing in parallel quieter;do
    awk -F '\t' 'NR>1 && ($3!=($2?8:10000)||$5!=0||$6!=0||($2 && $4!=$3)){exit 1}
        END{if(NR!=11)exit 1}' "timerfd-replay/nanoseconds/$timing/summary.tsv"
done
ns=timerfd-replay/candidate-ns
cmp "$ns/probe.py" timerfd-replay/nanoseconds/probe.py
for env in reference aarch64-generic aarch64-optimized x86_64-generic x86_64-optimized;do
    test "$(wc -l <"$ns/parallel/$env.tsv")" -eq 10009
    test ! -s "$ns/parallel/$env.err"
done
awk -F '\t' 'NR>1 && ($3!=($2?8:10000)||$5!=0||$6!=0||($2 && $4!=$3)){exit 1}
    END{if(NR!=11)exit 1}' "$ns/parallel/summary.tsv"
awk -F '\t' 'NR>1 && ($2!=10||$7!=0||$8!=0){exit 1}
    END{if(NR!=6)exit 1}' "$ns/restarts/summary.tsv"
cmp rebuild/first/products.sha256 rebuild/second/products.sha256
cmp rebuild/products.sha256 rebuild/first/products.sha256
cmp identities/isolated-inputs.sha256 rebuild/inputs.sha256
cmp identities/toolchain.sha256 rebuild/toolchain.sha256
for round in first second;do
    cmp "identities/$round.sha256" <(grep -E '^.{64}  target/' rebuild/products.sha256)
done
jq -r '.[]|.sha256+"  "+.path' elf-versions.json |sort | \
    cmp - <(grep -v '/libpyaot_runtime\.a$' rebuild/products.sha256 |sort)
cmp rebuild/first/results.tsv rebuild/second/results.tsv
cmp rebuild/results.tsv rebuild/first/results.tsv
jq -e --arg inputs "$(sha256sum rebuild/inputs.sha256|cut -d' ' -f1)" \
      --arg tools "$(sha256sum rebuild/toolchain.sha256|cut -d' ' -f1)" \
      --arg products "$(sha256sum rebuild/products.sha256|cut -d' ' -f1)" '
    .trials==2 and .inputs_sha256==$inputs and .toolchain_sha256==$tools and
    .products_sha256==$products and .isolated_results_equal==true
' rebuild/summary.json >/dev/null
product() { awk -v path="$1" '$2==path {print $1;found++} END{if(found!=1)exit 1}' rebuild/products.sha256; }
compiler=$(product target/release/pyaot)
test "$(cut -d' ' -f1 apps-defaults/compiler.sha256)" = "$compiler"
jq -se --slurpfile spec "$repo/tests/applications.json" '
    .[0].combinations==.[1:] and length==5 and
    (.[1:]|map([.target,.mode])|unique|length)==4 and
    all(.[1:][];
        .total==(.cases|length) and .passed==([.cases[]|select(.pass)]|length) and
        .built==([.cases[]|select(.built)]|length) and
        [.cases[].id]==[$spec[0].cases[].id] and
        all(.cases[]; if .pass then .built else (.omitted|length)>0 end))
' apps-defaults/summary.json apps-defaults/*-generic.json apps-defaults/*-optimized.json >/dev/null
jq -se --arg cc "$compiler" --arg lib "$(product target/release/libpyaot_runtime.a)" '
    length==2 and (map(.artifact.sha256)|unique|length)==1 and
    all(.[]; .status=="ready" and .executed and .compiler_sha256==$cc and .runtime_sha256==$lib and
        .artifact.arch=="aarch64" and .artifact.python_link_detected==false and .artifact.problems==[])
' quality/doctor-{first,second}.json >/dev/null
jq -se 'length==2 and all(.[]; .passed==0 and .restricted==0 and .built==0 and .total==1) and
    (.[0].results[] | .build_limit_reached and .build_timeout_seconds==1 and .build_ms>=1000) and
    (.[1].results[] | .build_limit_reached==false and .build_status==125)
' quality/build-timeout/{stall,fast}.json >/dev/null
jq -e --arg cc "$compiler" '.status=="ready" and .executed and .compiler_sha256==$cc' \
    offline-kit/doctor.json >/dev/null
awk -F '\t' 'END{if(NR!=7)exit 1}' offline-kit/results.tsv
cmp checkpoint-replay/probe.py "$repo/tests/boundary/checkpoint_probe.py"
problem=print-replay
fixed=$problem/corrected
(cd "$problem";sha256sum --quiet -c sample.sha256)
cmp "$problem/expected.txt" "$fixed/oracle.txt"
test ! -s "$fixed/oracle.err"
printf '624 ValueError\n' |cmp - "$problem/preflight/actual.txt"
printf '624 624 ValueError\n' |cmp - "$problem/expected.txt"
jq -se --arg sha "$(sha256sum "$problem/generated_009.py"|cut -d' ' -f1)" '
    length==2 and all(.[];.results.generated_009.source_sha256==$sha) and
    .[0].results.generated_009.pass and (.[1].results.generated_009.pass|not) and
    ([.[].results.generated_009.runs[0].stdout|split("\n")[]|select(startswith("624 "))] ==
        ["624 624 ValueError","624 ValueError"])
' "$problem/preflight/"{reference,aarch64-generic}.json >/dev/null
test "$(wc -l < "$fixed/results.tsv")" -eq 5
cmp quality/dispatch-cli/add.py installed/dispatch/add.py
cmp quality/dispatch-cli/reference.txt quality/dispatch-cli/native.txt
while IFS=$'\t' read -r builder target flavor cc lib elf;do
    [[ $builder != compiler ]] || continue
    item=$builder-$target-$flavor
    manifest=installed/dispatch/$item.build.json
    add_hash=$(jq -er --arg cc "$cc" --arg lib "$lib" --arg arch "$target" --arg f "$flavor" '
         select(.compiler_sha256==$cc and .runtime_sha256==$lib and .artifact.arch==$arch and
               .release==($f=="optimized") and .artifact.python_link_detected==false) | .artifact.sha256' "$manifest")
    for variant in overflow negative runtime;do
        base="installed/dispatch/$item-$variant"
        test ! -s "$base.err"
        sum=$(sha256sum "$base.out"|cut -d' ' -f1)
        grep -Fxq "$(printf '%s\t%s\t%s\t%s\t%s\t%s' "$builder" "$target" "$flavor" \
            "$add_hash" "$variant" "$sum")" installed/dispatch/results.tsv
        case "$variant" in
            overflow) sed -n '1,3p' quality/dispatch-cli/reference.txt;;
            negative) sed -n '4,6p' quality/dispatch-cli/reference.txt;;
            runtime) printf '36893488147419103232\n%s\n%s/%s\n' "$add_hash" "${add_hash:0:32}" "${add_hash:32}";;
        esac |cmp - "$base.out"
    done
done <installed/results.tsv
jq -se --slurpfile checks ecosystem-policy/summary.json --arg cc "$compiler" '
    $checks[0] as $check |
    $check.compiler_sha256==$cc and length==4 and (map([.target,.mode])|unique|length)==4 and
    ($check.blocking_modules|sort_by(.module)|map([.module,(.programs|length),(.sites|length)]))==
        [["attr._make",1,2],["pygments.formatters",2,1],["pygments.lexers",4,1],
         ["six",1,1],["typing_extensions",4,2]] and
    all(.[]; .total==$check.programs and .built==$check.default_lowered and .passed==.built and
        (.rejected|sort)==([$check.cases[]|select(.default=="failed")|.id]|sort))
' ecosystem-policy/runs.jsonl >/dev/null
abi=$(jq -er '.abi' modules.json)
version=$(jq -er '.compiler' modules.json)
for host in aarch64 x86_64;do
    hostdir=target/release
    if [[ $host == x86_64 ]];then hostdir=target/x86_64-unknown-linux-gnu/release;fi
    host_sha=$(product "$hostdir/pyaot")
    runtime=$(product "$hostdir/libpyaot_runtime.a")
    echo "Checking $host compiler, runtime, application and suite identities"
    jq -e --arg arch "$host" --arg cc "$compiler" --arg lib "$runtime" '
        .target==($arch+"-unknown-linux-gnu") and .release and
        .compiler_sha256==$cc and .runtime_sha256==$lib
    ' "timerfd-replay/window/$host.json" >/dev/null
    cmp modules.json "installed/$host.modules.json"
    for program in square slugify;do
        summary="offline-kit/$host-$program.json"
        elf=$(jq -er --arg cc "$compiler" --arg lib "$runtime" --arg arch "$host" '
            select(.build.compiler_sha256==$cc and .build.runtime_sha256==$lib and
                .elf.arch==$arch and .elf.python_link_detected==false) | .elf.sha256
        ' "$summary")
        awk -F '\t' -v a="$host" -v p="$program" -v c="$compiler" -v r="$runtime" -v h="$elf" '
            $1==a && $2==p {if($4!=c || $5!=r || $6!=h || seen[$3]++)exit 1; n++}
            END{if(p=="square" && (n!=2 || !seen["7"] || !seen["4294967296"]))exit 1
                if(p=="slugify" && (n!=1 || !seen["Café & 工作"]))exit 1}' offline-kit/results.tsv
    done
    printf '50\n' |cmp - "offline-kit/$host-square-0.out"
    printf '18446744073709551617\n' |cmp - "offline-kit/$host-square-1.out"
    printf 'cafe-gong-zuo\n' |cmp - "offline-kit/$host-slugify-0.out"
    jq -r '.build.archives[]|.sha256+"  tests/ecosystem/archives/"+.name' \
        "offline-kit/$host-slugify.json" |cmp - <(grep -E '/(python_slugify|text_unidecode)-' offline-kit/inputs.sha256)
    for target in aarch64 x86_64;do
        dir=target/release
        if [[ $target == x86_64 ]];then dir=target/x86_64-unknown-linux-gnu/release;fi
        jq -e --arg host "$host" --arg arch "$target" --arg cc "$host_sha" --arg lib "$(product "$dir/libpyaot_runtime.a")" '
            .status=="ready" and .host==$host and .compiler_sha256==$cc and
            .executed==($arch=="aarch64") and .run_requested==.executed and .runtime_sha256==$lib and
            .artifact.arch==$arch and .artifact.python_link_detected==false and .artifact.problems==[]
        ' "installed/$host-$target.doctor.json" >/dev/null
    done
    jq -se 'length==2 and all(.[]; .status=="failed" and .stage=="build" and .executed==false) and
        [.[].diagnostics[0].code]==["E502","E503"]' "installed/$host."{tools,runtime}.json >/dev/null
    jq -se --arg arch "$host" --arg cc "$host_sha" --arg lib "$runtime" '
        (map(.name)|sort)==["backends","domain","log-summary","slugify","text-filters","validate"] and
        all(.[]; .target==($arch+"-unknown-linux-gnu") and .compiler_sha256==$cc and .runtime_sha256==$lib)
    ' "installed/projects-$host/results.jsonl" >/dev/null
    cmp "installed/projects-$host/text-filters."{expected,out}
    cmp boundaries/pyproject/oracle-domain.out "installed/projects-$host/domain.out"
    test ! -s "installed/projects-$host/domain.err"
    test ! -s "installed/projects-$host/without-extra.stdout"
    printf 'rebuild with the slug extra and its wheels\n' |cmp - "installed/projects-$host/without-extra.stderr"
    jq -se --arg arch "$host" --arg cc "$compiler" --arg lib "$runtime" '
        map(select(.arch==$arch)) |
        length==21 and all(.[]; .compiler_sha256==$cc and .runtime_sha256==$lib and
            .stats.remaining==0 and .stats.tracked_remaining==0) and
        (group_by(.mode)|length==7 and all(.[]; (map(.case)|sort)==["s15","scalar_effects","scalar_exit"]))
    ' specialization/results.jsonl >/dev/null
    jq -e --arg arch "$host" --arg cc "$compiler" --arg lib "$runtime" \
        --arg python "$(jq -er '.oracle_sha256' reference-replay/generated.json)" '
        [.results[]|select(.arch==$arch)] |
        length==8 and all(.[]; .compiler_sha256==$cc and .runtime_sha256==$lib and
            .oracle_sha256==$python)
    ' generated/summary.json >/dev/null
    if [[ $host == aarch64 ]];then
        jq -e --arg cc "$compiler" --arg lib "$runtime" '
            .compiler_sha256==$cc and .runtime_sha256==$lib
        ' queue-replay/nonfinite/probe.json >/dev/null
        grep -qx published queue-replay/nonfinite/oracle.out
        cmp queue-replay/nonfinite/{oracle,native}.out
        jq -se --arg cc "$compiler" --arg lib "$runtime" '
          length==2 and all(.[]; .compiler_sha256==$cc and .runtime_sha256==$lib and
              .target=="aarch64-unknown-linux-gnu")
        ' fork-replay/candidate/{probe,async-network.build}.json >/dev/null
        jq -se 'length==2 and (map([.artifact.sha256,.sources[0].sha256])|unique|length)==1' \
            fork-replay/candidate/probe.json boundaries/processes/aarch64-generic.fork.build.json >/dev/null
        awk -F '\t' 'NR>1 && ($1!=NR-1 || $2!=0 || $3!=64){exit 1}
            END{if(NR!=33)exit 1}' fork-replay/candidate/results.tsv
        awk -F '\t' 'NR>1 && ($1!=NR-1 || $3!=3){exit 1}
            END{if(NR!=65)exit 1}' fork-replay/candidate/before-fork.tsv
        jq -e --arg cc "$compiler" --arg lib "$runtime" '
          (.results|length)==2 and all(.results[];
              .build.compiler_sha256==$cc and .build.runtime_sha256==$lib and
              .remaining==0 and .tracked_remaining==0 and .memcheck_cases==.stress_cases)
        ' memory/summary.json >/dev/null
    fi
    for mode in generic optimized;do
        key=$host-$mode
        check_socket_paths "psf/$key/native.tsv.xz"
        for program in request combined markdown-it tabulate;do
            jq -se --arg cc "$compiler" --arg lib "$runtime" --arg arch "$host" --arg mode "$mode" '
                length==2 and .[1].defer_dynamic_code==false and
                all(.[]; .compiler_sha256==$cc and .runtime_sha256==$lib and
                    .target==($arch+"-unknown-linux-gnu") and .release==($mode=="optimized") and
                    .dependency_check.errors==[] and (.archives|length)>0) and
                (map([.archives[].sha256]|sort)|unique|length)==1 and
                (map([.adapters[].adapted_sha256]|sort)|unique|length)==1
            ' "boundaries/wheels/$key-$program"{,-auto}.json >/dev/null
            for suffix in '' -auto;do
                cmp "boundaries/wheels/$program.expected" "boundaries/wheels/$key-$program$suffix.stdout"
                test ! -s "boundaries/wheels/$key-$program$suffix.stderr"
            done
        done
        jq -se --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" \
            --arg source "$(sha256sum "$ns/probe.py"|cut -d' ' -f1)" '
            length==2 and (map(.artifact.sha256)|unique|length)==1 and
            all(.[]; .compiler_sha256==$cc and .runtime_sha256==$lib and
                .sources[0].sha256==$source and .artifact.arch==$arch and
                .release==($mode=="optimized") and .artifact.python_link_detected==false)
        ' "$ns/"{parallel,restarts}"/$key.build.json" >/dev/null
        jq -e --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" '
            .target==($arch+"-unknown-linux-gnu") and .release==($mode=="optimized") and
            .compiler_sha256==$cc and .runtime_sha256==$lib and .artifact.arch==$arch and
            .artifact.python_link_detected==false and .artifact.problems==[] and
            .pyproject.extras==["slug"] and .console_script.distribution=="pyaot-text" and
            (.entry_points|length)==3 and .dependency_check.errors==[] and
            any(.resources[]; .=="text_filters/suffix.txt")
        ' "boundaries/pyproject/$key.build.json" >/dev/null
        jq -e --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" '
            .target==($arch+"-unknown-linux-gnu") and .release==($mode=="optimized") and
            .compiler_sha256==$cc and .runtime_sha256==$lib and .artifact.arch==$arch and
            .artifact.python_link_detected==false and .artifact.problems==[] and
            .script_metadata.requires_python==">=3.10" and .dependency_check.errors==[] and
            any(.dependency_check.requirements[];.from=="<script>" and .name=="idna" and .status=="satisfied") and
            [.dependency_check.requirements[]|select(.from=="<group:cli>")|.requirement]==
            ["idna>=3.9","idna==3.10","idna>=3.9","idna<4"]
        ' "boundaries/pyproject/$key-domain.build.json" >/dev/null
        for scenario in version initials shout slug missing domain;do
            for stream in out err;do
                cmp "boundaries/pyproject/oracle-$scenario.$stream" "boundaries/pyproject/$key-$scenario.$stream"
            done
        done
        cmp "$fixed/oracle.txt" "$fixed/$key.txt"
        test ! -s "$fixed/$key.err"
        print_elf=$(jq -er --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" \
            --arg sha "$(sha256sum "$problem/reduced.py"|cut -d' ' -f1)" '
            select(.compiler_sha256==$cc and .runtime_sha256==$lib and .artifact.arch==$arch and
                   .sources[0].sha256==$sha and .release==($mode=="optimized") and
                   .artifact.python_link_detected==false) | .artifact.sha256
        ' "$fixed/$key.build.json")
        grep -Fxq "$(printf '%s\t%s\t%s\t%s\t%s\t%s' "$host" "$mode" "$compiler" "$runtime" \
            "$print_elf" "$(sha256sum "$fixed/$key.txt"|cut -d' ' -f1)")" "$fixed/results.tsv"
        jq -e --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" \
            --arg sha "$(sha256sum checkpoint-replay/probe.py |cut -d' ' -f1)" \
            --slurpfile ref checkpoint-replay/reference.json \
            --slurpfile build "checkpoint-replay/$key.build.json" '
            $build[0] as $b | .target==$arch and .mode==$mode and .results.probe.pass and
            .results.probe.source_sha256==$sha and $ref[0].results.probe.source_sha256==$sha and
            .results.probe.runs==$ref[0].results.probe.runs and .results.probe.runs[0].status==0 and
            .results.probe.artifact.sha256==$b.elf and $b.target==($arch+"-unknown-linux-gnu") and
            $b.release==($mode=="optimized") and $b.compiler_sha256==$cc and $b.runtime_sha256==$lib
        ' "checkpoint-replay/$key.json" >/dev/null
        jq -se --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" '
            length==2 and all(.[]; .target==($arch+"-unknown-linux-gnu") and .release==($mode=="optimized") and
            .compiler_sha256==$cc and .runtime_sha256==$lib)
        ' "boundaries/processes/$key."{fork,queue}.build.json >/dev/null
        awk -F '\t' -v a="$host" -v m="$mode" '
            $1==a && $2==m {n++; if($3!="PASS"||$4!="PASS"||$5!="PASS"||$6!="PASS"||$7!=24)exit 1}
            END{if(n!=1)exit 1}
        ' boundaries/processes/results.tsv
        for round in {1..4};do
            cmp queue-replay/expected "boundaries/processes/$key.queue.$round.out"
            test ! -s "boundaries/processes/$key.queue.$round.err"
        done
        verify_psf_replays queue-replay futures concurrent_futures.test_init 4
        verify_psf_replays timerfd-replay operating-system os.test_os 2
        jq -se --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" --argjson abi "$abi" '
            length>0 and all(.[]; .compiler_sha256==$cc and .runtime_sha256==$lib and
              .abi==$abi and .mode==$mode and .target==($arch+"-unknown-linux-gnu"))
        ' "psf/$key/groups.jsonl" >/dev/null
        jq -e --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" '
            .arch==$arch and .mode==$mode and .compiler_sha256==$cc and .runtime_sha256==$lib and
            .batches.seconds>=.requested_seconds and .requested_seconds>=3600 and
            .stats.remaining==0 and .stats.tracked_remaining==0
        ' "soak/$key/summary.json" >/dev/null
        jq -e --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" '
            .target==($arch+"-unknown-linux-gnu") and .release==($mode=="optimized") and
            .compiler_sha256==$cc and .runtime_sha256==$lib
        ' "spawn/$key.json" >/dev/null
        jq -se --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" '
            length==4 and all(.[]; .target==($arch+"-unknown-linux-gnu") and
                .release==($mode=="optimized") and .compiler_sha256==$cc and .runtime_sha256==$lib)
        ' "signals/$key-"*.json >/dev/null
        awk -F '\t' -v a="$host" -v m="$mode" '
            $1==a && $2==m {if($5!=0 || $4!=++n[$3])exit 1}
            END {if(length(n)!=4 || n["signal_generator"]<12 || n["signal_origins"]<12 ||
                    n["timer_overlap"]<12 || n["itimer_virtual"]<48)exit 1}
        ' signals/results.tsv
        test ! -s "psf/$host-mode.diff"
        awk -F '\t' -v a="$host" -v m="$mode" -v cc="$host_sha" -v lib="$runtime" '
            $1==a && $3==m {if($4!=cc)exit 1; built[$2]++}
            $2==a && $3==m {if($5!=lib)exit 1; tested[$1]++}
            END{if(built["aarch64"]!=1 || built["x86_64"]!=1 ||
                   tested["aarch64"]!=1 || tested["x86_64"]!=1)exit 1}
        ' installed/results.tsv
        jq -sr --arg arch "$host" --arg mode "$mode" --arg cc "$compiler" --arg lib "$runtime" \
            --argjson abi "$abi" '
            .[]|select(.arch==$arch and .mode==$mode)|
            if .compiler_sha256!=$cc or .runtime_sha256!=$lib or .abi!=$abi then error("ELF identity")
            else .sha256+"  artifacts/"+$arch+"-"+$mode+"/"+.name end
        ' links/artifacts.jsonl |sort |cmp - <(grep "  artifacts/$key/" rebuild/products.sha256|sort)
    done
    kit=pyaot-$version-abi$abi-$host-linux-gnu
    tar -xOf "$dist/$kit.tar.xz" "$kit/compatibility/matrix.json" |cmp matrix.json -
    tar -xOf "$dist/$kit.tar.xz" "$kit/SHA256SUMS" |
        awk -v a="$host_sha" 'NR==FNR {t[$2]=$1; next}
            $2=="./bin/pyaot" {if($1!=a) exit 1; n++}
            $2=="./lib/aarch64-unknown-linux-gnu/libpyaot_runtime.a" {
                if($1!=t["target/release/libpyaot_runtime.a"])exit 1;n++}
            $2=="./lib/x86_64-unknown-linux-gnu/libpyaot_runtime.a" {
                if($1!=t["target/x86_64-unknown-linux-gnu/release/libpyaot_runtime.a"])exit 1;n++}
            END{if(n!=3)exit 1}' rebuild/products.sha256 -
    demos=pyaot-demos-$version-abi$abi-$host-linux-gnu
    tar -xOf "$dist/demos/$demos.tar.xz" "$demos/programs.json" |
        jq -r --arg arch "$host" '.programs[]|.artifact.sha256+"  artifacts/"+$arch+"-optimized/"+.name' |
        sort |cmp - <(grep -E "  artifacts/$host-optimized/(integers|dispatch|validate|log_summary|backends)$" rebuild/products.sha256|sort)
done
jq -e --arg cc "$compiler" '.compiler_sha256==$cc and (.results|length)>0' performance/default.json >/dev/null
awk -F '\t' 'NR>1 && ($2!=0 || seen[$1]++){exit 1} END{if(NR!=28 || !seen["wheelhouse"])exit 1}' boundaries/results.tsv
awk -F '\t' 'NR>1 && ($2!~/^(ok|E[0-9]{3})$/ || seen[$1]++){exit 1}
    END{if(NR!=17 || !seen["backtrack"] || !seen["pinned"])exit 1}' boundaries/wheelhouse/results.tsv
awk -F '\t' 'NR>1 && (seen[$1]++ || $2!~/^(ok|E2[0-9][0-9])$/){exit 1}
    END{if(NR!=40)exit 1}' boundaries/pyproject/checks.tsv
awk -F '\t' 'NR>1 && (seen[$1,$2]++ || $3!=($2=="missing"?2:0)){exit 1}
    END{if(NR!=26)exit 1}' boundaries/pyproject/results.tsv
awk -F '\t' 'END{if(NR!=14)exit 1}' boundaries/dependencies/results.tsv
jq -e '.dependency_check | .enabled_extras.requests==["socks"] and (.errors|length)==2' \
    boundaries/dependencies/conflicts.json >/dev/null
awk -F '\t' 'NR>1 {if ($4!=($3=="demo"?23:0))exit 1; n[$1 FS $2]++}
    END{if(length(n)!=4)exit 1; for(k in n)if(n[k]!=11)exit 1}' boundaries/wheels/results.tsv
echo 'Candidate files and recorded identities agree'
