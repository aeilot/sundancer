# Fixed entry point inside a Linux container. All variable arguments are
# positional. No user text is parsed as shell syntax.
set -efu
umask 077
size=$1
seconds=$2
outputs=$3
interpreter=$4
shift 4
root=$(mktemp -d /tmp/sundancer.XXXXXXXX)
trap 'rm -rf -- "$root"' EXIT
cd "$root"
mkdir out
head -c "$size" > source
test "$(wc -c < source)" -eq "$size"
export HOME="$root" SUNDANCER_OUTPUT_DIR="$root/out" SUNDANCER_PROGRESS_FILE="$root/progress"
# A disconnected docker exec client does not stop the container. Retain
# stdin as a lifeline and stop only this invocation's process group.
exec 3<&0
cd out
setsid timeout -k 2 "$seconds" "$interpreter" "$root/source" "$@" </dev/null 3<&- >"$root/stdout" &
child=$!
(
    read -r _ <&3 || :
    kill -TERM -"$child" 2>/dev/null || kill -TERM "$child" 2>/dev/null || :
) &
watcher=$!
status=0
wait "$child" || status=$?
kill "$watcher" 2>/dev/null || :
wait "$watcher" 2>/dev/null || :
exec 3<&-
# Only approved names and stdout are transferred. No host mount or archive.
emit() {
    if test -f "$1" && ! test -L "$1"; then
        wc -c < "$1"
        cat "$1"
    else
        printf '%s\n' -1
    fi
}
tail -c 1048576 "$root/stdout" > "$root/log"
emit "$root/log"
for name in $outputs; do emit "./$name"; done
exit "$status"
