#!/usr/bin/env bash
# Build test installers without signing a public release, tagging or pushing.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/android-names.sh
arch=arm64
setup=()
variant=debug
tests=true
apk=true
deb=true
for option in "$@"; do
    case "$option" in
        --arch=32bit) arch=armv7 ;;
        --arch=64bit) arch=arm64 ;;
        --arch=arm64|--arch=armv7|--arch=x86|--arch=x86_64|--arch=all) arch=${option#*=} ;;
        --optimized-debug) variant=optimized-debug ;;
        --setup) setup=(--setup) ;;
        --no-test) tests=false ;;
        --apk-only) deb=false ;;
        --deb-only) apk=false ;;
        --test-only) apk=false; deb=false ;;
        --help|-h)
            echo 'bash scripts/preview.sh [--optimized-debug] [--setup] [--arch=32bit|64bit|arm64|armv7|x86|x86_64|all] [--apk-only|--deb-only|--test-only] [--no-test]'
            echo 'Defaults to workspace tests, an ARM64 debug APK and a native Linux DEB in target/dist/preview.'
            echo 'Use --optimized-debug for an optimized Android preview signed with the debug key.'
            exit 0 ;;
        *) echo "Unknown option $option. Use --help." >&2; exit 2 ;;
    esac
done
if ! "$apk" && ! "$deb" && ! "$tests"; then echo "No task selected." >&2; exit 2; fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
if "$tests"; then cargo --config profile.test.package.exomotion-app.debug=0 test --locked --workspace -- --test-threads=2; fi
if ! "$apk" && ! "$deb"; then exit 0; fi
out=target/dist/preview
if [[ ${EXOMOTION_LOCAL_ONLY:-0} == 1 ]]; then out+=/local-only; fi
mkdir -p "$out"
failed=()
if "$apk"; then
    bash scripts/package-apk.sh --preview "--$variant" "--arch=$arch" "${setup[@]}" || failed+=(APK)
fi
if "$deb"; then bash scripts/package-deb.sh --preview || failed+=(DEB); fi
# Only report the requested installers. Older packages can remain alongside them.
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml)
checker="$PWD/scripts/check-effect-package.py"
art_args=()
candidate="${EXOMOTION_PROJECTS_DIR:-$HOME/exocore/ExoMotion}/effect-thumbnails.local"
if [[ "$variant" == optimized-debug && -z ${CI:-} && -f "$candidate" && ! -L "$candidate" ]]; then
    art_args=(--personal-preview "$(realpath "$candidate")")
fi
cd "$out"
files=()
if "$apk"; then
    cpus=("$arch")
    if [[ $arch == all ]]; then cpus=(arm64 armv7 x86 x86_64); fi
    for cpu in "${cpus[@]}"; do files+=("ExoMotion-$(apk_label "$cpu")-$variant.apk"); done
fi
if "$deb"; then files+=("exomotion_${version}-1_$(dpkg --print-architecture).deb"); fi
if (( ${#failed[@]} )); then
    echo "Build failed for ${failed[*]}. Earlier installers may still be in this folder." >&2
    exit 1
fi
python3 "$checker" "${art_args[@]}" "${files[@]}"
tmp=$(mktemp .checksums.XXXXXXXX)
trap 'rm -f "$tmp"' EXIT
sha256sum -- "${files[@]}" > "$tmp"
sha256sum -c "$tmp"
mv "$tmp" SHA256SUMS
echo "Preview folder $PWD"
