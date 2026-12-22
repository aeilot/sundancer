#!/bin/sh
# One explicitly granted operation per stage. No model or GPU required.
set -eu
test "$#" = 1
case "$1" in
  prepare)
    printf '3\n4\n5\n' > "$SUNDANCER_OUTPUT_DIR/numbers.txt"
    ;;
  square)
    awk '/^[0-9]+$/ {print $1 * $1; next} {exit 1}' \
      "$SUNDANCER_INPUT_DIR/source.txt" > "$SUNDANCER_OUTPUT_DIR/squares.txt"
    ;;
  report)
    awk '{sum += $1} END {if (NR != 3 || sum != 50) exit 1; print "squares =", sum}' \
      "$SUNDANCER_INPUT_DIR/values.txt" > "$SUNDANCER_OUTPUT_DIR/report.txt"
    ;;
  *) exit 2 ;;
esac
