# Compact the pyaot-bench report, checking the raw samples before using
# their statistics. A high ratio is a request for a repeat, not a failure.
def ms: (. / 1000000);
def median:
  sort as $v | length as $n |
  if $n%2==1 then $v[$n/2|floor] else (($v[$n/2-1]+$v[$n/2])/2|floor) end;
def checked($metric; $n):
  [.samples[][$metric]] as $v |
  .summary[$metric] as $s |
  if $n>0 and ($v|length)==$n and all($v[]; type=="number" and .>0) and
     ($v|median)==$s.median and ($v|sort|.[($n*0.95|ceil)-1])==$s.p95 and
     ($v|min)==$s.min and ($v|max)==$s.max
  then {samples:$n,median_ms:($s.median|ms),p95_ms:($s.p95|ms),
        min_ms:($s.min|ms),max_ms:($s.max|ms),
        median_rss_kib:.summary.peak_rss_kib.median,peak_rss_kib:.summary.peak_rss_kib.max}
  else error("invalid sample count or summary for "+$metric) end;
def compilation:
  {build_ms:(.build_us/1000), peak_process_rss_kib, phases_us,
   elf_bytes:.artifact.bytes, elf_sha256:.artifact.sha256, integer_guards,
   cache:(if .cache then .cache|{hits,misses,recovered,workers} else null end),
   source_count:(.sources|length)};
. as $r |
if .format!=2 or .modes!=["cpython","generic","optimized"] or (.results|length)==0
  then error("unexpected benchmark report") else . end |
[.results|to_entries[] | .key as $name | .value as $case |
 if $case.answer==null or any(["generic","optimized"][]; . as $impl |
      $case.profile[$impl].remaining!=0 or $case.profile[$impl].tracked_remaining!=0 or
      $case.build[$impl].artifact.python_link_detected!=false or
      $case.build[$impl].artifact.problems!=[] or $case.build[$impl].artifact.arch!=$r.arch)
 then error("invalid profile for "+$name) else . end |
 (if $case.units>0 then ["steady"] elif $r.advised_cold then ["advised","warm"] else ["warm"] end)[] as $key |
 (if $case.units>0 then "kernel_ns" elif $name=="first" then "first_byte_ns" else "process_ns" end) as $metric |
 (if $case.units>0 then $r.rounds else $r.launches end) as $n |
 $case[$key] as $series |
 if all(range(0;$n); . as $i | ([$r.modes[] as $impl | $series[$impl].samples[$i].order]|sort)==[0,1,2])
 then . else error("invalid measurement order in "+$name) end |
 {name:$name,condition:$key,metric:$metric,units:$case.units,
  modes:([$r.modes[] as $impl | {key:$impl,value:($series[$impl]|checked($metric;$n))}]|from_entries)} |
 . + {optimized_over_generic:(.modes.optimized.median_ms/.modes.generic.median_ms),
      optimized_over_cpython:(.modes.optimized.median_ms/.modes.cpython.median_ms)}
] as $measurements |
{format:1,build_mode,arch,kernel,cpus,memory,compiler_sha256,oracle_sha256,jobs,rounds,launches,method,
 measurements:$measurements,
 repeat_over_10pct:([$measurements[] | select(.optimized_over_generic>1.10) | .name]|unique),
 programs:(.results|map_values({units,source_sha256,answer,profile,build:(.build|map_values(compilation))}))}
