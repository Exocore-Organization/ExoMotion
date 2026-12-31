"""Install identity by official release tag; historical Android packages are immutable."""
import re

MIGRATION = (1, 1, 9)
LEGACY_PACKAGE = "com.exomotion"
CURRENT_PACKAGE = "org.exocore.exomotion"

def version(tag):
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise ValueError(f"Invalid release tag: {tag!r}")
    return tuple(map(int, tag[1:].split(".")))

def package_for_tag(tag, variant="release"):
    if variant not in ("release", "debug"):
        raise ValueError("Invalid APK variant")
    package = CURRENT_PACKAGE if version(tag) >= MIGRATION else LEGACY_PACKAGE
    return package + (".debug" if variant == "debug" else "")

def compatible_apk_tags(old, new):
    return package_for_tag(old) == package_for_tag(new)

if __name__ == "__main__":
    import sys
    if len(sys.argv) != 3:
        raise SystemExit("usage: android-identity.py OLD_TAG NEW_TAG")
    sys.exit(0 if compatible_apk_tags(sys.argv[1], sys.argv[2]) else 1)
