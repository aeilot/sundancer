#!/bin/sh
# Hash N MiB of zeros for about one second. Timings include pipeline startup,
# the hash utility and I/O. This compares complete commands, not CPU cores.
set -eu
export LC_ALL=C
n=$1
case "$n" in 1|2|3|4|5|6|7|8|9|10) ;; *) exit 2 ;; esac
system=$(uname -s)
case "$system" in
    Darwin)
        backend=shasum
        monotonic() { /usr/bin/perl -MTime::HiRes=clock_gettime,CLOCK_MONOTONIC -e 'print clock_gettime(CLOCK_MONOTONIC)'; }
        elapsed_since() { awk -v t="$1" -v now="$(monotonic)" 'BEGIN {printf "%.6f", now-t}'; }
        hash_input() { /usr/bin/shasum -a 256; }
        ;;
    Linux)
        backend=sha256sum
        monotonic() { awk '{print $1; exit}' /proc/uptime; }
        elapsed_since() { awk -v t="$1" '{printf "%.2f", $1-t; exit}' /proc/uptime; }
        hash_input() { sha256sum; }
        ;;
    *) echo "This benchmark supports macOS and Linux." >&2; exit 2 ;;
esac
start=$(monotonic)
count=0
while :; do
    line=$(dd if=/dev/zero bs=1048576 count="$n" 2>/dev/null | hash_input)
    digest=${line%% *}
    [ "${#digest}" = 64 ] || exit 1
    count=$((count + 1))
    elapsed=$(elapsed_since "$start")
    if awk -v s="$elapsed" 'BEGIN {exit s < 1}'; then break; fi
    printf '{"progress":%s,"iterations":%s}\n' "$elapsed" "$count" > "$SUNDANCER_PROGRESS_FILE.tmp"
    mv "$SUNDANCER_PROGRESS_FILE.tmp" "$SUNDANCER_PROGRESS_FILE"
done
rate=$(awk -v n="$n" -v i="$count" -v s="$elapsed" 'BEGIN {printf "%.6f", n*i/s}')
printf '{"schema":"sundancer.benchmark.v1","task":"%s","attempt":"%s","args":["%s"],"input":"sha256-%s","backend":"%s","hardware":"%s %s CPU","elapsed_seconds":%s,"throughput":%s,"unit":"MiB/s","iterations":%s}\n' \
    "$SUNDANCER_TASK_ID" "$SUNDANCER_ATTEMPT_ID" "$n" "$digest" "$backend" "$system" "$(uname -m)" "$elapsed" "$rate" "$count" > "$SUNDANCER_OUTPUT_DIR/benchmark.json"
