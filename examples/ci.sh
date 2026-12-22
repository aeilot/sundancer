#!/bin/sh
# Run only in a snapshot containing this script and a reviewed project/.
# The worker owner chooses the permitted suite in the grant.
set -eu
test "$#" = 1
cd project
case "$1" in
    python)
        python3 -B - <<'PY'
import sys
import unittest


class Result(unittest.TextTestResult):
    # A platform may discover every test and skip the entire suite.
    passed = False

    def addSuccess(self, test):
        self.passed = True
        super().addSuccess(test)


suite = unittest.defaultTestLoader.discover("tests")
if suite.countTestCases() == 0:
    sys.exit("No tests discovered")
result = unittest.TextTestRunner(verbosity=2, resultclass=Result).run(suite)
if not result.wasSuccessful():
    sys.exit(1)
if not result.passed:
    sys.exit("No Python tests passed on this worker")
PY
        ;;
    cargo)
        cargo test --locked --offline --workspace
        ;;
    shell)
        /bin/sh -eu tests/check.sh
        ;;
    *)
        echo "Choose python, cargo or shell" >&2
        exit 2
        ;;
esac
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
printf '{"suite":"%s","os":"%s","arch":"%s","passed":true}\n' \
    "$1" "$system" "$arch" > "$SUNDANCER_OUTPUT_DIR/ci.json"
