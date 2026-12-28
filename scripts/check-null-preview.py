"""Exercise native MCP, Null parenting, animated text and decoding in an isolated project."""
import argparse
import base64
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from PIL import Image, ImageChops, ImageStat

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/p0/null-preview"
SIZE = (640, 360)
FRAMES = (0, 12, 23)


def download_export(call, kind, **options):
    ticket = call("project_export", format=kind, **options)["id"]
    try:
        deadline = time.monotonic()+120
        while True:
            status = call("export_status", id=ticket)
            if status["progress"] == 100:
                break
            assert time.monotonic() < deadline, status
            time.sleep(0.1)
        assert 0 < status["bytes"] < 4*1024*1024
        movie = bytearray()
        while len(movie) < status["bytes"]:
            part = call("export_download", id=ticket, offset=len(movie))
            assert part["next_offset"] > len(movie)
            movie.extend(base64.b64decode(part["data_base64"], validate=True))
            assert len(movie) == part["next_offset"]
        assert part["eof"] and len(movie) == status["bytes"]
    finally:
        call("export_discard", id=ticket)
    return movie


def check_audio(call):
    # Use the same 30 s test tone as the headless timeline soak.
    dest = ROOT / "target/dist/examples/Audio-120-markers.zip"
    with tempfile.TemporaryDirectory() as folder:
        tone = Path(folder) / "tone.mp3"
        subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i",
                        "sine=frequency=500:sample_rate=44100:duration=30", "-ac", "2",
                        "-b:a", "128k", tone], timeout=60, check=True)
        data = base64.b64encode(tone.read_bytes()).decode("ascii")
    project = call("project_create", title="Audio • 120 markers", width=160, height=120, fps=60)
    call("project_settings", duration_frames=1800)
    call("audio_add", name="500 Hz test tone", data_url="data:audio/mpeg;base64," + data, frame=0)
    call("timeline_markers", frames=list(range(0, 1800, 15)))
    archive = download_export(call, "zip")
    url = "data:application/zip;base64," + base64.b64encode(archive).decode("ascii")
    assert call("project_archive_import", data_url=url)["id"] != project["id"]
    state = call("editor_get")
    assert state["markers_sec"] == [n / 4 for n in range(120)]
    assert len(state["audio_tracks"]) == 1
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_bytes(archive)
    print(f"Verified audio project after ZIP import in {dest}")


def check_media(call, preview):
    def data_url(mime, data):
        return f"data:{mime};base64," + base64.b64encode(data).decode("ascii")

    def generate(*args):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "fixture"
            subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", *args, output],
                           check=True, timeout=60)
            return output.read_bytes()

    def create(name):
        return call("project_create", title=name, width=SIZE[0], height=SIZE[1], fps=24)["id"]

    video = create("Two clips")
    for i, color in enumerate(("red", "blue")):
        clip = generate(f"color=c={color}:s=160x90:r=24:d=1", "-vf", "fade=t=out:s=0:n=24",
                        "-c:v", "libx264", "-threads", "1", "-movflags", "+faststart",
                        "-f", "mp4")
        key = call("video_add", data_url=data_url("video/mp4", clip), name=color)["layer_id"]
        call("layer_update", layer_id=key, properties=dict(position=[0.25 + 0.5*i, 0.5],
                                                           scale=[0.5, 1.0]))
    start, later = preview(0), preview(12)
    for x, channel in [(160, 0), (480, 2)]:
        before, after = [image.getpixel((x, 180)) for image in (start, later)]
        assert before[channel] > 230 and 90 < after[channel] < 170, (before, after)
        assert before[2-channel] < 20, before
    print("Two independent video layers advanced")
    photo = create("Large image")
    buffer = io.BytesIO()
    Image.new("RGB", (3840, 2160), "#108040").save(buffer, "PNG")
    call("image_add", name="Large", data_url=data_url("image/png", buffer.getvalue()))
    still = preview(0)
    assert abs(still.getpixel((320, 180))[1] - 128) < 3
    print("4K image import and preview")
    for _ in range(10):
        for project, expected in [(video, start), (photo, still)]:
            assert call("project_open", id=project)["id"] == project
            assert not ImageChops.difference(preview(0), expected).getbbox()
    print("20 project switches with matching pixels")
    # The compressed stream fits the upload limit but not the decoded PCM budget.
    long_clip = generate("sine=duration=200:sample_rate=44100", "-ac", "2",
                         "-b:a", "64k", "-f", "mp3")
    try:
        call("audio_add", name="Too long", data_url=data_url("audio/mpeg", long_clip))
    except AssertionError as exc:
        assert "in-memory preview budget" in str(exc), exc
    else:
        raise AssertionError("oversized PCM accepted")
    assert not ImageChops.difference(preview(0), still).getbbox()
    print("Long recording rejected cleanly. Active project still renders.")


