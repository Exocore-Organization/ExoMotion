#!/usr/bin/env python3
"""Offline regression through the public multi-base release script entrypoint."""
import hashlib
import json
import os
from pathlib import Path
import random
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
REPO = "https://github.com/Exocore-Organization/ExoMotion/releases/download"
NAME = "exomotion-linux-amd64"
TARGET = "v1.4.2"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def elf(payload):
    # Minimal architecture-correct synthetic fixture, never a real installer.
    header = bytearray(64)
    header[:6] = b"\x7fELF\x02\x01"
    header[18:20] = (62).to_bytes(2, "little")
    return header + payload


def row(tag, source, draft=False, prerelease=False):
    return {"tag_name": tag, "draft": draft, "prerelease": prerelease,
            "assets": [{"name": NAME, "size": source.stat().st_size,
                        "digest": "sha256:"+digest(source), "state": "uploaded",
                        "browser_download_url": f"{REPO}/{tag}/{NAME}"}]}


def invoke(*args, env=None, ok=True):
    result = subprocess.run(["bash", str(ROOT/"scripts/generate-release-deltas.sh"), "--multi", *map(str,args)],
                            cwd=ROOT, env=env, text=True, capture_output=True)
    if (result.returncode==0) != ok:
        raise AssertionError(f"Unexpected result {result.returncode}\n{result.stdout}\n{result.stderr}")
    return result.stdout + result.stderr


def main():
    if not os.environ.get("EXOMOTION_DELTA_GENERATOR"):
        raise SystemExit("Set EXOMOTION_DELTA_GENERATOR to the built Rust exodelta executable first")
    with tempfile.TemporaryDirectory(prefix="exo-multibase-test-") as tmp:
        root = Path(tmp)
        target = root/"new"
        target.mkdir()
        rng=random.Random(117)
        payload=rng.randbytes(512*1024)
        (target/NAME).write_bytes(elf(payload))
        rows=[]
        paths={}
        for tag, data in [
            ("v1.1.7", payload[:100000]+b"patch"+payload[100005:]),
            ("v1.3.1", payload[:200000]+b"fix!"+payload[200004:]),
            ("v1.2.0", rng.randbytes(len(payload))),
            ("v1.5.0", payload),
            ("v1.4.1", payload),
            ("v1.4.0", payload),
        ]:
            dir=root/tag
            dir.mkdir()
            source=dir/NAME
            source.write_bytes(elf(data))
            paths[tag]=dir
            rows.append(row(tag,source,draft=tag=="v1.4.1",prerelease=tag=="v1.4.0"))
        index=root/"releases.json"
        index.write_text(json.dumps(rows))
        selection=[TARGET,target,"--kind","linux-amd64","--last","1","--include","v1.2.0",
                   "--release-index", index,"--cache-dir",root/"cache"]
        for tag in ("v1.1.7","v1.2.0","v1.3.1"):
            selection += ["--base-dir",f"{tag}={paths[tag]}"]
        plan=invoke(*selection)
        assert plan.index("PLAN v1.1.7") < plan.index("PLAN v1.3.1")
        assert "PLAN v1.2.0" in plan and "v1.4.1" not in plan and "v1.4.0" not in plan and "v1.5.0" not in plan
        assert sorted(p.name for p in target.iterdir())==[NAME]
        generated=invoke(*selection,"--execute")
        assert "SKIP v1.2.0 desktop: no patch met savings threshold" in generated
        manifests=sorted(target.glob("DESKTOP-DELTAS-*.json"))
        assert len(manifests)==2
        for manifest in manifests:
            rows= json.loads(manifest.read_text())["deltas"]
            assert len(rows)==1
            r=rows[0]
            assert r["targetTag"]==TARGET
            assert r["baseTag"] in ("v1.1.7","v1.3.1")
            assert r["baseSha256"]==digest(paths[r["baseTag"]]/NAME)
            assert r["targetSha256"]==digest(target/NAME)
            assert r["patchSha256"]==digest(target/r["patchName"])
        before={p.name:digest(p) for p in target.iterdir()}
        rerun=invoke(*selection,"--execute")
        assert "EXISTS v1.1.7 desktop" in rerun
        assert before=={p.name:digest(p) for p in target.iterdir()}

        # Budget excludes an uncached base; offline mode cannot fetch it.
        clean=root/"clean"
        clean.mkdir()
        (clean/NAME).write_bytes(elf(payload))
        budget=invoke(TARGET,clean,"--release-index",index,"--no-anchors","--last","1",
                      "--kind","linux-i386","--max-download-mib","0")
        assert "missing or invalid final target" in budget
        budget=invoke(TARGET,clean,"--release-index",index,"--no-anchors","--last","1",
                      "--kind","linux-amd64","--max-download-mib","0")
        assert "exceed remaining budget" in budget
        missing=invoke(TARGET,clean,"--release-index",index,"--no-anchors","--last","1",
                       "--kind","linux-amd64","--cache-dir",root/"empty","--execute",ok=False)
        assert "Offline release index requires" in missing
        bad=paths["v1.1.7"]/NAME
        old=bad.read_bytes()
        bad.write_bytes(old+b"tampered")
        mismatch=invoke(TARGET,clean,"--release-index",index,"--last","0","--kind","linux-amd64",
                        "--base-dir",f"v1.1.7={paths['v1.1.7']}",ok=False)
        assert "Base checksum mismatch" in mismatch
        bad.write_bytes(old)

        # An exact published-but-incompatible older architecture is a
        # full fallback, not a corrupt patch nor a reason to alter other bases.
        incompatible=paths["v1.2.0"]/NAME
        incompatible_bytes=bytearray(incompatible.read_bytes())
        incompatible_bytes[18:20]=(3).to_bytes(2,"little")
        incompatible.write_bytes(incompatible_bytes)
        changed_rows=[row("v1.2.0",incompatible) if r["tag_name"]=="v1.2.0" else r for r in json.loads(index.read_text())]
        index.write_text(json.dumps(changed_rows))
        skipped=invoke(TARGET,clean,"--release-index",index,"--last","0","--no-anchors","--include","v1.2.0","--kind","linux-amd64",
                       "--base-dir",f"v1.2.0={paths['v1.2.0']}","--execute")
        assert "incompatible verified old artifact" in skipped
        assert sorted(p.name for p in clean.iterdir())==[NAME]

        # Broken generator makes a tiny corrupt patch; independent reconstruction
        # rejects it before any manifest or patch becomes a release asset.
        broken=root/"broken-generator"
        broken.write_text("#!/bin/sh\nprintf invalid > \"$3\"\n")
        broken.chmod(0o755)
        env=dict(os.environ,EXOMOTION_DELTA_GENERATOR=str(broken))
        failed=invoke(TARGET,clean,"--release-index",index,"--last","0","--kind","linux-amd64",
                      "--base-dir",f"v1.1.7={paths['v1.1.7']}","--execute",env=env,ok=False)
        assert "Truncated patch" in failed or "Bad patch magic" in failed
        assert sorted(p.name for p in clean.iterdir())==[NAME]
        print("PASS: stable/anchor selection, plan-only, 2 direct verified patches, low-saving skip, idempotent no-overwrite, budget/offline guard, tampered source, incompatible source skip, and failed reconstruction rollback.")


if __name__=="__main__":
    main()
