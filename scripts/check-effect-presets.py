"""Compare native preset application with explicit MCP edits in a temporary project.

Run with python3 scripts/check-effect-presets.py [target/release/exomotion].
An empty preset code denotes Standard Settings. These checks measure consistency
between the two edit paths. Text Blips also compares decoded temporary MP4 audio.
"""
import array
import base64
import hashlib
import io
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "shared/assets/effects"
REPORT = ROOT / "target/effect-audit/mcp-presets.json"
FPS, COUNT, SIDE = 24, 48, 128


def source_presets(key, source):
    """Built-ins from effect_browser.rs plus the independently read JSON assets."""
    rows = {"": ("Standard Settings", {})}
    if key == "brightnesscontrast":
        rows["BR"] = ("Brighten", dict(brightness=0.25, contrast=0))
    if key == "flip":
        end = COUNT / FPS
        rows.update(
            FH=("Flip Horizontal", dict(angle=0, axis=0, rotX=0, rotY=180, back=1)),
            FV=("Flip Vertical", dict(angle=0, axis=0, rotX=180, rotY=0, back=1)),
            TO=("Transition Out", dict(angle=0, axis=0, rotX=0, rotY=[[end-0.5, 0], [end, 90]])),
            TI=("Transition In", dict(angle=0, axis=0, rotX=0, rotY=[[0, -90], [0.5, 0]])),
        )
    for i, row in enumerate(source.get("presets", []), 1):
        rows[f"{i:02}"] = (row["name"], row["params"])
    return rows


def expected_effect(key, source, patch):
    params = {p["id"]: p["default"] for p in source["params"]}
    if key == "pyramid":
        # add_catalog_effect also initializes compatibility fields.
        params.update(lighting=1, precision=60, squeeze=0, orientX=0, orientY=0, orientZ=0)
    tracks = {}
    for name, value in patch.items():
        if isinstance(value, list) and value and isinstance(value[0], list):
            by_frame = {}
            for seconds, sample, *curve in value:
                frame = min(COUNT-1, max(0, math.floor(seconds * FPS + 0.5)))
                by_frame[frame] = dict(frame=frame, value=sample,
                                       interpolation="bezier" if curve else "linear")
            tracks[name] = [by_frame[f] for f in sorted(by_frame)]
        else:
            params[name] = value
    return params, tracks


def fixture_kind(entry):
    if entry["key"] in ("facetrack", "stabilizer"):
        return "video"
    return {"Raster": "media", "Stroke": "drawing", "Text": "text"}.get(
        entry["runtime"]["stage"], "shape")


def fixture(call, kind, tmp):
    chart = ROOT / "app/assets/effect-chart.png"
    if kind == "media":
        url = "data:image/png;base64," + base64.b64encode(chart.read_bytes()).decode()
        layer = call("image_add", name="chart.png", data_url=url)["layer_id"]
    elif kind == "video":
        video = tmp / "chart.mp4"
        subprocess.run(["ffmpeg", "-v", "error", "-loop", "1", "-framerate", str(FPS),
                        "-i", str(chart), "-frames:v", str(COUNT), "-c:v", "libx264",
                        "-pix_fmt", "yuv420p", "-threads", "1", str(video)], check=True, timeout=30)
        url = "data:video/mp4;base64," + base64.b64encode(video.read_bytes()).decode()
        layer = call("video_add", name="chart.mp4", data_url=url)["layer_id"]
    else:
        settings = {
            "shape": dict(shape="Rectangle", color=[23, 188, 154, 255]),
            "text": dict(text="Travel slowly!"),
            "drawing": dict(strokes=[dict(points=[[0.1, 0.3], [0.5, 0.1], [0.9, 0.7]],
                                          size=0.025, color=[12, 65, 200, 255])]),
        }
        layer = call("layer_add", kind=kind, name="Preset target", **settings[kind])["layer"]["id"]
    props = dict(end_sec=COUNT/FPS)
    if kind == "text":
        props.update(custom_font=None, text_style=dict(face="lora", alignment="center", italic=False))
    if kind == "shape":
        props.update(scale=[0.28, 0.25])
    call("layer_update", layer_id=layer, properties=props)
    return layer


