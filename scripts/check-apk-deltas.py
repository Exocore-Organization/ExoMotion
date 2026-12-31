#!/usr/bin/env python3
"""Validate explicitly selected delta release assets against current APKs."""
import hashlib
import json
import re
import struct
import sys
from pathlib import Path
from android_identity import compatible_apk_tags

def sha(path):
    h = hashlib.sha256()
    with path.open("rb") as inp:
        for buf in iter(lambda: inp.read(64*1024), b""):
            h.update(buf)
    return h.hexdigest()

def check(tag, directory):
    version = r"v[0-9]+\.[0-9]+\.[0-9]+"
    if not re.fullmatch(version, tag):
        raise ValueError("Invalid target tag")
    seen = set()
    manifests = sorted(directory.glob(f"APK-DELTAS-*-to-{tag}-*.json"))
    if not manifests:
        raise ValueError("No verified generated delta manifest for target tag")
    for manifest in manifests:
        match = re.fullmatch(f"APK-DELTAS-({version})-to-{re.escape(tag)}-(release|debug)[.]json", manifest.name)
        if not match or manifest.is_symlink() or manifest.stat().st_size > 65536:
            raise ValueError("Invalid delta manifest")
        source, variant = match.groups()
        if not compatible_apk_tags(source, tag):
            raise ValueError("Cross-package APK delta is not installable")
        data = json.loads(manifest.read_text())
        if data.get("format") != "EXODLT01" or not isinstance(data.get("deltas"), list) or len(data["deltas"]) > 4:
            raise ValueError("Invalid delta manifest content")
        manifest_names = []
        for row in data["deltas"]:
            label = {"armeabi-v7a": "32bit", "arm64-v8a": "64bit", "x86": "x86", "x86_64": "x86_64"}[row["abi"]]
            if (row["baseTag"], row["targetTag"], row["variant"]) != (source, tag, variant):
                raise ValueError("Wrong delta version or variant")
            for key in ("baseSha256", "targetSha256", "patchSha256"):
                if not re.fullmatch("[a-f0-9]{64}", row[key]):
                    raise ValueError("Invalid delta SHA-256")
            for key in ("baseSize", "targetSize", "patchSize"):
                if type(row[key]) is not int or not 0 < row[key] <= 256*1024*1024:
                    raise ValueError("Invalid delta size")
            apk = directory / f"ExoMotion-{label}-{variant}.apk"
            name = f"{apk.stem}-{source}-to-{tag}-{row['baseSha256']}.exodelta"
            if name != row["patchName"] or name in seen:
                raise ValueError("Invalid or duplicate delta name")
            patch = directory / name
            if patch.is_symlink() or apk.is_symlink() or patch.stat().st_size != row["patchSize"] or apk.stat().st_size != row["targetSize"]:
                raise ValueError("Delta/target file size mismatch")
            if row["patchSize"] > row["targetSize"] * 9 // 10 or sha(patch) != row["patchSha256"] or sha(apk) != row["targetSha256"]:
                raise ValueError("Delta/target digest or savings mismatch")
            with patch.open("rb") as stream:
                if stream.read(8) != b"EXODLT01" or struct.unpack(">QQ", stream.read(16)) != (row["baseSize"], row["targetSize"]) or stream.read(32).hex() != row["baseSha256"] or stream.read(32).hex() != row["targetSha256"]:
                    raise ValueError("Delta header mismatch")
                # Validate command framing even without old APK; independent
                # full reconstruction with the base is required by the generator.
                count = ops = 0
                while True:
                    op = stream.read(1)
                    if op == b"\xff":
                        if count != row["targetSize"] or stream.read(1):
                            raise ValueError("Invalid delta termination")
                        break
                    ops += 1
                    if op not in (b"\0", b"\1") or ops > 262144:
                        raise ValueError("Invalid delta operation")
                    offset = struct.unpack(">Q", stream.read(8))[0] if op == b"\0" else 0
                    length = struct.unpack(">I", stream.read(4))[0]
                    if not 0 < length <= row["targetSize"] - count or (op == b"\0" and (offset > row["baseSize"] or length > row["baseSize"] - offset)):
                        raise ValueError("Delta operation outside bounds")
                    if op == b"\1":
                        if stream.tell() + length >= row["patchSize"]:
                            raise ValueError("Truncated literal")
                        stream.seek(length, 1)
                    count += length
            seen.add(name)
            manifest_names.append(name)
        for name in manifest_names:
            print(name)
        print(manifest.name)

if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: check-apk-deltas.py TARGET_TAG DIST_DIR")
    check(sys.argv[1], Path(sys.argv[2]))
