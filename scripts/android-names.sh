# Public labels for ARM phone builds. Toolchain and ABI identifiers stay unchanged.
apk_label() {
    case "$1" in
        armv7) echo 32bit ;;
        arm64) echo 64bit ;;
        x86|x86_64) echo "$1" ;;
        *) echo "Unknown Android architecture $1" >&2; return 2 ;;
    esac
}
