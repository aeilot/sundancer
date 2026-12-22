#!/bin/sh
# npm links the launcher into a bin directory. Resolve it before looking up
# the bundled executable. exec preserves the terminal and process ID.
set -eu
self=$0
while [ -L "$self" ]; do
    target=$(readlink "$self")
    case "$target" in
        /*) self=$target ;;
        *)  self=$(dirname "$self")/$target ;;
    esac
done

case "$(uname -s)/$(uname -m)" in
    Darwin/arm64)          kit=macos-arm64 ;;
    Linux/aarch64|Linux/arm64) kit=linux-arm64 ;;
    Linux/x86_64)          kit=linux-x86_64 ;;
    *) echo 'Sundancer requires Apple Silicon or Linux on x86-64 or ARM64.' >&2; exit 1 ;;
esac
# Keep the worker's launch path stable across npm prefixes. Resolve in a
# subshell so the CLI still starts in the user's project directory.
package=$(CDPATH='' cd -P "$(dirname "$self")" && pwd -P)
exec "$package/native/$kit" "$@"