def check_extrusion(call, preview):
    """Check the visible side walls and the parent transform after a ZIP round trip."""
    call("project_create", title="Solid type", width=SIZE[0], height=SIZE[1], fps=24)
    call("project_settings", duration_frames=24)
    rig = call("layer_add", kind="null", name="Travel")["layer"]
    for i, letter in enumerate("HO"):
        key = call("layer_add", kind="text", name=letter, text=letter)["layer"]["id"]
        call("layer_update", layer_id=key,
             properties=dict(position=[0.37 + 0.26*i, 0.5], scale=[0.21, 0.5],
                             color=[255]*4, text_style=dict(face="extra_bold", italic=False, alignment="center")))
        call("layer_parent", layer_id=key, parent_id=rig["id"])
        call("layer_effect_add", layer_id=key, effect_type="rasterextrude",
             parameters=dict(position=[0, 0], depth=0.18, interiorColor="#ff235bff",
                             interiorBlend=1.0, perspective=0.19, scale=1.2),
             keyframes={"rotY": [dict(frame=0, value=-75), dict(frame=12, value=-75*i), dict(frame=23, value=0)]})
    poses = [dict(time_sec=f/24, position=[x, 0.5], z=0, scale=rig["scale"],
                  rotation=0, skew_x=0, skew_y=0, shape=rig["shape"], aspect_lock=True)
             for f, x in [(0, 0.34), (23, 0.66)]]
    call("layer_update", layer_id=rig["id"], properties=dict(transform_keyframes=poses))
    frames = [preview(f) for f in FRAMES]
    archive = download_export(call, "zip")
    url = "data:application/zip;base64," + base64.b64encode(archive).decode("ascii")
    call("project_archive_import", data_url=url)
    for n, ref in zip(FRAMES, frames):
        assert not ImageChops.difference(preview(n), ref).getbbox(), n
    def ink(im):
        pixels = im.get_flattened_data() if hasattr(im, "get_flattened_data") else im.getdata()
        walls = sum(b > r+60 and b > g+30 for r, g, b in pixels)
        faces = sum(min(rgb) > 230 for rgb in pixels)
        return walls, faces
    start, mid, end = [ink(im) for im in frames]
    print("Extruded text (blue sides, white faces)", start, mid, end)
    assert start[0] > end[0]+100 and end[1] > start[1]+100
    # At frame 12 the H faces forward while the O still shows its sides.
    assert ink(frames[1].crop((0, 0, 320, 360)))[0] < ink(frames[1].crop((320, 0, 640, 360)))[0]
    assert ink(frames[0].crop((0, 0, 200, 360)))[0] > 100
    assert ink(frames[2].crop((440, 0, 640, 360)))[1] > 100


