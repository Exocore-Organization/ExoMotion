"""Package the official 1024px ExoMotion PNG for native launchers. Requires Pillow."""
from io import BytesIO
from pathlib import Path
from PIL import Image

root = Path(__file__).resolve().parents[1]
brand = root / "app/assets/brand"
res = root / "packaging/android/res"
icon = Image.open(brand / "exomotion.png").convert("RGBA")
assert icon.size == (1024, 1024)


def write(image, path, **options):
    path.parent.mkdir(parents=True, exist_ok=True)
    output = BytesIO()
    image.save(output, format=path.suffix[1:].upper(), **options)
    if not path.exists() or path.read_bytes() != output.getvalue():
        path.write_bytes(output.getvalue())


def render(size):
    return icon.resize((size, size), Image.Resampling.LANCZOS)


write(render(128), brand / "window.png")
for size in (16, 22, 24, 32, 48, 64, 96, 192, 256, 512):
    write(render(size), root / f"packaging/linux/icons/{size}.png")
sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
write(icon, brand / "exomotion.ico", sizes=[(s, s) for s in sizes])

# Separate the green mark from its dark tile for Android's adaptive mask.
# Preserve anti-aliased edges by recovering coverage from the green channel.
glyph = icon.crop((190,190,834,834))
mark = Image.new("RGBA", glyph.size)
mark.putdata([(r, g, b, a) if g >= 215 else
              (5, 234, 172, max(0, (g - 60) * a // 155))
              for r, g, b, a in (glyph.get_flattened_data() if hasattr(glyph, "get_flattened_data") else glyph.getdata())])
for dpi, scale in (("mdpi", 1), ("hdpi", 1.5), ("xhdpi", 2), ("xxhdpi", 3), ("xxxhdpi", 4)):
    write(render(int(48 * scale)), res / f"mipmap-{dpi}/ic_launcher.png")
    foreground = Image.new("RGBA", (int(108 * scale),) * 2)
    side = int(48 * scale)
    foreground.paste(mark.resize((side, side), Image.Resampling.LANCZOS),
                     ((foreground.width - side) // 2,) * 2)
    write(foreground, res / f"drawable-{dpi}/ic_foreground.png")
