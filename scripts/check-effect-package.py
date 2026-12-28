"""Verify the native binary really embeds the current descriptors and thumbnails."""
from pathlib import Path
import argparse
import json
import mmap
import shutil
import subprocess
import tarfile
import tempfile
import zipfile

root = Path(__file__).resolve().parents[1]
assets = root / "shared/assets/effects"
keys = json.loads((assets / "index.json").read_text())
sources = [assets / f"{key}.json" for key in keys]
sources.extend(root / "app/assets" / filename for filename in ("effect-art.bin", "effect-motion.bin"))


def check_path(name):
    if Path(name).name == "effect-thumbnails.local":
        raise SystemExit(f"Private thumbnail pack found in installer at {name}")


def verify(label, stream):
    with mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as data:
        assert data[:4] == b"\x7fELF", label
        missing = [p.name for p in sources if data.find(p.read_bytes()) < 0]
        if missing:
            raise SystemExit(f"{label} is missing embedded files {missing}")
        print(f"{label} contains all {len(keys)} definitions and both still and animated artwork packs")


def verify_member(label, stream):
    with tempfile.TemporaryFile() as out:
        shutil.copyfileobj(stream, out, length=262144)
        out.flush()
        verify(label, out)


def check_apk_art(apk, file, pack):
    key = "assets/exomotion/effect-thumbnails.local"
    personal = pack and file.name.endswith(("-optimized-debug.apk", "-personal-release.apk"))
    for member in apk.namelist():
        if not personal or member != key:
            check_path(member)
    if not personal:
        return
    if apk.namelist().count(key) != 1 or apk.getinfo(key).compress_type != zipfile.ZIP_STORED:
        raise SystemExit(f"{file} must contain one seekable preview pack")
    with pack.open("rb") as expected, apk.open(key) as actual:
        while True:
            chunk = expected.read(262144)
            if chunk != actual.read(262144):
                raise SystemExit(f"{file} artwork differs from {pack}")
            if not chunk:
                break
    print(f"{file} verified personal artwork for private testing only")


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--personal-preview", type=Path, metavar="PACK")
parser.add_argument("files", nargs="+")
args = parser.parse_args()
for name in args.files:
    file = Path(name)
    if file.suffix == ".deb":
        found = False
        with subprocess.Popen(["dpkg-deb", "--fsys-tarfile", file], stdout=subprocess.PIPE) as proc:
            with tarfile.open(fileobj=proc.stdout, mode="r|") as archive:
                for item in archive:
                    check_path(item.name)
                    if item.isfile() and item.name.removeprefix("./") == "usr/bin/exomotion":
                        with archive.extractfile(item) as stream:
                            verify_member(f"{name} / {item.name}", stream)
                        found = True
            # Drain tar padding before waiting for dpkg-deb.
            while proc.stdout.read(262144):
                pass
            if proc.wait() or not found:
                raise SystemExit(f"Could not verify usr/bin/exomotion in {name}")
        continue
    if file.suffix != ".apk":
        with file.open("rb") as stream:
            verify(name, stream)
        continue
    with zipfile.ZipFile(file) as apk:
        check_apk_art(apk, file, args.personal_preview)
        libs = [p for p in apk.namelist() if p.startswith("lib/") and
                p.endswith(".so") and "cloudflared" not in p]
        assert libs, name
        for lib in libs:
            with apk.open(lib) as stream:
                verify_member(f"{name} / {lib}", stream)