def check_turntable(call, folder):
    """Compare the native ExoBot test export to the editor after ZIP import."""
    archive = (folder / "ExoBot.zip").read_bytes()
    call("project_archive_import", data_url="data:application/zip;base64," +
         base64.b64encode(archive).decode("ascii"))
    frames = (0, 9, 18, 36, 54, 71)
    size = (640, 480)
    sheet = Image.new("RGB", (size[0]*len(frames), size[1]*2))
    for i, n in enumerate(frames):
        im = call("project_preview", frame=n, max_size=size[0])
        assert im.size == size, im.size
        if n == 0:
            front = im
        elif n == 71:
            assert max(ImageStat.Stat(ImageChops.difference(im, front)).mean) < 1
        else:
            assert max(ImageStat.Stat(ImageChops.difference(im, front)).mean) > 1
        png = subprocess.check_output([
            "ffmpeg", "-v", "error", "-threads", "1", "-i", folder / "ExoBot.mp4",
            "-vf", f"select=eq(n\\,{n})", "-frames:v", "1", "-c:v", "png",
            "-threads", "1", "-f", "image2pipe", "-"], timeout=30)
        decoded = Image.open(io.BytesIO(png)).convert("RGB")
        assert decoded.size == size
        diff = ImageChops.difference(im, decoded)
        mae = sum(ImageStat.Stat(diff).mean)/3
        print(f"ExoBot frame {n} RGB MAE {mae:.3f}")
        assert mae < 5
        sheet.paste(im, (i*size[0], 0))
        sheet.paste(decoded, (i*size[0], size[1]))
    sheet.save(folder / "preview-export.png")