def blips_audio(call, save=None):
    """Compare decoded blips, including voice changes invisible in the PNG."""
    ticket = call("project_export", format="mp4")["id"]
    try:
        deadline = time.monotonic() + 90
        while (status := call("export_status", id=ticket))["progress"] != 100:
            assert time.monotonic() < deadline, status
            time.sleep(0.05)
        assert status["temporary"] and 0 < status["bytes"] < 4*1024*1024
        movie = bytearray()
        while len(movie) < status["bytes"]:
            chunk = call("export_download", id=ticket, offset=len(movie))
            data = base64.b64decode(chunk["data_base64"], validate=True)
            assert data
            movie.extend(data)
            assert chunk["next_offset"] == len(movie)
        assert chunk["eof"] and len(movie) == status["bytes"]
    finally:
        assert call("export_discard", id=ticket)["discarded"]
    pcm = subprocess.check_output(["ffmpeg", "-v", "error", "-i", "pipe:0", "-map", "0:a:0",
                                   "-ac", "1", "-ar", "24000", "-f", "s16le", "-"],
                                  input=movie, timeout=30)
    samples = array.array("h", pcm)
    if sys.byteorder != "little":
        samples.byteswap()
    assert len(samples) >= COUNT*24000//FPS-1024 and max(map(abs, samples)) > 100
    if save:
        # Display the loudest onset, aligned across presets at native sample rate.
        from PIL import ImageDraw
        tile = Image.new("RGB", (SIDE, SIDE), "#141c2d")
        draw = ImageDraw.Draw(tile)
        peak = max(range(len(samples)), key=lambda i: abs(samples[i]))
        start = max(0, peak - 192)
        for x in range(SIDE):
            window = samples[start + x*6:start + (x+1)*6]
            if window:
                y = [SIDE/2 - v*55/abs(samples[peak]) for v in window]
                draw.line((x,min(y),x,max(y)+1),fill="#2ceac4")
        tile.save(save)
    return hashlib.sha256(pcm).hexdigest()


