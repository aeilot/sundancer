#!/bin/sh
# One sample per invocation. The worker grant admits decimal values 1..1024.
set -eu
printf '%s\n' "$(($1 * $1))" > "$SUNDANCER_OUTPUT_DIR/report.txt"