def check(process, options):
    def call(tool, **args):
        msg = dict(jsonrpc="2.0", id=1, method="tools/call",
                   params=dict(name=tool, arguments=args))
        process.stdin.write((json.dumps(msg) + "\n").encode())
        process.stdin.flush()
        answer = json.loads(process.stdout.readline())
        assert "result" in answer, answer.get("error")
        result = answer["result"]
        assert not result.get("isError"), (tool, result["content"][0]["text"][:220])
        if tool == "project_preview":
            png = base64.b64decode(result["content"][1]["data"], validate=True)
            im = Image.open(io.BytesIO(png)).convert("RGBA")
            black = Image.new("RGBA", im.size, "black")
            return Image.alpha_composite(black, im).convert("RGB")
        return result["structuredContent"]

    def preview(frame):
        image = call("project_preview", frame=frame, max_size=SIZE[0])
        assert image.size == SIZE
        return image

    if options.turntable:
        return check_turntable(call, options.turntable)
    if options.audio:
        return check_audio(call)
    if options.media:
        return check_media(call, preview)
    if options.extrude:
        return check_extrusion(call, preview)
    call("project_create", title="Linked titles", width=SIZE[0], height=SIZE[1], fps=24)
    call("project_settings", duration_frames=24)
    for n in FRAMES:
        call("marker_add", frame=n)
    rig = call("layer_add", kind="null", name="Travel")["layer"]
    text_ids = []
    for i, title in enumerate(["SHIFT", "IN TIME"]):
        key = call("layer_add", kind="text", name=title, text=title)["layer"]["id"]
        text_ids.append(key)
        call("layer_update", layer_id=key,
             properties=dict(position=[0.5, 0.35 + 0.3*i], scale=[0.65, 0.29],
                             color=[230, 245, 255, 255]))
        call("layer_parent", layer_id=key, parent_id=rig["id"])
        prop = ("rotX", "rotY")[i]
        call("layer_effect_add", layer_id=key, effect_type="flip", parameters={"perspective": 0.17},
             keyframes={prop: [dict(frame=0, value=-55), dict(frame=23, value=0)]})
    call("layer_effect_add", layer_id=text_ids[1], effect_type="textspacing",
         keyframes={"wordspacing": [dict(frame=0, value=0), dict(frame=23, value=0.5)]})
    poses = [dict(time_sec=t, position=[x, 0.5], z=0, scale=rig["scale"],
                  rotation=0, skew_x=0, skew_y=0, shape=rig["shape"], aspect_lock=True)
             for t, x in [(0, 0.34), (23/24, 0.66)]]
    call("layer_update", layer_id=rig["id"], properties=dict(transform_keyframes=poses))
    assert len(call("editor_get")["markers_sec"]) == 3
    frames = [preview(f) for f in FRAMES]
    assert not ImageChops.difference(frames[1], preview(12)).getbbox()
    for top in (0, SIZE[1]//2):
        bounds = []
        for frame in frames:
            region = frame.crop((0, top, SIZE[0], top+SIZE[1]//2))
            # Foreground is distinct from the solid canvas in each half.
            box = ImageChops.difference(region, Image.new("RGB", region.size, region.getpixel((0, 0)))).getbbox()
            assert box, ("missing title", top)
            bounds.append(box)
        centers = [(box[0]+box[2])/2 for box in bounds]
        assert centers[1] > centers[0]+40 and centers[2] > centers[1]+40, centers
        axis = 1 if top == 0 else 0
        sizes = [box[axis+2]-box[axis] for box in bounds]
        assert sizes[-1] > 1.25*sizes[0], sizes
        if top:
            # Y rotation pushes the near edge past the original flat glyph
            # height. The old intermediate cropped both preview and MP4.
            heights = [box[3] - box[1] for box in bounds]
            assert heights[0] > heights[-1] * 1.35, heights
        print("title bounds", bounds)
    for mode in ["Quarter", "Half", "Auto", "Full"]:
        call("editor_view", layer_id=rig["id"], null_preview=True, preview_mode=mode)
        assert not ImageChops.difference(frames[1], preview(12)).getbbox()
    # At smaller output sizes a binding built in composition pixels must
    # keep its normalized position. The same check catches scaled MP4 drift.
    small = (320, 180)
    reduced = download_export(call, "mp4", width=small[0])
    rgb = subprocess.check_output(["ffmpeg", "-v", "error", "-threads", "1", "-i", "pipe:0",
                                   "-filter_threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"],
                                  input=reduced, timeout=60)
    step = small[0]*small[1]*3
    assert len(rgb) == step * 24
    for n, reference in zip(FRAMES, frames):
        scaled = call("project_preview", frame=n, max_size=small[0])
        video = Image.frombytes("RGB", small, rgb[n*step:(n+1)*step])
        for image in (scaled, video):
            assert image.size == small
            for y in (0, small[1]//2):
                crop = (0, y, small[0], y+small[1]//2)
                def ink(im):
                    return im.crop(crop).convert("L").point(lambda v: 255 if v > 100 else 0).getbbox()
                expected = ink(reference.resize(small))
                actual = ink(image)
                assert expected and actual and max(abs(a-b) for a,b in zip(expected,actual)) <= 3, (n, expected, actual)
    print("Half-size preview and MP4 kept both animated titles aligned")
    movie = download_export(call, "mp4")
    stream = subprocess.check_output(["ffmpeg", "-v", "error", "-threads", "1", "-i", "pipe:0",
                                      "-filter_threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"],
                                     input=movie, timeout=30)
    stride = SIZE[0]*SIZE[1]*3
    assert len(stream) == stride*24
    sheet = Image.new("RGB", (SIZE[0]*3, SIZE[1]*2))
    for i, (n, image) in enumerate(zip(FRAMES, frames)):
        decoded = Image.frombytes("RGB", SIZE, stream[n*stride:(n+1)*stride])
        diff = ImageChops.difference(image, decoded)
        mae = sum(ImageStat.Stat(diff).mean)/3
        print(f"frame {n} RGB MAE {mae:.3f}")
        assert mae < 5
        sheet.paste(image, (i*SIZE[0], 0))
        sheet.paste(decoded, (i*SIZE[0], SIZE[1]))
    OUT.mkdir(parents=True, exist_ok=True)
    sheet.save(OUT/"preview-export.png")
    (OUT/"titles.mp4").write_bytes(movie)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT/"target/release/exomotion")
    fixture = parser.add_mutually_exclusive_group()
    fixture.add_argument("--turntable", type=Path, help="folder from the animated_model_archive test")
    fixture.add_argument("--audio", action="store_true", help="create and reopen the 120-marker ZIP")
    fixture.add_argument("--media", action="store_true", help="test video, image and audio limits instead")
    fixture.add_argument("--extrude", action="store_true", help="check extruded letters on a moving Null")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="exo-null-") as folder:
        env = dict(os.environ, EXOMOTION_PROJECT_PATH=folder+"/active.json",
                   EXOMOTION_PROJECTS_DIR=folder+"/library")
        with subprocess.Popen([args.binary.resolve(), "mcp-stdio"], env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
            try:
                check(proc, args)
            finally:
                proc.stdin.close()
                proc.wait(timeout=15)
