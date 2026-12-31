#!/usr/bin/env bash
# Personal library only. Never invoked by packaging, cargo build or CI.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
dest=${EXOMOTION_PROJECTS_DIR:-"$HOME/exocore/ExoMotion"}
usage() {
    echo "Usage: bash scripts/local-thumbnails.sh [source-directory | --android-debug | --android-release]"
}
if (( $# > 1 )); then usage >&2; exit 2; fi
case "${1:-}" in
    --help|-h) usage; exit ;;
    --android-debug|--android-release)
        # Transfer only on an explicit request. The two APKs use different
        # getExternalFilesDir() libraries. Never stage files in public storage.
        file=effect-thumbnails.local
        pack="$dest/$file"
        if [[ ! -f "$pack" || -L "$pack" || $(head -c 8 "$pack") != EXOTILE1 ]]; then
            echo "Run bash scripts/local-thumbnails.sh to prepare your own pack first." >&2
            exit 1
        fi
        id=org.exocore.exomotion
        if [[ $1 == --android-debug ]]; then id+=.debug; fi
        folder="/sdcard/Android/data/$id/files/exocore/ExoMotion"
        serial=$(adb get-serialno)
        export ANDROID_SERIAL="$serial"
        adb get-state >/dev/null
        if ! adb shell "pm path $id" | grep -q '^package:' || ! adb shell "test -d $folder"; then
            echo "Install and open $id once. The Android library must be accessible to ADB." >&2
            exit 1
        fi
        checksum=$(sha256sum < "$pack")
        tmp="$folder/.$file.$$.part"
        trap 'adb shell "rm -f $tmp" >/dev/null 2>&1 || true' EXIT
        adb push "$pack" "$tmp"
        actual=$(adb shell "sha256sum $tmp")
        if [[ ${actual%% *} != "${checksum%% *}" ]]; then
            echo "Incomplete transfer. Keeping the existing icons." >&2
            exit 1
        fi
        adb shell "test ! -d $folder/$file && mv -f $tmp $folder/$file"
        trap - EXIT
        echo "Verified $id thumbnails. Restart the app to load the index."
        exit ;;
    -*) usage >&2; exit 2 ;;
esac
src=${1:-"$PWD/../alight-motion-docs-main/decompiled_apk/assets/effects/thumb"}
python3 scripts/check-effect-webp.py "$src"
cargo run --locked -j 2 -p exomotion-tools --example local_thumbnails -- \
    "$src" target/effect-audit/webp-bindings.json "$dest"
