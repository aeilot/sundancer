#!/bin/sh
# Run at the repository root. Uses a dedicated internal Compose project.
# KEEP=1 leaves the two lab containers up for inspecting the TUI on "mac".
set -eu
PROJECT=sundancer-m6-lab-$$
TARGET=${SUNDANCER_TARGET:-aarch64-unknown-linux-musl}
export SUNDANCER_BIN="${SUNDANCER_BIN:-$PWD/target/$TARGET/debug/sundancer}"
C="docker compose -f dev/m2/compose.yaml -p $PROJECT"
sundancer_on() { service=$1; shift; $C exec -T "$service" sundancer "$@"; }
lab_failure() { echo "FAIL $*" >&2; exit 1; }
start_node() {
    $C exec -d "$1" sh -c 'exec sundancer node serve --bind 0.0.0.0:7400 --slots default=1 > /tmp/serve.log 2>&1'
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        $C exec -T "$1" test -s /tmp/node/runtime/control.json && return
        sleep 0.3
    done
    $C exec -T "$1" cat /tmp/serve.log
    lab_failure "node did not start"
}
if [ -z "${SKIP_BUILD:-}" ]; then
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER:-aarch64-linux-musl-gcc} \
    CC_aarch64_unknown_linux_musl=${CC_aarch64_unknown_linux_musl:-aarch64-linux-musl-gcc} \
        cargo build --locked --target "$TARGET" -p sundancer-cli
fi
test -x "$SUNDANCER_BIN" || lab_failure "missing $SUNDANCER_BIN"
echo "Compose project $PROJECT"
[ -n "${KEEP:-}" ] || trap '$C down --timeout 1 >/dev/null 2>&1' EXIT
$C up -d --wait
MAC=$(sundancer_on mac node id)
ARCH=$(sundancer_on arch node id)
start_node mac
sundancer_on mac fleet invite --for "$ARCH" | sundancer_on arch fleet join > /dev/null
start_node arch
echo "Paired. Looking up the worker by identity."
sundancer_on mac remote --to "$ARCH" ping
for service in mac arch; do
    sundancer_on "$service" grant add --id cpu --peer "$MAC" --mission compare --timeout 60 \
        --script /examples/throughput.sh --interpreter /bin/sh --arg 1..10 \
        --output benchmark.json --max-runs 50 >/dev/null
done
sundancer_on mac mission create --id compare --member "$ARCH"
run_matrix() {
    sundancer_on mac matrix run --id trial --mission compare --param mib=1..10 --repeats 5 \
        --each-target --target "$MAC:cpu" --target "$ARCH:cpu" --expect benchmark.json \
        --max-attempts 1 --concurrency 2 --per-device 1 --into /tmp/results "$@"
}
run_matrix --plan | python3 -c 'import json,sys
p=json.load(sys.stdin)
assert p["samples"] == p["max_executions"] == 100 and p["model_calls"] == 0 and p["replicated"]
assert len({g["digest"] for g in p["programs"].values()}) == 1
print("100 samples, two devices, identical approved script, 0 model calls planned")'
run_matrix --detach
assignments() { sundancer_on mac mission status compare | python3 -c 'import json,sys; print(len(json.load(sys.stdin)["assignments"]))'; }
i=0
until sundancer_on arch job list | grep -q running; do
    i=$((i+1))
    if [ "$i" -ge 35 ]; then sundancer_on mac matrix status trial; sundancer_on mac job logs matrix-trial --stderr; lab_failure "no running job"; fi
    sleep 0.3
done
echo "Disconnecting arch while a committed job is running."
docker network disconnect "${PROJECT}_lab" "$PROJECT-arch-1"
sleep 2
before=$(assignments)
sleep 4
after=$(assignments)
test "$before" = "$after" || lab_failure "minority committed new assignments"
sundancer_on arch job list | grep -q succeeded || lab_failure "committed work did not finish offline"
echo "No new commits during partition ($after). Worker finished its existing job."
docker network connect --alias arch "${PROJECT}_lab" "$PROJECT-arch-1"
i=0
until $C exec -T mac test -f /tmp/results/summary.json; do
    i=$((i+1))
    if [ "$i" -ge 120 ] || sundancer_on mac job status matrix-trial | grep -Eq 'failed|unknown|cancelled'; then
        sundancer_on mac matrix status trial
        sundancer_on mac job logs matrix-trial --stderr
        lab_failure "controller stopped or timed out"
    fi
    if [ $((i%5)) = 1 ]; then
        sundancer_on mac matrix status trial | python3 -c 'import json,sys
s=json.load(sys.stdin)
print("Verified",s["valid"],"/",s["tasks"],"  attempts",s["attempts"],"  blocked",s["blocked"])'
    fi
    sleep 2
done
sundancer_on mac matrix report trial | python3 dev/m6/verify.py "$MAC" "$ARCH"
sundancer_on mac matrix status trial | python3 -c 'import json,sys
s=json.load(sys.stdin)
assert any(e.get("cursor") and e["device"]==sys.argv[1] for e in s["recent"]), "no remote event cursor"
print("Remote progress cursor persisted.")' "$ARCH"
test "$(assignments)" -eq 100 || lab_failure "wrong number of committed assignments"
for service in mac arch; do
    sundancer_on "$service" quota show | python3 -c 'import json,sys
q=json.load(sys.stdin)
assert q["requests"]["attempts"] == q["turns"] == 0'
    test "$(sundancer_on "$service" job list | grep -c '^r-')" -eq 50 || lab_failure "expected 50 jobs on $service"
done
echo "M6 Compose acceptance passed."
