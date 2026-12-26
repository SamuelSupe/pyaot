#!/usr/bin/env bash
# Derive the public inventory from the reports. Do not count an exclusion,
# skip, expected failure or restricted program as a passing comparison.
set -euo pipefail
export LC_ALL=C
attempts=$(bash "$(dirname "$0")/summarize-psf-attempts.sh" "${1:?candidate report directory}")
fork_recheck=$(bash "$(dirname "$0")/summarize-fork.sh" "$1")
cd "${1:?candidate report directory}"
jq -nSe \
    --argjson attempts "$attempts" \
    --argjson fork_recheck "$fork_recheck" \
    --slurpfile modules modules.json --slurpfile inputs quality/sources/summary.json \
    --slurpfile matrix matrix-summary.json --slurpfile defaults apps-defaults/summary.json \
    --slurpfile policy ecosystem-policy/summary.json --slurpfile strict_runs ecosystem-policy/runs.jsonl \
    --slurpfile generated generated/summary.json \
    --slurpfile delta checkpoint-delta/summary.json \
    --slurpfile psf psf/summary.json --slurpfile exclusions psf/exclusions.json \
    --slurpfile boundaries boundaries/summary.json --slurpfile memory memory/summary.json \
    --slurpfile lifecycle soak/summary.json --slurpfile rebuild rebuild/summary.json \
    --slurpfile links links/summary.json --slurpfile opts specialization/summary.json \
    --slurpfile versions elf-versions.json \
    --slurpfile arm_projects installed/projects-aarch64/results.jsonl \
    --slurpfile x86_projects installed/projects-x86_64/results.jsonl \
    --slurpfile bench performance/default-summary.json \
    --rawfile reference reference-replay/results.tsv --rawfile signals signals/results.tsv \
    --rawfile fork_io fork-replay/candidate/results.tsv \
    --rawfile processes boundaries/processes/results.tsv \
    --rawfile pool_replay queue-replay/candidate/results.tsv \
    --rawfile timerfd_replay timerfd-replay/candidate/results.tsv \
    --rawfile print_replay print-replay/corrected/results.tsv \
    --rawfile first_retry timerfd-replay/initial-extra/results.tsv \
    --slurpfile repeat timerfd-replay/full-repeat/summary.json \
    --rawfile spawn spawn/results.tsv --rawfile install installed/results.tsv \
    --rawfile dispatch installed/dispatch/results.tsv \
    --rawfile standalone offline-kit/results.tsv \
    --rawfile demos installed/demos.tsv --rawfile packages packages.sha256 '
    def rows: split("\n") | map(select(length>0))[1:] | map(split("\t"));
    ($reference | rows) as $runs |
    ($matrix[0] | sort_by(.target,.mode)) as $cases |
    if ($runs|map(.[0])|sort)!=($cases[0].suites|map(.suite)|sort) or
       any($runs[]; length!=6 or (.[3]!="identical" and .[3]!="added_zero_restricted")) or
       ($cases|length)!=4 or any($cases[];
       .passed+.restricted!=.total or .total!=([$runs[][1]|tonumber]|add)) or
       ($psf[0].combinations|length)!=4 or any($psf[0].combinations[];
       .totals.fail!=0 or .totals.error!=0 or .totals.xpass!=0 or
       .comparison.matched_pass+.comparison.native_pass_only!=.totals.pass) or
       any($boundaries[0].results[];.status!=0)
    then error("incomplete candidate") else . end |
    {format:1,compiler:$modules[0].compiler,abi:$modules[0].abi,language_target:$modules[0].language_target,
     platform:"OrbStack Ubuntu on AArch64. x86-64 ran under translation.",
     scope:"Selected cases and inputs only. Not a Python-wide compatibility percentage.",
     sources:$inputs[0],
     reference:{suites:($runs|length), programs:([$runs[][1]|tonumber]|add),
                inputs:([$runs[][2]|tonumber]|add)},
     programs:[$cases[]|{target,mode,execution,total,passed,restricted,applications,
       restricted_cases:[.suites[].restricted_cases[].id]}],
     without_project_options:[$defaults[0].combinations[]|{target,mode,built,passed,
       failed:[.cases[]|select(.pass==false)|.id]}],
     ecosystem_without_defer:($policy[0]|{programs,default_lowered,declared_defer,combinations:$strict_runs}),
     generated_additional:($generated[0]|{seeds,batches,specimens,combinations}),
     checkpoint_comparison:$delta[0],
     upstream:{oracle:$psf[0].oracle,prior_failed_attempts:$attempts,
       exclusions:($exclusions[0]|{selectors,excluded,counts}),
       combinations:[$psf[0].combinations[]|
         {architecture,mode,modules,totals,groups,compiler_sha256,runtime_sha256,
          matched_pass:.comparison.matched_pass,oracle_pass_only:.comparison.oracle_pass_only,
          native_pass_only:.comparison.native_pass_only}]},
     checks:{boundaries:($boundaries[0].results|length),diagnostics:$boundaries[0].diagnostics,
        standalone_kit_invocations:($standalone|rows|length),
        syntax:$boundaries[0].syntax,wheelhouse:$boundaries[0].wheelhouse,
        specialization:([$opts[0][].cases]|add),
        spawn_rounds:($spawn|rows|length),worker_launches:([$spawn|rows|.[][3]|tonumber]|add),
        signal_replays:($signals|rows|length),
        queue_recoveries:([$processes|rows|.[][6]|tonumber]|add),
        additional_pool_runs:([$pool_replay|rows|.[]|select(.[2]!="0")]|length),
        os_extra_passes:([$timerfd_replay|rows|.[]|select(.[2]!="0")]|length),
        partial_print_replays:($print_replay|rows|length),
        preflight_os_extra_failed:($first_retry|split("\n")|map(select(length>0)|split("\t")|
           {module:.[1],exit:(.[2]|tonumber),passed:(.[5]|tonumber),failed:(.[8]|tonumber)})),
        preflight_repeat_status:"interrupted",
        current_full_repeat:($repeat[0]|{architecture,mode,modules,totals,incomplete}),
        forks_after_io_aarch64_generic:([$fork_io|rows|.[][2]|tonumber]|add),
        fork_recheck:$fork_recheck},
     memory:($memory[0]|{architecture,memcheck,
        results:[.results[]|{mode,memcheck_cases,stress_cases,remaining,tracked_remaining}]}),
     lifecycle:[$lifecycle[0][]|{arch,mode,batches,process,
        remaining:.stats.remaining,tracked_remaining:.stats.tracked_remaining}],
     performance:($bench[0]|{arch,rounds,launches,method,repeat_over_10pct}),
     rebuild:$rebuild[0],
     native:[ $links[0][]|{arch,mode,applications,bytes,loader,needed} ],
     elf_versions:[$versions[0] | group_by(.role,.glibc,.weak_glibc)[] |
        (.[0]|{role,glibc,weak_glibc}) + {files:length}],
     installed:{compiler_combinations:($install|rows|length),
         dispatch_scenarios:($dispatch|rows|length),projects:(($arm_projects+$x86_projects)|length),
         demo_scenarios:($demos|rows|length)},
     packages:($packages|split("\n")|map(select(length>0)|split("  ")|{file:.[1],sha256:.[0]}))}
'
