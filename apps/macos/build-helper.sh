#!/bin/sh
# Build and embed the matching CLI, including its supervisor entry point.
set -eu
cd "$SRCROOT/../.."
dest="$TARGET_BUILD_DIR/$CONTENTS_FOLDER_PATH/Helpers"
mkdir -p "$dest"
if [ "$CONFIGURATION" = Release ] && [ -n "${SUNDANCER_RELEASE_CLI:-}" ]; then
    # Release packaging supplies the already signed, verified native kit.
    # Keep those exact bytes so the CLI and app can be checked together.
    install -m 755 "$SUNDANCER_RELEASE_CLI" "$dest/sundancer"
    exit 0
fi

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH"
profile=dev
output=debug
if [ "$CONFIGURATION" = Release ]; then
    profile=release
    output=release
fi
# Cargo's C dependencies also need the SDK when built under Xcode, where
# clang isn't necessarily the /usr/bin shim that infers the sysroot.
SDKROOT="$(/usr/bin/xcrun --sdk macosx --show-sdk-path)"
export SDKROOT
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}"
export CFLAGS="-isysroot $SDKROOT"
target_dir="${CARGO_TARGET_DIR:-target}"
cargo build --locked -p sundancer-cli --profile "$profile" --target-dir "$target_dir"
install -m 755 "$target_dir/$output/sundancer" "$dest/sundancer"
if [ "$CODE_SIGNING_ALLOWED" != NO ]; then
    /usr/bin/codesign --force --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" --timestamp=none "$dest/sundancer"
fi
