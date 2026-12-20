# gc.get_count()[0] may be zero immediately after a full collection.
# Check that the baseline is present and unchanged, including zero.
NR == 1 && NF == 2 && $1 == "start" && $2 ~ /^[0-9]+$/ {
    baseline = $2
    started = 1
    next
}
started && !finished && NF == 4 && ($1 == "sample" || $1 == "ok") &&
    $2 ~ /^[0-9]+$/ && $3 ~ /^[0-9]+([.][0-9]+)?$/ && $4 ~ /^[0-9]+$/ &&
    $2 > count && $3 >= elapsed && $4 == baseline {
    count = $2
    elapsed = $3
    samples++
    if ($1 == "ok") finished = 1
    next
}
{ bad = 1; exit 1 }
END {
    if (bad || !finished || !count || elapsed < seconds) exit 1
    printf "{\"count\":%d,\"seconds\":%s,\"samples\":%d,\"baseline\":%d}\n", count, elapsed, samples, baseline
}
