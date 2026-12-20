#!/bin/sh
# Deterministic workload for Ignition. Each partition produces five CSV rows.
# Under a remote grant, the CSV is also published to $SUNDANCER_OUTPUT_DIR.
set -eu

case "${1:-}" in
    odd)  sample=1 ;;
    even) sample=2 ;;
    *) printf 'usage: /bin/sh examples/squares.sh odd|even\n' >&2; exit 2 ;;
esac

out=/dev/null
if [ -n "${SUNDANCER_OUTPUT_DIR:-}" ]; then
    out="$SUNDANCER_OUTPUT_DIR/.squares-$1.csv.tmp"
fi

printf 'sample,square\n' | tee "$out"
for step in 1 2 3 4 5; do
    sleep 1
    printf '%d,%d\n' "$sample" "$((sample * sample))" | tee -a "$out"
    printf '%s  %d/5\n' "$1" "$step" >&2
    if [ -n "${SUNDANCER_PROGRESS_FILE:-}" ]; then
        percent=$((step * 20))
        printf '{"progress":%d.%02d,"completed":%d,"total":5,"partition":"%s"}\n' \
            "$((percent / 100))" "$((percent % 100))" "$step" "$1" > "$SUNDANCER_PROGRESS_FILE.tmp"
        mv "$SUNDANCER_PROGRESS_FILE.tmp" "$SUNDANCER_PROGRESS_FILE"
    fi
    sample=$((sample + 2))
done

# Publish the result only once it is complete.
if [ "$out" != /dev/null ]; then
    mv "$out" "$SUNDANCER_OUTPUT_DIR/squares-$1.csv"
fi
