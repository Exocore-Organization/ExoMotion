"""Check a private reference thumbnail directory without packaging any pictures."""
from collections import defaultdict
from hashlib import sha256
import json
from pathlib import Path
import sys

from PIL import Image

root = Path(__file__).resolve().parents[1]
source = Path(sys.argv[1]) if len(sys.argv) > 1 else (
    root.parent / "alight-motion-docs-main/decompiled_apk/assets/effects/thumb"
)
audit = root / "target/effect-audit"
audit.mkdir(exist_ok=True, parents=True)
manifest = json.loads((root / "shared/effect-manifest.json").read_text())
bindings = {}
by_name = defaultdict(list)
for effect in manifest["effects"]:
    name = effect["thumbnail"]["reference_only"]
    if not name:
        continue
    uid = effect["id"]
    if uid in bindings or Path(name).name != name or not name.endswith(".webp"):
        raise ValueError(f"Invalid or conflicting binding {uid}: {name}")
    by_name[name].append(uid)
    bindings[uid] = dict(key=effect["key"], foreground=name,
                         background=name[:-5] + "_bg.webp",
                         sha256=effect["source_assets"]["reference_art_sha256"])

files = {}
hashes = defaultdict(list)
for path in sorted(source.glob("*.webp")):
    digest = sha256(path.read_bytes()).hexdigest()
    with Image.open(path) as image:
        if image.format != "WEBP":
            raise ValueError(f"Unexpected file format in {path.name}")
        for i in range(image.n_frames):
            image.seek(i)
            image.load()
        files[path.name] = dict(sha256=digest, size=image.size, frames=image.n_frames)
        hashes[digest].append(path.name)

missing = []
for uid, item in bindings.items():
    for field in ("foreground", "background"):
        if item[field] not in files:
            missing.append(item[field])
    if item["foreground"] in files and files[item["foreground"]]["sha256"] != item["sha256"]:
        raise ValueError(f"Reference image changed for {uid}")
expected = {item[k] for item in bindings.values() for k in ("foreground", "background")}
report = dict(bindings=bindings, files=files, missing=sorted(set(missing)),
              unmapped=sorted(files.keys() - expected),
              shared_names={k: v for k, v in by_name.items() if len(v) > 1},
              identical_files=[v for v in hashes.values() if len(v) > 1])
(audit / "webp-bindings.json").write_text(json.dumps(report, indent=2, sort_keys=True)+"\n")
print(len(bindings), "IDs,", len(by_name), "mapped images,", len(files), "files,",
      sum(i["frames"] for i in files.values()), "decoded frames,",
      sum(i["frames"] > 1 for i in files.values()), "animated")
print(len(report["shared_names"]), "shared names,", len(report["identical_files"]),
      "duplicate sets,", len(report["missing"]), "missing,", len(report["unmapped"]), "unmapped")
if not bindings or missing or report["unmapped"]:
    raise SystemExit("Check the private webp-bindings.json report")