def sweep(proc, tmp, tiles=None):
    def call(name, /, **args):
        msg = dict(jsonrpc="2.0", id=1, method="tools/call", params=dict(name=name, arguments=args))
        proc.stdin.write((json.dumps(msg)+"\n").encode())
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())["result"]
        if result.get("isError"):
            raise RuntimeError(f"{name} {result['content'][0]['text'][:180]}")
        if name == "project_preview":
            png = base64.b64decode(result["content"][1]["data"], validate=True)
            with Image.open(io.BytesIO(png)) as img:
                assert img.size == (SIDE, SIDE)
                return img.convert("RGBA").tobytes()
        return result["structuredContent"]

    def previews(frames):
        return [call("project_preview", frame=f, max_size=SIDE) for f in frames]

    call("project_create", title="Preset checks", width=SIDE, height=SIDE, fps=FPS)
    call("project_settings", duration_frames=COUNT)
    # A shape immediately below the target supplies a guide for path effects.
    guide = call("layer_add", kind="shape", name="Guide", shape="Triangle")["layer"]["id"]
    call("layer_update", layer_id=guide, properties=dict(scale=[0.5, 0.4], end_sec=COUNT/FPS))
    if tiles:
        call("layer_delete", layer_id=guide)
    catalog = call("effect_list", limit=500)["effects"]
    assert sorted(row["key"] for row in catalog) == sorted(json.loads((ASSETS/"index.json").read_text()))
    results = {}
    kind = None
    # Exercise the additional export and codec dependencies up front.
    for entry in sorted(catalog, key=lambda e: (e["key"] != "textblips", fixture_kind(e))):
        key = entry["key"]
        if tiles and key not in ("textblips", "particles", "texttransform", "textshake"):
            continue
        if fixture_kind(entry) != kind:
            if kind:
                call("layer_delete", layer_id=layer)
            kind = fixture_kind(entry)
            layer = fixture(call, kind, tmp)
            if tiles and kind == "text":
                call("layer_update", layer_id=layer, properties=dict(
                    text="Exo", scale=[0.86, 0.8], color=[100, 248, 210, 255]))
        args = dict(layer_id=layer, effect_type=entry["runtime"]["id"])
        info = call("effect_get", **args)
        assert info["key"] == key and info["runtime"]["compatible"], (key, info["runtime"]["reason"])
        source = json.loads((ASSETS / f"{key}.json").read_text())
        expected = source_presets(key, source)
        presets = {p["code"]: p for p in info["presets"]}
        assert len(presets) == len(info["presets"]) and presets.keys() == expected.keys(), key
        frames = [0, 6, 18, 36, 42, COUNT-1] if len(presets) > 1 else [6]
        results[key] = {}
        for code, (name, patch) in expected.items():
            params, tracks = expected_effect(key, source, patch)
            actual = call("layer_effect_add", **args, preset=code)
            handle = dict(layer_id=layer, effect_id=actual["id"])
            saved = call("layer_get", layer_id=layer)["effects"]
            if tiles:
                path = tiles / f"{key}@{code}.png"
                if key == "textblips":
                    blips_audio(call, path)
                else:
                    from PIL import ImageChops
                    samples = [Image.frombytes("RGBA", (SIDE, SIDE), data) for data in previews(frames)]
                    if not code:
                        defaults = samples
                    def difference(i):
                        diff = ImageChops.difference(samples[i], defaults[i]).convert("RGB")
                        return sum(value * (n % 256) for n, value in enumerate(diff.histogram()))
                    chosen = max(range(len(samples)), key=difference) if code else 2
                    samples[chosen].save(path)
                call("layer_effect_remove", **handle)
                continue
            pixels = previews(frames)
            if key == "textblips":
                audio = blips_audio(call)
                if not code:
                    standard_audio = audio
            call("layer_effect_remove", **handle)
            if not code:
                standard = pixels
            # Fresh effect instance, no preset. Never copy values from actual.
            fresh = call("layer_effect_add", **args)
            handle = dict(layer_id=layer, effect_id=fresh["id"])
            editable = info["runtime"]["animation"]
            values = {k: v for k, v in params.items() if k in editable}
            row = dict(name=name, source_matches=(
                info["params"] == source["params"] and
                presets[code] == dict(code=code, name=name, params=patch)),
                parameters_match=actual["parameters"] == params,
                keyframes_match=actual["keyframes"] == tracks,
                persisted=saved == [actual], frames=frames,
                changed_from_standard=pixels != standard if code else None,
                preview_matches=False, reference_matches=False)
            results[key][code] = row
            try:
                ref = call("layer_effect_update", **handle, parameters=values, keyframes=tracks)
                row["reference_matches"] = ref["parameters"] == params and ref["keyframes"] == tracks
                if key == "textblips":
                    row.update(audio_sha256=audio, audio_matches=blips_audio(call) == audio,
                               audio_changed_from_standard=audio != standard_audio if code else None)
                images = previews(frames)
                row["preview_matches"] = images == pixels
                row["preview_sha256"] = [hashlib.sha256(p).hexdigest() for p in pixels]
            except RuntimeError as exc:
                row["reference_error"] = str(exc)
            finally:
                call("layer_effect_remove", **handle)
            if not passed(row):
                print(key, code, {k:v for k,v in row.items() if v is False or k.endswith("_error")},
                      {n: (params.get(n), actual["parameters"].get(n))
                       for n in params.keys() | actual["parameters"].keys()
                       if params.get(n) != actual["parameters"].get(n)}, flush=True)
        if len(presets) > 1 or len(results) % 50 == 0:
            print(len(results), key, len(presets), "presets", flush=True)
    return results


def passed(row):
    required = ("source_matches", "parameters_match", "keyframes_match",
                "persisted", "reference_matches", "preview_matches")
    return row.get("audio_matches", True) and all(row[k] for k in required)


def main():
    binary = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target/release/exomotion"
    digest = hashlib.sha256(binary.read_bytes()).hexdigest()
    with tempfile.TemporaryDirectory(prefix="exo-presets-") as folder:
        env = dict(os.environ, EXOMOTION_PROJECT_PATH=folder+"/active.json",
                   EXOMOTION_PROJECTS_DIR=folder+"/library")
        with subprocess.Popen([str(binary), "mcp-stdio"], env=env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE) as proc:
            try:
                if "--tiles" in sys.argv:
                    tiles = Path(sys.argv[sys.argv.index("--tiles")+1])
                    tiles.mkdir(parents=True, exist_ok=True)
                    sweep(proc, Path(folder), tiles)
                    return
                results = sweep(proc, Path(folder))
            finally:
                proc.stdin.close()
                proc.wait(timeout=15)
    assert digest == hashlib.sha256(binary.read_bytes()).hexdigest(), "Executable changed during run"
    report = dict(binary_sha256=digest, fps=FPS, duration_frames=COUNT, size=SIDE, results=results)
    REPORT.parent.mkdir(exist_ok=True, parents=True)
    REPORT.write_text(json.dumps(report, indent=2, sort_keys=True)+"\n")
    rows = [r for presets in results.values() for r in presets.values()]
    print(sum(map(passed, rows)), "of", len(rows), "preset checks passed")
    if not all(map(passed, rows)):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
