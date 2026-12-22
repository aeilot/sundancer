#!/bin/sh
# Sample shell suite for the reviewed project/squares.sh in this snapshot.
set -eu
/bin/sh -n squares.sh
SUNDANCER_OUTPUT_DIR="$PWD" /bin/sh squares.sh odd
awk -F, '
    NR == 1 { if ($0 != "sample,square") exit 1; next }
    NF != 2 || $1 != NR * 2 - 3 || $2 != $1 * $1 { exit 1 }
    END { if (NR != 6) exit 1 }
' squares-odd.csv
