"""Check the actual machine type of every ELF library in a single-ABI APK."""
import argparse
from pathlib import Path
import struct
from zipfile import ZipFile


# Expected ELF class and e_machine, independent of the library path.
TARGETS = {"armeabi-v7a": (1, 40), "arm64-v8a": (2, 183),
           "x86": (1, 3), "x86_64": (2, 62)}


def verify(apk, abi, local_only):
    expected = {f"lib/{abi}/libexomotion_app.so"}
    if not local_only:
        expected.add(f"lib/{abi}/libcloudflared.so")
    with ZipFile(apk) as archive:
        entries = [item for item in archive.infolist() if item.filename.endswith(".so")]
        actual = [item.filename for item in entries]
        if sorted(actual) != sorted(expected):
            raise SystemExit(f"{apk} expected {sorted(expected)}, found {actual}")
        for entry in entries:
            with archive.open(entry) as library:
                header = library.read(20)
            if len(header) != 20 or header[:4] != b"\x7fELF" or header[5:7] != b"\x01\x01":
                raise SystemExit(f"{apk} invalid little-endian ELF in {entry.filename}")
            kind, machine = struct.unpack_from("<HH", header, 16)
            if kind != 3 or (header[4], machine) != TARGETS[abi]:
                raise SystemExit(f"{apk} wrong ELF type or processor in {entry.filename}")
            print(f"{apk.name} verified {entry.filename} (ELF{32 * header[4]})")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apk", type=Path)
    parser.add_argument("abi", choices=TARGETS)
    parser.add_argument("--local-only", action="store_true")
    options = parser.parse_args()
    verify(options.apk, options.abi, options.local_only)
