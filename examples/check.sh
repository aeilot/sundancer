#!/bin/sh
# Inspect the syntax of a pinned input without executing that input.
set -eu
result="$SUNDANCER_OUTPUT_DIR/check.txt"
printf '{"progress":0.5,"step":"checking"}\n' > "$SUNDANCER_PROGRESS_FILE"
if /bin/sh -n candidate.sh 2> "$result"; then
    printf 'shell syntax OK on %s\n' "$(uname -sm)" > "$result"
    printf '{"progress":1,"step":"checked"}\n' > "$SUNDANCER_PROGRESS_FILE"
else
    exit 1
fi
