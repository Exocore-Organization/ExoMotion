#!/usr/bin/env python3
"""Generate optional, verified raw APK deltas; does not upload or sign anything."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile
import zipfile
from android_identity import package_for_tag, compatible_apk_tags

MAX_APK = 256 * 1024 * 1024
BUFSIZE = 64 * 1024
ROOT = Path(__file__).resolve().parents[1]
ABIS = {"32bit": "armeabi-v7a", "64bit": "arm64-v8a", "x86": "x86", "x86_64": "x86_64"}

def sha(path):
    h = hashlib.sha256()
    with path.open("rb") as inp:
        for chunk in iter(lambda: inp.read(BUFSIZE), b""):
            h.update(chunk)
    return h.hexdigest()

def run(*cmd):
    return subprocess.check_output([str(x) for x in cmd], text=True)

def inspect(path, tag, variant, abi, aapt, signer, pin):
    if not 0 < path.stat().st_size <= MAX_APK:
        raise ValueError(f"Unsupported APK size: {path}")
    out = run(signer, "verify", "--verbose", "--print-certs", path)
    cert = re.findall(r"^Signer #1 certificate SHA-256 digest: ([0-9a-f]{64})$", out, re.M)
    if len(cert) != 1 or "Number of signers: 1" not in out or (pin and cert[0] != pin):
        raise ValueError(f"Invalid signer: {path}")
    pkg = package_for_tag(tag, variant)
    version = tag[1:] + ("-debug" if variant == "debug" else "")
    badging = run(aapt, "dump", "badging", path)
    match = re.search(r"^package: name='([^']+)' versionCode='([0-9]+)' versionName='([^']+)'", badging, re.M)
    if not match or match[1] != pkg or match[3] != version:
        raise ValueError(f"Incorrect package/version: {path}")
    with zipfile.ZipFile(path) as archive:
        libs = [n for n in archive.namelist() if n.startswith("lib/") and n.endswith("/libexomotion_app.so")]
        if libs != [f"lib/{abi}/libexomotion_app.so"]:
            raise ValueError(f"Incorrect ABI: {path}")
    return cert[0], int(match[2])

def read_exact(inp, n):
    data = inp.read(n)
    if len(data) != n:
        raise ValueError("Truncated patch")
    return data

def verify_patch(base, patch, target, output):
    """Independent bounded streaming decoder, matching the Android wire format."""
    old_size, new_size = base.stat().st_size, target.stat().st_size
    h = hashlib.sha256()
    with base.open("rb") as src, patch.open("rb") as delta, output.open("xb") as dst:
        if read_exact(delta, 8) != b"EXODLT01":
            raise ValueError("Bad patch magic")
        if struct.unpack(">QQ", read_exact(delta, 16)) != (old_size, new_size):
            raise ValueError("Bad patch lengths")
        if read_exact(delta, 32).hex() != sha(base) or read_exact(delta, 32).hex() != sha(target):
            raise ValueError("Bad patch endpoint checksum")
        count = ops = 0
        while True:
            op = read_exact(delta, 1)[0]
            if op == 255:
                if count != new_size or delta.read(1):
                    raise ValueError("Bad patch termination")
                break
            ops += 1
            if ops > 262144 or op not in (0, 1):
                raise ValueError("Bad operation")
            offset = struct.unpack(">Q", read_exact(delta, 8))[0] if op == 0 else 0
            length = struct.unpack(">I", read_exact(delta, 4))[0]
            if not 0 < length <= new_size - count or (op == 0 and (offset > old_size or length > old_size - offset)):
                raise ValueError("Operation outside bounds")
            inp = src if op == 0 else delta
            if op == 0:
                src.seek(offset)
            count += length
            while length:
                chunk = read_exact(inp, min(length, BUFSIZE))
                h.update(chunk)
                dst.write(chunk)
                length -= len(chunk)
    if h.hexdigest() != sha(target):
        raise ValueError("Reconstructed APK differs from official target")

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--from-tag", required=True)
    parser.add_argument("--to-tag", required=True)
    parser.add_argument("--old-dir", type=Path, required=True)
    parser.add_argument("--new-dir", type=Path, required=True)
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--generator", type=Path, default=ROOT / "target/release/exodelta")
    android = Path(os.getenv("ANDROID_SDK_ROOT", os.getenv("ANDROID_HOME", str(Path.home() / "Android/Sdk"))))
    build_tools = android / "build-tools" / os.getenv("ANDROID_BUILD_TOOLS", "35.0.0")
    parser.add_argument("--apksigner", type=Path, default=build_tools / "apksigner")
    parser.add_argument("--aapt2", type=Path, default=build_tools / "aapt2")
    parser.add_argument("--variant", choices=["release", "debug"], default="release")
    parser.add_argument("--abi", choices=ABIS, action="append", help="Select one or more APK labels; default: all")
    parser.add_argument("--min-savings-percent",type=int,default=10)

    a = parser.parse_args()
    if not 10 <= a.min_savings_percent <= 99:
        parser.error("APK minimum savings must be 10..99 percent")
    def version(tag):
        if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
            parser.error("Use stable release tags, e.g. v1.1.3")
        return tuple(map(int, tag[1:].split(".")))
    if version(a.from_tag) >= version(a.to_tag):
        parser.error("Target version must be newer than installed version")
    if not compatible_apk_tags(a.from_tag, a.to_tag):
        parser.error("Android package identity changed: use a fresh full APK; no cross-package delta")
    pin = (ROOT / "packaging/android/release-cert.sha256").read_text().strip() if a.variant == "release" else None
    a.output_dir.mkdir(parents=True, exist_ok=True)
    manifest_name = f"APK-DELTAS-{a.from_tag}-to-{a.to_tag}-{a.variant}.json"
    if (a.output_dir / manifest_name).exists():
        parser.error("Manifest already exists; choose a new output directory.")
    rows = []
    with tempfile.TemporaryDirectory(prefix=".delta-", dir=a.output_dir) as temp:
        stage = Path(temp)
        for label in dict.fromkeys(a.abi or ABIS):
            abi=ABIS[label]
            apk = f"ExoMotion-{label}-{a.variant}.apk"
            base, target = a.old_dir / apk, a.new_dir / apk
            old_cert, old_code = inspect(base, a.from_tag, a.variant, abi, a.aapt2, a.apksigner, pin)
            new_cert, new_code = inspect(target, a.to_tag, a.variant, abi, a.aapt2, a.apksigner, pin)
            if old_cert != new_cert or new_code <= old_code:
                raise ValueError(f"Signer/versionCode mismatch: {apk}")
            base_sha, target_sha = sha(base), sha(target)
            name = f"{apk[:-4]}-{a.from_tag}-to-{a.to_tag}-{base_sha}.exodelta"
            patch = stage / name
            subprocess.run([str(a.generator), str(base), str(target), str(patch)], check=True)
            if patch.stat().st_size > target.stat().st_size * (100-a.min_savings_percent) // 100:
                patch.unlink()
                print(f"{abi}: no meaningful savings, full APK only")
                continue
            rebuilt = stage / "reconstructed.apk"
            verify_patch(base, patch, target, rebuilt)
            if inspect(rebuilt, a.to_tag, a.variant, abi, a.aapt2, a.apksigner, pin) != (new_cert, new_code):
                raise ValueError("Reconstructed APK signature mismatch")
            rebuilt.unlink()
            row = {"abi": abi, "variant": a.variant, "baseTag": a.from_tag, "targetTag": a.to_tag,
                   "baseSha256": base_sha, "baseSize": base.stat().st_size,
                   "targetSha256": target_sha, "targetSize": target.stat().st_size,
                   "patchName": name, "patchSha256": sha(patch), "patchSize": patch.stat().st_size}
            rows.append(row)
            print(f"{abi}: {row['patchSize']:,} / {row['targetSize']:,} bytes")
        # Commit only fully verified assets; no overwriting existing assets.
        (stage / manifest_name).write_text(json.dumps({"format": "EXODLT01", "deltas": rows}, indent=2) + "\n")
        for f in stage.iterdir():
            if (a.output_dir / f.name).exists():
                raise FileExistsError(a.output_dir / f.name)
        for f in stage.iterdir():
            # Same-filesystem exclusive hard-link avoids overwriting a concurrent
            # publication and only exposes fully verified asset bytes.
            os.link(f, a.output_dir / f.name)
        print(f"Verified {len(rows)} delta asset(s). No upload performed.")

if __name__ == "__main__":
    main()
