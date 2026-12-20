#!/usr/bin/env bash
# Run in a private output directory so the fixture never collides with user data.
set -euo pipefail
dir=$(cd "$(dirname "$0")"/.. && pwd)
: "${PYAOT:?set PYAOT to an absolute compiler path}"
seconds=${1:-3600}
out=${2:-$(mktemp -d)}
mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d "$out/work.XXXXXXXX")
echo "$work"
cd "$work"
cp "$dir"/tests/soak/input.txt .
arch=${PYAOT_TARGET:-$(uname -m)}
mode=${PYAOT_MODE:-optimized}
flags=(--target "$arch")
if [[ -n ${PYAOT_CACHE_DIR:-} ]];then flags+=(--cache-dir "$PYAOT_CACHE_DIR" --jobs "${PYAOT_COMPILER_JOBS:-4}");fi
if test "$mode" = optimized;then flags+=(--release);else test "$mode" = generic;fi
runner=()
if test "$arch" != "$(uname -m)";then
    lib="/usr/$arch-linux-gnu/lib"
    case "$arch" in
        aarch64) loader=ld-linux-aarch64.so.1;;
        x86_64) loader=ld-linux-x86-64.so.2;;
        *) exit 2;;
    esac
    runner=("$lib/$loader" --library-path "$lib")
fi
scenario=${PYAOT_SOAK_CASE:-lifecycle}
case "$scenario" in main|lifecycle) ;; *) echo "invalid soak scenario" >&2;exit 2;; esac
"$PYAOT" build "$dir/tests/soak/$scenario.py" "${flags[@]}" -o "$work/main"
printf '%s %s %s %s %s\n' "$arch" "$mode" "$seconds" "$(uname -m)" "$scenario" > configuration.txt
sha256sum main *.json input.txt > identity.sha256
printf 'utc rss_kib fds\n' > process.tsv
date -u +%FT%TZ > started.txt
PYAOT_STATS=1 "${runner[@]}" ./main "$seconds" > batches.log 2> stderr.log &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
while kill -0 "$pid" 2>/dev/null;do
    if test -f "/proc/$pid/status";then
        rss=$(awk '$1 == "VmRSS:" {print $2}' "/proc/$pid/status" 2>/dev/null || true)
        fds=$(find "/proc/$pid/fd" -mindepth 1 -maxdepth 1 2>/dev/null | wc -l || true)
        if test -n "$rss"; then printf '%s %s %s\n' "$(date -u +%FT%TZ)" "$rss" "$fds" >> process.tsv;fi
    fi
    sleep "${PYAOT_SAMPLE_INTERVAL:-10}"
done
wait "$pid" || { cat stderr.log; exit 1; }
trap - EXIT
tail -1 batches.log | grep '^ok '
sed -n 's/^pyaot-stats //p' stderr.log > stats.json
sed '/^pyaot-stats /d' stderr.log > errors.log
test ! -s errors.log
test "$(wc -l < stats.json)" -eq 1
jq -e '.remaining==0 and .tracked_remaining==0 and .collections>0 and .reclaimed>0' stats.json >/dev/null
date -u +%FT%TZ > ended.txt
awk -v seconds="$seconds" -f "$dir/scripts/soak-batches.awk" batches.log >/dev/null
sha256sum --quiet -c identity.sha256
