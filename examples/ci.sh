#!/bin/sh
# Run only in a snapshot containing this script and a reviewed project/.
# The worker owner chooses the permitted suite in the grant.
set -eu
test "$#" -gt 0
suite=$1
if [ "$suite" != command ]; then test "$#" = 1; fi
: "${SUNDANCER_OUTPUT_DIR:?Missing output directory}"
counts=
cd project
case "$suite" in
    python)
        passed=$(python3 -B - <<'PY'
from contextlib import redirect_stdout
import sys
import unittest


class Result(unittest.TextTestResult):
    # A platform may discover every test and skip the entire suite.
    passed = 0

    def addSuccess(self, test):
        self.passed += 1
        super().addSuccess(test)


with redirect_stdout(sys.stderr):
    suite = unittest.defaultTestLoader.discover("tests")
    if suite.countTestCases() == 0:
        sys.exit("No tests discovered")
    result = unittest.TextTestRunner(verbosity=2, resultclass=Result).run(suite)
if not result.wasSuccessful():
    sys.exit(1)
if not result.passed:
    sys.exit("No Python tests passed on this worker")
print(result.passed)
PY
        )
        ;;
    cargo)
        # POSIX sh has no portable pipefail. Keep Cargo's exit code even if
        # an earlier workspace member passed before a later failure.
        log=$(mktemp "${TMPDIR:-/tmp}/sundancer-ci.XXXXXXXX")
        trap 'rm -f "$log"' EXIT
        status=0
        cargo test --locked --offline --workspace --color never >"$log" || status=$?
        cat "$log"
        test "$status" = 0 || exit "$status"
        # libtest prints a separate summary for each target and doctest.
        # An ignored test, an empty target or unknown output contributes zero.
        passed=$(LC_ALL=C awk '
            /^test result: ok\. [0-9]+ passed; 0 failed; [0-9]+ ignored; [0-9]+ measured; [0-9]+ filtered out(;|$)/ { total += $4 }
            END { printf "%.0f\n", total }
        ' "$log")
        if [ "$passed" = 0 ]; then
            echo "No passing Cargo tests reported on this worker" >&2
            exit 1
        fi
        ;;
    shell)
        /bin/sh -eu tests/check.sh
        ;;
    command)
        # One fixed argv vector, reviewed in full on each worker.
        shift
        test "$#" -gt 0
        case "$1" in -*|*=*|'') exit 2 ;; esac
        env "$@"
        ;;
    *)
        echo "Choose python, cargo, shell or command" >&2
        exit 2
        ;;
esac
if [ "$suite" = python ] || [ "$suite" = cargo ]; then
    case "$passed" in
        ''|0*|*[!0-9]*) echo "Invalid passing test count" >&2; exit 1 ;;
    esac
    counts=',"tests_passed":'"$passed"
fi
case "$(uname -s)" in
    Darwin) system=macos ;;
    Linux) system=linux ;;
    *) exit 3 ;;
esac
case "$(uname -m)" in
    arm64|aarch64) arch=aarch64 ;;
    x86_64|amd64) arch=x86_64 ;;
    *) exit 4 ;;
esac
printf '{"suite":"%s","os":"%s","arch":"%s","passed":true%s}\n' \
    "$suite" "$system" "$arch" "$counts" > "$SUNDANCER_OUTPUT_DIR/ci.json"
