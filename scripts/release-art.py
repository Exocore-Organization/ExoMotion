"""Attach or check the installer-only WebP pack before signing and publishing."""
import argparse
import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import zipfile

# Permission applies to this exact pack in installers, never arbitrary local art.
DIGEST = "f619f1ce4d6f607e4554751bb3cc9d04e474a50d4acc9691e89c7ed278b2b41d"
KEY = "assets/exomotion/effect-thumbnails.pack"


def verify(file):
    with zipfile.ZipFile(file) as archive:
        if archive.namelist().count(KEY) != 1 or any(
                Path(n).name == "effect-thumbnails.local" for n in archive.namelist()):
            raise SystemExit(f"{file} needs exactly one approved thumbnail pack")
        entry = archive.getinfo(KEY)
        if entry.compress_type != zipfile.ZIP_STORED or entry.file_size != 25360750:
            raise SystemExit(f"Invalid size or non-seekable WebP pack in {file}")
        with archive.open(KEY) as stream:
            digest = hashlib.sha256()
            for chunk in iter(lambda: stream.read(262144), b""):
                digest.update(chunk)
        if digest.hexdigest() != DIGEST:
            raise SystemExit(f"Unexpected artwork in {file}")


def attach(file, pack):
    # The input is a staged, pre-signing copy, never the original build.
    with zipfile.ZipFile(file, "a") as archive:
        if KEY in archive.namelist():
            raise SystemExit(f"{file} already contains artwork")
        archive.write(pack, KEY, compress_type=zipfile.ZIP_STORED)
    verify(file)


def process(file, pack, out):
    with tempfile.TemporaryDirectory() as temp:
        tree = Path(temp) / "root"
        deb = file.suffix == ".deb"
        if deb:
            subprocess.run(["dpkg-deb", "-R" if pack else "-x", file, tree], check=True)
            binary = tree / "usr/bin/exomotion"
        else:
            binary = file
        if not pack:
            verify(binary)
        else:
            dest = out / file.name
            if dest.resolve() == file.resolve() or dest.is_symlink():
                raise SystemExit("Choose a separate staging directory")
            if deb:
                attach(binary, pack)
                control = tree / "DEBIAN/control"
                size = subprocess.check_output(["du", "-sk", tree / "usr"]).split()[0].decode()
                control.write_text(re.sub(r"(?m)^Installed-Size: \d+$", f"Installed-Size: {size}",
                                          control.read_text()))
                subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "-z5", "--build",
                                tree, dest], check=True)
            else:
                shutil.copyfile(file, dest)
                attach(dest, pack)
                if file.suffix == ".apk":
                    # Alignment must be restored before signing the staged APK.
                    aligned = dest.with_suffix(".aligned.apk")
                    subprocess.run([args.zipalign, "-P", "16", "-f", "4", dest, aligned], check=True)
                    aligned.replace(dest)
                    verify(dest)
        print(f"Verified release WebPs in {file.name}", flush=True)


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--pack", type=Path)
parser.add_argument("--out", type=Path)
parser.add_argument("--zipalign", default="zipalign")
parser.add_argument("files", nargs="+", type=Path)
args = parser.parse_args()
if bool(args.pack) != bool(args.out):
    parser.error("--pack and --out must be specified together")
if args.pack:
    if args.pack.stat().st_size != 25360750 or hashlib.sha256(args.pack.read_bytes()).hexdigest() != DIGEST:
        parser.error("The pack does not match the approved installer artwork")
    args.out.mkdir(parents=True, exist_ok=True)
for item in args.files:
    process(item, args.pack, args.out)
