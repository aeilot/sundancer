#!/bin/sh
# M2 two-node demo on an isolated Docker network. Run from the repository root:
#   sh dev/m2/demo.sh            # build, run, verify, then remove the containers
#   KEEP=1 sh dev/m2/demo.sh     # leave the containers running for inspection
#
# Topology: "mac" hosts the controller (/tmp/ctl, fleet owner) and a worker
# (/tmp/node). "arch" hosts the second worker. Each worker approves only the
# example script and one partition. No model, API key or internet access.
set -eu

PROJECT=sundancer-m2-lab
TARGET=${SUNDANCER_TARGET:-aarch64-unknown-linux-musl}
export SUNDANCER_BIN="${SUNDANCER_BIN:-$PWD/target/$TARGET/debug/sundancer}"
C="docker compose -f dev/m2/compose.yaml -p $PROJECT"

step() { printf '\n== %s\n' "$*"; }
fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }
# x SERVICE HOME ARGS...: run the CLI inside a container with a given home.
x() { svc=$1 home=$2; shift 2; $C exec -T -e SUNDANCER_HOME="$home" "$svc" sundancer "$@"; }
serve() {
    svc=$1 home=$2 port=$3
    $C exec -d -e SUNDANCER_HOME="$home" "$svc" \
        sh -c "exec sundancer node serve --bind 0.0.0.0:$port > $home.serve.log 2>&1"
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        $C exec -T "$svc" sh -c "test -s $home.serve.log" 2>/dev/null && break
        sleep 0.3
    done
    $C exec -T "$svc" cat "$home.serve.log"
}
remote() { peer=$1 via=$2; shift 2; x mac /tmp/ctl remote --to "$peer" --via "$via" "$@"; }

step "build static Linux binary ($TARGET)"
if [ -z "${SKIP_BUILD:-}" ]; then
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER:-aarch64-linux-musl-gcc} \
    CC_aarch64_unknown_linux_musl=${CC_aarch64_unknown_linux_musl:-aarch64-linux-musl-gcc} \
        cargo build --locked --target "$TARGET" -p sundancer-cli
fi
test -x "$SUNDANCER_BIN" || fail "missing $SUNDANCER_BIN"

step "start two containers on an internal network"
$C up -d --force-recreate --wait
[ -z "${KEEP:-}" ] && trap '$C down --timeout 1 >/dev/null 2>&1' EXIT
$C exec -T arch sh -c '! grep -q "^eth0	00000000" /proc/net/route' || fail "arch has a default route"

step "identities"
CTL=$(x mac /tmp/ctl node id)
MAC=$(x mac /tmp/node node id)
ARCH=$(x arch /tmp/node node id)
printf 'ctl  %s\nmac  %s\narch %s\n' "$CTL" "$MAC" "$ARCH"

step "pair both workers with the controller (one-time invitations)"
serve mac /tmp/ctl 7401
for pair in "mac $MAC" "arch $ARCH"; do
    set -- $pair
    invite=$(x mac /tmp/ctl fleet invite --for "$2" --ttl 60)
    printf '%s\n' "$invite" | x "$1" /tmp/node fleet join --via mac:7401 >/dev/null
    if printf '%s\n' "$invite" | x "$1" /tmp/node fleet join --via mac:7401 >/dev/null 2>&1; then
        fail "a used invitation was accepted twice"
    fi
done
x mac /tmp/ctl fleet members

step "workers serve; membership alone runs nothing"
serve mac /tmp/node 7400
serve arch /tmp/node 7400
step "find the paired worker by identity before any explicit route is cached"
x mac /tmp/ctl remote --to "$ARCH" ping
peers=$(x arch /tmp/node node discover --seconds 5)
printf '%s\n' "$peers" | grep -q "$CTL" || fail "no controller found via mDNS"
printf '%s\n' "$peers" | grep -q "$MAC" || fail "no mac worker found via mDNS"
SUBMIT="submit --mission m1 --grant g1"
if remote "$ARCH" arch:7400 $SUBMIT --task even --attempt even-1 -- even 2>/dev/null; then
    fail "ran without a grant"
fi

step "each worker approves the script, one partition and a 60 s limit"
x mac /tmp/node grant add --id g1 --peer "$CTL" --mission m1 --script /examples/squares.sh \
    --interpreter /bin/sh --arg odd --timeout 60 >/dev/null
x arch /tmp/node grant add --id g1 --peer "$CTL" --mission m1 --script /examples/squares.sh \
    --interpreter /bin/sh --arg even --timeout 60 >/dev/null
if remote "$MAC" mac:7400 $SUBMIT --task even --attempt x-1 -- even 2>/dev/null; then
    fail "mac accepted a partition outside its grant"
fi

step "submit half of the samples to each worker, then leave"
remote "$MAC" mac:7400 $SUBMIT --task odd --attempt odd-1 -- odd
FIRST=$(remote "$ARCH" arch:7400 $SUBMIT --task even --attempt even-1 -- even)
printf '%s\n' "$FIRST"

step "cut arch off the network for 3 s while its job runs"
$C exec -T arch sh -c 'test -n "$(ls /tmp/node/jobs)"' || fail "no job on arch"
docker network disconnect "${PROJECT}_lab" "$PROJECT-arch-1"
sleep 3
docker network connect --alias arch "${PROJECT}_lab" "$PROJECT-arch-1"

step "reconnect and replay the original request: still one job"
AGAIN=$(remote "$ARCH" arch:7400 $SUBMIT --task even --attempt even-1 -- even)
first_created=$(printf '%s' "$FIRST" | sed 's/.*"created_ms":\([0-9]*\).*/\1/')
again_created=$(printf '%s' "$AGAIN" | sed 's/.*"created_ms":\([0-9]*\).*/\1/')
[ "$first_created" = "$again_created" ] || fail "replay created another job"
if remote "$ARCH" arch:7400 $SUBMIT --task even --attempt even-1 -- odd 2>/dev/null; then
    fail "changed attempt accepted"
fi
[ "$(x arch /tmp/node job list | wc -l | tr -d ' ')" = 1 ] || fail "arch has more than one job"

step "wait and fetch verified results"
remote "$MAC" mac:7400 wait --mission m1 --attempt odd-1 --timeout 30 >/dev/null
remote "$ARCH" arch:7400 wait --mission m1 --attempt even-1 --timeout 30 >/dev/null
remote "$MAC" mac:7400 fetch --mission m1 --attempt odd-1 --into /tmp/results
remote "$ARCH" arch:7400 fetch --mission m1 --attempt even-1 --into /tmp/results

# Informational: LAN discovery finds candidates only; identity comes from the handshake.
# A listener advertises a few seconds after it starts, so look once it has settled.
printf 'mDNS candidates seen from arch: '
x arch /tmp/node node discover --seconds 6 | grep -o '"endpoint":"[0-9a-f]\{8\}' | cut -d'"' -f4 | tr '\n' ' '; echo
step "merge: every sample 1..10 exactly once"
MERGED=$($C exec -T mac sh -c 'tail -q -n +2 /tmp/results/squares-odd.csv /tmp/results/squares-even.csv | sort -t, -k1,1n')
printf '%s\n' "$MERGED"
EXPECTED=$(i=1; while [ $i -le 10 ]; do printf '%d,%d\n' $i $((i * i)); i=$((i + 1)); done)
[ "$MERGED" = "$EXPECTED" ] || fail "merged samples differ"

step "local records on each worker"
x mac /tmp/node job list
x arch /tmp/node job events "$(x arch /tmp/node job list --json | sed 's/.*"id":"\([^"]*\)".*/\1/')"

printf '\nM2 Docker demo passed.\n'
