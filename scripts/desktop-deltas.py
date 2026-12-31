#!/usr/bin/env python3
"""Generate/validate official desktop delta assets, without publishing."""
import argparse, hashlib, json, os, re, struct, subprocess, tempfile
from pathlib import Path
from importlib.machinery import SourceFileLoader
apk = SourceFileLoader("apk_deltas", str(Path(__file__).with_name("generate-apk-deltas.py"))).load_module()
sha = apk.sha
KINDS = {"windows-x64":"ExoMotion.exe", "linux-amd64":"exomotion-linux-amd64", "linux-i386":"exomotion-linux-i386",
         "deb-amd64":"exomotion_{ver}-1_amd64.deb", "deb-i386":"exomotion_{ver}-1_i386.deb"}
def ver(tag):
    if not re.fullmatch(r"v\d+\.\d+\.\d+",tag): raise ValueError("Stable vX.Y.Z tag required")
    return tuple(map(int,tag[1:].split(".")))
def name(kind,tag): return KINDS[kind].format(ver=tag[1:])
def artifact(path,kind,tag):
    if path.is_symlink() or not path.is_file() or not 0<path.stat().st_size<=apk.MAX_APK: raise ValueError(f"Invalid artifact: {path}")
    with path.open("rb") as f:
        head=f.read(64)
        if kind.startswith("deb-"):
            def field(k):return subprocess.check_output(["dpkg-deb","-f",str(path),k],text=True).strip()
            if (field("Package"),field("Version"),field("Architecture"))!=("exomotion",tag[1:]+"-1",kind[4:]): raise ValueError("Wrong DEB package/version/architecture")
        elif kind=="windows-x64":
            if head[:2]!=b"MZ" or len(head)!=64: raise ValueError("Not PE")
            off=int.from_bytes(head[60:64],"little");f.seek(off)
            if f.read(6)!=b"PE\0\0\x64\x86":raise ValueError("Wrong Windows PE architecture")
        else:
            bits,machine=(2,62) if kind=="linux-amd64" else (1,3)
            if len(head)<20 or head[:4]!=b"\x7fELF" or head[4:6]!=bytes([bits,1]) or int.from_bytes(head[18:20],"little")!=machine:raise ValueError("Wrong ELF architecture")
    return path.stat().st_size,sha(path)
def generate(a):
    if ver(a.old)>=ver(a.new):raise ValueError("Target must be newer")
    if not 1<=a.min_savings_percent<=99:raise ValueError("Desktop minimum savings must be 1..99 percent")
    a.output.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(dir=a.output) as td:
        stage=Path(td)
        rows=[]
        for kind in dict.fromkeys(a.kind or KINDS):
            base,target=a.old_dir/name(kind,a.old),a.new_dir/name(kind,a.new)
            old_size,old_sha=artifact(base,kind,a.old)
            target_size,target_sha=artifact(target,kind,a.new)
            patch_name=f"Desktop-{kind}-{a.old}-to-{a.new}-{old_sha}.exodelta"
            patch=stage/patch_name
            subprocess.run([str(a.generator.resolve()),str(base),str(target),str(patch)],check=True)
            if patch.stat().st_size>target_size*(100-a.min_savings_percent)//100:
                print(f"{kind}: no meaningful saving");patch.unlink();continue
            rebuilt=stage/"rebuilt"
            apk.verify_patch(base,patch,target,rebuilt)
            artifact(rebuilt,kind,a.new)
            rebuilt.unlink()
            rows.append(dict(kind=kind,baseTag=a.old,targetTag=a.new,baseSize=old_size,baseSha256=old_sha,targetSize=target_size,targetSha256=target_sha,patchName=patch_name,patchSize=patch.stat().st_size,patchSha256=sha(patch)))
        manifest=stage/f"DESKTOP-DELTAS-{a.old}-to-{a.new}.json"
        manifest.write_text(json.dumps(dict(format="EXODLT01",deltas=rows),indent=2)+"\n")
        for p in stage.iterdir():
            if (a.output/p.name).exists():raise FileExistsError(p.name)
        for p in stage.iterdir():os.link(p,a.output/p.name)
def verify(a):
    ver(a.new); seen=set()
    for manifest in sorted(a.directory.glob(f"DESKTOP-DELTAS-*-to-{a.new}.json")):
        if manifest.is_symlink():raise ValueError("Symlink manifest")
        data=json.loads(manifest.read_text())
        if data["format"]!="EXODLT01":raise ValueError("Wrong format")
        for row in data["deltas"]:
            kind,old,new=row["kind"],row["baseTag"],row["targetTag"]
            if kind not in KINDS or ver(old)>=ver(new) or new!=a.new or manifest.name!=f"DESKTOP-DELTAS-{old}-to-{new}.json":raise ValueError("Unexpected manifest metadata")
            old_sha=row["baseSha256"]
            if not re.fullmatch("[a-f0-9]{64}",old_sha):raise ValueError("Invalid base hash")
            expected=f"Desktop-{kind}-{old}-to-{new}-{old_sha}.exodelta"
            if expected!=row["patchName"] or expected in seen:raise ValueError("Unsafe/duplicate patch name")
            patch=a.directory/expected
            target=a.directory/name(kind,new)
            size,digest=artifact(target,kind,new)
            if (size,digest)!=(row["targetSize"],row["targetSha256"]) or patch.is_symlink() or patch.stat().st_size!=row["patchSize"] or sha(patch)!=row["patchSha256"] or not 0<patch.stat().st_size<=size*99//100:raise ValueError("Artifact digest/size mismatch")
            with patch.open("rb") as f:
                if f.read(8)!=b"EXODLT01" or struct.unpack(">QQ",f.read(16))!=(row["baseSize"],size) or f.read(32).hex()!=old_sha or f.read(32).hex()!=digest:raise ValueError("Delta header mismatch")
                old_size=row["baseSize"];written=ops=0
                if not 0<old_size<=apk.MAX_APK:raise ValueError("Invalid base size")
                while True:
                    op=apk.read_exact(f,1)[0]
                    if op==255:
                        if written!=size or f.read(1):raise ValueError("Bad termination")
                        break
                    ops+=1
                    if ops>262144 or op not in (0,1):raise ValueError("Bad op")
                    offset=struct.unpack(">Q",apk.read_exact(f,8))[0] if op==0 else 0
                    length=struct.unpack(">I",apk.read_exact(f,4))[0]
                    if not 0<length<=size-written or (op==0 and offset+length>old_size):raise ValueError("Bad span")
                    written+=length
                    if op==1:
                        while length:
                            chunk=apk.read_exact(f,min(length,65536));length-=len(chunk)
            seen.add(expected);print(expected)
        print(manifest.name)
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    sub=p.add_subparsers(dest="cmd",required=True)
    g=sub.add_parser("generate");g.add_argument("--old",required=True);g.add_argument("--new",required=True);g.add_argument("--old-dir",type=Path,required=True);g.add_argument("--new-dir",type=Path,required=True);g.add_argument("--output",type=Path,required=True);g.add_argument("--generator",type=Path,default=Path("target/release/exodelta"));g.add_argument("--kind",choices=KINDS,action="append");g.add_argument("--min-savings-percent",type=int,default=1)
    v=sub.add_parser("verify");v.add_argument("--new",required=True);v.add_argument("--directory",type=Path,required=True)
    a=p.parse_args();(generate if a.cmd=="generate" else verify)(a)
