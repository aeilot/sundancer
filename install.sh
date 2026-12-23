#!/bin/sh
# Download one official Sundancer binary. Keep the call last so a truncated
# pipe cannot start the installation in the middle of a download.
install_sundancer() (
    set -eu
    umask 077
    fail() { printf 'sundancer: %s\n' "$*" >&2; exit 1; }
    fetch() {
        curl -q --proto '=https' --proto-redir '=https' -fsSL --retry 2 \
            --connect-timeout 15 --max-time 180 -o "$2" "$1" ||
            fail "Could not download $1"
    }

    prefix=${HOME:+"$HOME/.local"}
    explicit=no
    replace=no
    version=
    while [ "$#" -gt 0 ]; do
        case "$1" in
            --prefix)
                [ "$#" -ge 2 ] || fail 'Expected --prefix /absolute/path'
                prefix=$2
                explicit=yes
                shift ;;
            --version)
                [ "$#" -ge 2 ] || fail 'Expected --version X.Y.Z'
                version=${2#v}
                case "$version" in ''|*[!0-9.]*) fail 'Expected --version X.Y.Z' ;; esac
                printf '%s\n' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' ||
                    fail 'Expected --version X.Y.Z'
                shift ;;
            --replace) replace=yes ;;
            -h|--help)
                printf '%s\n' 'Usage: sh install.sh [--prefix DIR] [--version X.Y.Z] [--replace]' \
                    'Installs the latest stable release in ~/.local/bin by default.' \
                    'Stop workers and close controllers before replacing an existing binary.'
                exit 0 ;;
            *) fail "Unknown option $1. Run with --help for usage." ;;
        esac
        shift
    done
    case "$prefix" in /*) ;; *) fail 'Set HOME or supply --prefix /absolute/path' ;; esac

    case "$(uname -s)/$(uname -m)" in
        Darwin/arm64|Darwin/aarch64) platform=macos-arm64 ;;
        Linux/x86_64|Linux/amd64) platform=linux-x86_64 ;;
        Linux/arm64|Linux/aarch64) platform=linux-arm64 ;;
        Darwin/x86_64) fail 'Use a native arm64 terminal on Apple Silicon. No Intel Mac build is available.' ;;
        *) fail 'Supported platforms are Apple Silicon Macs and Linux x86-64 or ARM64.' ;;
    esac
    for tool in curl tar mktemp awk; do
        command -v "$tool" >/dev/null 2>&1 || fail "Missing required tool: $tool"
    done
    if command -v sha256sum >/dev/null 2>&1; then
        checksum() { sha256sum < "$1"; }
    elif command -v shasum >/dev/null 2>&1; then
        checksum() { shasum -a 256 < "$1"; }
    else
        fail 'Install sha256sum or shasum to verify downloads.'
    fi

    bin=${prefix%/}/bin
    dest=$bin/sundancer
    current=$(command -v sundancer || :)
    if [ "$explicit" = no ] && [ -n "$current" ] && [ "$current" != "$dest" ]; then
        fail "Found $current. Use your current package manager or choose a separate --prefix."
    fi
    check_destination() {
        if [ -L "$dest" ] || { [ -e "$dest" ] && [ ! -f "$dest" ]; }; then
            fail "Refusing to replace a link or special file at $dest"
        fi
    }
    check_destination
    mkdir -p "$bin"
    tmp=$(mktemp -d "$bin/.sundancer.XXXXXXXX")
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 1' HUP INT TERM

    releases=https://github.com/aeilot/sundancer/releases
    route=latest/download
    if [ -n "$version" ]; then route=download/v$version; fi
    fetch "$releases/$route/SHA256SUMS" "$tmp/sums"
    # Bind both the version and the digest to one manifest entry. Fetch
    # the archive from that exact tag even if "latest" changes mid-install.
    entry=$(awk -v platform="$platform" '
        NF == 2 && $2 ~ ("^sundancer-[0-9]+[.][0-9]+[.][0-9]+-" platform "[.]tar[.]gz$") {
            count++
            if (length($1) == 64 && $1 ~ /^[0-9a-f]+$/) print $1, $2
            else exit 1
        }
        END { if (count != 1) exit 1 }
    ' "$tmp/sums") || fail "Expected one verified archive name for $platform"
    digest=${entry%% *}
    archive=${entry#* }
    resolved=${archive#sundancer-}
    resolved=${resolved%%-*}
    [ -z "$version" ] || [ "$version" = "$resolved" ] || fail 'Manifest version mismatch'
    printf 'Downloading Sundancer %s for %s\n' "$resolved" "$platform"
    fetch "$releases/download/v$resolved/$archive" "$tmp/bundle"
    actual=$(checksum "$tmp/bundle")
    [ "${actual%% *}" = "$digest" ] || fail 'SHA-256 mismatch'
    tar -xzOf "$tmp/bundle" "${archive%.tar.gz}/sundancer" > "$tmp/sundancer"
    chmod 755 "$tmp/sundancer"
    reported=$("$tmp/sundancer" --version)
    [ "$reported" = "sundancer $resolved" ] || fail 'Executable version mismatch'

    # Another installer may have populated the destination during the download.
    check_destination
    if [ -f "$dest" ] && [ -x "$dest" ] && cmp -s "$tmp/sundancer" "$dest"; then
        printf 'Sundancer %s is already installed at %s\n' "$resolved" "$dest"
    elif [ "$replace" = yes ]; then
        mv -f "$tmp/sundancer" "$dest"
        printf 'Installed %s at %s\n' "$reported" "$dest"
    else
        ln "$tmp/sundancer" "$dest" 2>/dev/null ||
            fail "Could not create $dest. For a reviewed upgrade, stop workers and use --replace."
        printf 'Installed %s at %s\n' "$reported" "$dest"
    fi
    if [ "$(command -v sundancer || :)" = "$dest" ]; then
        printf '%s\n' 'Run sundancer to start a new conversation.'
    elif [ "$explicit" = no ]; then
        printf '%s\n' 'To use Sundancer in this terminal, run' \
            "  export PATH=\"\$HOME/.local/bin:\$PATH\"" '  sundancer'
    else
        printf 'Add %s to the front of your PATH, or run %s directly.\n' "$bin" "$dest"
    fi
)

install_sundancer "$@"
