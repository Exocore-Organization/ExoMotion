#!/usr/bin/env bash
# Generate and verify incremental Android + desktop updates from exact release artifacts.
# Usage: bash scripts/generate-release-deltas.sh vOLD vNEW OLD_OFFICIAL_DIR NEW_OFFICIAL_DIR
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
if [[ "${1:-}" == --multi ]]; then
    shift
    export PYTHONDONTWRITEBYTECODE=1
    exec python3 "$root/scripts/multi-release-deltas.py" "$@"
fi
if [[ $# -ne 4 ]]; then
    echo "Usage: $0 vOLD vNEW OLD_OFFICIAL_DIR NEW_OFFICIAL_DIR" >&2
    echo "       $0 --multi vNEW NEW_OFFICIAL_DIR [--last 3] [--include vOLD] [--execute]" >&2
    exit 2
fi
old=$1
new=$2
old_dir=$(cd "$3" && pwd)
new_dir=$(cd "$4" && pwd)
[[ "$old_dir" != "$new_dir" ]] || { echo "Use separate official release directories" >&2; exit 2; }
cd "$root"
generator=${EXOMOTION_DELTA_GENERATOR:-}
if [[ -z "$generator" ]]; then
    cargo build --locked --release -p exomotion-tools --bin exodelta
    generator="${CARGO_TARGET_DIR:-$root/target}/release/exodelta"
fi
[[ -x "$generator" ]] || { echo "Missing exodelta generator: $generator" >&2; exit 2; }
# APKs must be the final signed artifacts, never CI's unsigned APKs.
android_tools=()
if [[ -n "${EXOMOTION_ANDROID_BUILD_TOOLS:-}" ]]; then
    android_tools=(--apksigner "$EXOMOTION_ANDROID_BUILD_TOOLS/apksigner" --aapt2 "$EXOMOTION_ANDROID_BUILD_TOOLS/aapt2")
fi
export PYTHONDONTWRITEBYTECODE=1
if python3 scripts/android_identity.py "$old" "$new"; then
    python3 scripts/generate-apk-deltas.py --from-tag "$old" --to-tag "$new" \
        --old-dir "$old_dir" --new-dir "$new_dir" --output-dir "$new_dir" \
        --generator "$generator" "${android_tools[@]}"
    python3 scripts/check-apk-deltas.py "$new" "$new_dir"
else
    echo "Android install identity changed: no cross-package delta; desktop deltas remain eligible."
fi
python3 scripts/desktop-deltas.py generate --old "$old" --new "$new" \
    --old-dir "$old_dir" --new-dir "$new_dir" --output "$new_dir" --generator "$generator"
python3 scripts/desktop-deltas.py verify --new "$new" --directory "$new_dir"
echo "All generated release deltas verified. Review the report and publish alongside full packages."
