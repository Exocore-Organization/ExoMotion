"""Decode each packed image and create the named preset proof sheet."""
import io
import json
from pathlib import Path
import struct

from PIL import Image, ImageDraw, ImageFont

root = Path(__file__).resolve().parents[1]
manifest = json.loads((root / "shared/effect-manifest.json").read_text())
labels = {e['key']+'@'+p['code']: (e['name'], p['name'])
          for e in manifest['effects'] for p in e['presets'] if p['code']}
tiles = {}
with (root / "app/assets/effect-art.bin").open("rb") as src:
    while header := src.read(6):
        n, size = struct.unpack("<HI", header)
        key = src.read(n).decode()
        with Image.open(io.BytesIO(src.read(size))) as tile:
            assert tile.format == "WEBP" and min(tile.size) > 8 and key not in tiles, key
            tiles[key] = tile.convert("RGB")
assert tiles.keys() == json.loads((root/"shared/effect-art.json").read_text()).keys()
assert labels.keys() <= tiles.keys()
columns = 6
sheet = Image.new("RGB", (160*columns, 174*((len(labels)+columns-1)//columns)), "#0d1220")
draw = ImageDraw.Draw(sheet)
font = ImageFont.truetype("DejaVuSans.ttf", 12)
for i, key in enumerate(sorted(labels)):
    x, y = i % columns * 160 + 16, i // columns * 174 + 6
    sheet.paste(tiles[key].resize((128,128), Image.Resampling.LANCZOS), (x,y))
    for line, label in enumerate(labels[key]):
        fit = label
        while font.getlength(fit) > 151:
            fit = fit[:-2] + "…"
        draw.text((x+64, y+131+line*16), fit, anchor="mt", font=font,
                  fill="#7df9d6" if not line else "white")
sheet.save(root / "docs/effect-checks/named-presets.png")
print(len(tiles), "decoded tiles,", len(labels), "named presets,",
      len({tiles[k].tobytes() for k in labels}), "distinct named previews")
