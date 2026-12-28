"""Pack original test renders by stable key. Run render_examples first.
All base keys need an actual native preview before writing the bundle.
"""
import io
import json
import struct
import sys
from pathlib import Path
from PIL import Image

root = Path(__file__).resolve().parents[1]
source = Path(sys.argv[1]) if len(sys.argv)>1 else root / "target/effect-audit/demo"
catalog = root / "shared/assets/effects"
keys = json.loads((catalog / "index.json").read_text())
output = bytearray()
mapping = {}
presets = sorted(p.stem for p in source.glob("*@*.png") if p.stem.partition("@")[0] in keys)
for key in keys+presets:
    path = source / (key + ".png")
    if not path.is_file():
        raise FileNotFoundError(f"Missing native preview for {key}. Run the render tests first.")
    with Image.open(path) as image:
        art = image.convert("RGBA")
    if not art.getchannel("A").getbbox():
        raise ValueError(f"Empty preview for {key}")
    tile = Image.new("RGB", art.size, (27,32,50))
    tile.paste(art,mask=art.getchannel("A"))
    kind = "native-render"
    buf = io.BytesIO()
    tile.save(buf, "WEBP",quality=87,method=6)
    data, name = buf.getvalue(), key.encode()
    if key.endswith("@") and (source/(key[:-1]+".png")).read_bytes()==path.read_bytes():
        continue
    output += struct.pack("<HI",len(name),len(data)) + name + data
    mapping[key] = kind
assert mapping["exposure"] == mapping["boxblur"] == "native-render"
(root / "app/assets/effect-art.bin").write_bytes(output)
(root / "shared/effect-art.json").write_text(json.dumps(mapping,indent=2,sort_keys=True)+"\n")
print(len(keys),"effects",len(mapping)-len(keys),"preset tiles",len(output),"bytes")
