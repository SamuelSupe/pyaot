#!/usr/bin/env bash
# Summarize every process separately, preserving the observations used for
# the ranges. File descriptors and sampled RSS include the x86 loader.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")"/..
src=$(realpath "${1:?soak-matrix.sh output}")
out=${2:?fresh summary directory}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
for arch in aarch64 x86_64;do
    for mode in generic optimized;do
        key=$arch-$mode
        dirs=("$src/$key"/work.*)
        [[ ${#dirs[@]} == 1 && -d ${dirs[0]} ]]
        dir=${dirs[0]}
        read -r target build seconds host workload <"$dir/configuration.txt"
        [[ $target == "$arch" && $build == "$mode" && $workload == lifecycle && $seconds =~ ^[0-9]+$ ]]
        [[ -s "$dir/ended.txt" && -f "$dir/errors.log" && ! -s "$dir/errors.log" ]]
        (cd "$dir" && sha256sum --quiet -c identity.sha256)
        cmp tests/soak/input.txt "$dir/input.txt"
        mkdir "$out/$key"
        cp "$dir"/{batches.log,configuration.txt,ended.txt,started.txt,stats.json,process.tsv,identity.sha256,stderr.log,errors.log,input.txt} "$out/$key"
        xz -T1 -2c "$dir/main.build.json" >"$out/$key/main.build.json.xz"
        last=$(awk -v seconds="$seconds" -f scripts/soak-batches.awk "$dir/batches.log")
        process=$(awk '
            NR==1 {if($0!="utc rss_kib fds")exit 1;next}
            NF!=3 || $2!~/^[0-9]+$/ || $3!~/^[0-9]+$/ {exit 1}
            {n++;rss[n]=$2;fd[n]=$3
             if(n==1||$2<min)min=$2
             if($2>max)max=$2
             if(n==1||$3<fmin)fmin=$3
             if($3>fmax)fmax=$3}
            END {if(!n)exit 1
                 window=int(n/10); if(!window)window=1
                 for(i=1;i<=window;i++){a+=rss[i];b+=rss[n-i+1];c+=fd[i];d+=fd[n-i+1]}
                 printf "{\"samples\":%d,\"window\":%d,",n,window
                 printf "\"rss_kib\":{\"min\":%d,\"max\":%d,\"first_mean\":%.2f,\"last_mean\":%.2f},",min,max,a/window,b/window
                 printf "\"fds\":{\"min\":%d,\"max\":%d,\"first_mean\":%.2f,\"last_mean\":%.2f}}",fmin,fmax,c/window,d/window}
        ' "$dir/process.tsv")
        jq -e --slurpfile stats "$dir/stats.json" --arg arch "$arch" --arg mode "$mode" \
            --arg host "$host" --arg elf "$(awk '$2=="main"{print $1}' "$dir/identity.sha256")" \
            --argjson requested "$seconds" --argjson batches "$last" --argjson process "$process" \
            --arg started "$(cat "$dir/started.txt")" --arg ended "$(cat "$dir/ended.txt")" '
            if .artifact.sha256==$elf and .status=="built" and .artifact.arch==$arch and
                .release==($mode=="optimized") and .artifact.python_link_detected==false and
                .artifact.problems==[] and ($stats|length)==1 and
                ($stats[0]|.remaining==0 and .tracked_remaining==0 and .collections>0 and .reclaimed>0)
            then {arch:$arch, mode:$mode, host:$host, compiler_sha256,runtime_sha256,
                elf_sha256:$elf,started:$started,ended:$ended, requested_seconds:$requested,
                batches:$batches,process:$process,stats:$stats[0]}
            else error("invalid lifecycle data") end
        ' "$dir/main.build.json" >"$out/$key/summary.json"
    done
done
jq -se 'if length==4 and (map(.compiler_sha256)|unique|length)==1 and
              (map([.arch,.runtime_sha256])|unique|length)==2 and
              (map(.requested_seconds)|unique|length)==1
         then . else error("inconsistent lifecycle runs") end' "$out"/*/summary.json >"$out/summary.json"
jq -rc '.[]|[.arch,.mode,.batches.count,.batches.seconds,.process.fds,.process.rss_kib]' "$out/summary.json"
