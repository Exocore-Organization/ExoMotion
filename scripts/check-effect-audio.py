"""Check Text Blips via native MCP previews and decoded temporary MP4 sound.

Run python3 scripts/check-effect-audio.py [path/to/exomotion]. Requires ffmpeg
and Pillow. The only saved artifact is the measurements in mcp-blips.json.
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
import wave

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "target/effect-audit/mcp-blips.json"
RATE = 24000
TEXT = "AB, CD"
FPS, FRAMES, PREVIEW = 24, 30, 16
# Soft has a stationary fundamental, so pitch and gain are independently
# measurable. Silence on the comma and space separates AB from CD.
BASE = dict(voice=1, pitch=0, variation=0, volume=0.6, every=1, seed=1,
            delay=0.1, speed=10, pause=0.1, reveal=True)
TIMES = [100, 200, 600, 700]
TONE_PEAK = 8192


def import_tone(request, hz):
    # Generate an isolated 50 ms test signal. MCP accepts AAC or MP3, so
    # encode the WAV as a seekable M4A with its AAC priming edit list.
    wav = io.BytesIO()
    with wave.open(wav, "wb") as stream:
        stream.setparams((1, 2, RATE, 0, "NONE", "not compressed"))
        tone = array.array("h", (round(TONE_PEAK * math.sin(math.tau * hz * i / RATE))
                                 for i in range(RATE // 20)))
        if sys.byteorder != "little":
            tone.byteswap()
        stream.writeframes(tone.tobytes())
    name = f"Probe {hz} Hz"
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "probe.m4a"
        subprocess.run(["ffmpeg", "-v", "error", "-f", "wav", "-i", "pipe:0",
                        "-c:a", "aac", "-b:a", "96k", str(path)],
                       input=wav.getvalue(), check=True, timeout=30)
        data = base64.b64encode(path.read_bytes()).decode()
    clip = request("audio_add", frame=0, name=name, data_url="data:audio/mp4;base64," + data)
    assert clip["has_audio"]
    # Keep the project source available to the voice without mixing the
    # source track at time zero. The first blip is due at 100 ms.
    request("layer_update", layer_id=clip["layer_id"], properties=dict(muted_audio=True))
    assert request("layer_get", layer_id=clip["layer_id"])["muted_audio"]
    return name, clip["media_id"]


def export(request):
    ticket = request("project_export", format="mp4")["id"]
    try:
        deadline = time.monotonic() + 120
        while True:
            status = request("export_status", id=ticket)
            if status["progress"] == 100:
                break
            assert time.monotonic() < deadline, status
            time.sleep(0.06)
        assert status["temporary"] and 0 < status["bytes"] < 4 * 1024 * 1024
        movie = bytearray()
        while len(movie) < status["bytes"]:
            chunk = request("export_download", id=ticket, offset=len(movie))
            data = base64.b64decode(chunk["data_base64"], validate=True)
            movie.extend(data)
            assert data and len(movie) == chunk["next_offset"]
        assert chunk["eof"] and len(movie) == status["bytes"]
    finally:
        assert request("export_discard", id=ticket)["discarded"]
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-threads", "1", "-i", "pipe:0", "-map", "0:a:0",
         "-ac", "1", "-ar", str(RATE), "-f", "s16le", "-"],
        input=movie, stdout=subprocess.PIPE, check=True, timeout=30).stdout
    samples = array.array("h", raw)
    if sys.byteorder != "little":
        samples.byteswap()
    # The final AAC packet can include padding.
    assert FRAMES * RATE // FPS <= len(samples) <= FRAMES * RATE // FPS + 1024, len(samples)
    return samples, hashlib.sha256(raw).hexdigest()


def rms(samples):
    return math.sqrt(sum(x * x for x in samples) / len(samples))


def dominant_hz(samples):
    # Hann window and Goertzel power scan for one isolated 40 ms blip.
    window = [x * (1 - math.cos(math.tau * i / (len(samples) - 1)))
              for i, x in enumerate(samples)]

    def power(hz):
        c = 2 * math.cos(math.tau * hz / RATE)
        a = b = 0.
        for x in window:
            a, b = x + c * a - b, a
        return a * a + b * b - c * a * b

    coarse = max(range(80, 1001, 10), key=power)
    return max(range(coarse - 5, coarse + 6), key=power)


def measure(samples, expected):
    # Locate bursts across the entire clip, including where no blip should
    # play. Ignore quiet AAC ringing and gaps under 25 ms within one burst.
    hop = RATE // 200
    levels = [rms(samples[i:i + hop]) for i in range(0, len(samples), hop)]
    threshold = max(levels) * 0.18
    assert threshold > 50, "Missing blips"
    starts = []
    last = -100
    for i, level in enumerate(levels):
        if level >= threshold:
            if i - last > 5:
                starts.append(i * 5)
            last = i
    assert len(starts) == len(expected) and all(
        abs(a - b) <= 10 for a, b in zip(starts, expected)), (starts, expected)
    tones = [samples[t * RATE // 1000:(t + 40) * RATE // 1000] for t in expected]
    return dict(onsets_ms=starts, rms=round(rms(samples), 3),
                dominant_hz=[dominant_hz(tone) for tone in tones])


def check(proc):
    def request(method, **args):
        msg = dict(jsonrpc="2.0", id=1, method="tools/call", params=dict(name=method, arguments=args))
        proc.stdin.write((json.dumps(msg) + "\n").encode())
        proc.stdin.flush()
        result = json.loads(proc.stdout.readline())["result"]
        assert not result.get("isError"), (method, result["content"][0]["text"][:200])
        if method == "project_preview":
            data = base64.b64decode(result["content"][1]["data"], validate=True)
            return Image.open(io.BytesIO(data)).convert("RGBA").tobytes()
        return result["structuredContent"]

    request("project_create", title="Text Blips audio", width=128, height=128, fps=FPS)
    layer = request("layer_add", kind="text", name="Dialogue", text=TEXT)["layer"]["id"]
    request("layer_update", layer_id=layer, properties=dict(start_sec=0, end_sec=FRAMES / FPS))
    request("project_settings", duration_frames=FRAMES)
    effect = request("layer_effect_add", layer_id=layer, effect_type="textblips")["id"]

    def render(name, parameters, times=TIMES, custom_hz=None):
        request("layer_effect_update", layer_id=layer, effect_id=effect, parameters=parameters)
        picture = request("project_preview", frame=PREVIEW, max_size=128)
        samples, digest = export(request)
        row = measure(samples, times)
        if custom_hz:
            # Measure steady-state RMS away from the attack and release.
            # Check each occurrence so missing and doubled tones both fail.
            level = TONE_PEAK * parameters["volume"] / math.sqrt(2)
            ratios = [rms(samples[(t+10)*RATE//1000:(t+40)*RATE//1000]) / level for t in times]
            leakage = rms(samples[:RATE // 20]) / level
            assert max(abs(f - custom_hz) for f in row["dominant_hz"]) <= 6, row
            assert all(0.9 < ratio < 1.1 for ratio in ratios), ratios
            assert leakage < 0.01, leakage
            row.update(tone_hz=custom_hz, source_track_rms_ratio=round(leakage, 5),
                       blip_rms_ratios=[round(x, 4) for x in ratios])
        print(name, row, flush=True)
        row.update(pcm_sha256=digest, preview_sha256=hashlib.sha256(picture).hexdigest())
        return row

    baseline = render("baseline", BASE)
    results = {}
    for key, sample in dict(every=2, pause=0.35, volume=0.3, pitch=12,
                            voice=2, variation=7, seed=19).items():
        # Seed is audible only with variation enabled. Its reference is the
        # preceding variation render, so each pair differs in one parameter.
        params = dict(BASE)
        reference = baseline
        if key == "seed":
            params["variation"] = results["variation"]["sample"]
            reference = results["variation"]
        params[key] = sample
        expected = {"every": [100, 600], "pause": [100, 200, 850, 950]}.get(key, TIMES)
        row = render(key, params, expected)
        assert row["pcm_sha256"] != reference["pcm_sha256"], key
        # At frame 16 only the longer punctuation pause still hides C.
        assert (row["preview_sha256"] != reference["preview_sha256"]) == (key == "pause"), key
        row.update(changed=True, sample=sample, reference="variation" if key == "seed" else "baseline")
        results[key] = row

    for row, hz in [(baseline, 420), (results["pitch"], 840), (results["voice"], 155),
                    (results["every"], 420), (results["pause"], 420), (results["volume"], 420)]:
        assert all(abs(f - hz) <= 6 for f in row["dominant_hz"]), (hz, row)
    ratio = results["volume"]["rms"] / baseline["rms"]
    assert 0.47 < ratio < 0.53, ratio
    results["volume"]["rms_ratio"] = round(ratio, 4)
    first, second = (results[k]["dominant_hz"] for k in ("variation", "seed"))
    for pitches in (first, second):
        assert max(pitches) - min(pitches) > 15, pitches
        assert all(abs(12 * math.log2(f / 420)) <= 7.1 for f in pitches), pitches
    assert max(abs(a - b) for a, b in zip(first, second)) > 15, (first, second)
    restored = render("restored seed", dict(BASE, variation=results["variation"]["sample"]))
    assert restored["pcm_sha256"] == results["variation"]["pcm_sha256"]
    results["seed"]["repeatable_pcm"] = True

    # customSound is a static string. Import both tones before the pair and
    # change only the selector, exercising both name and media ID resolution.
    name, _ = import_tone(request, 500)
    _, media_id = import_tone(request, 800)
    by_name = render("custom by name", dict(BASE, voice=9, customSound=name), custom_hz=500)
    by_id = render("custom by ID", dict(BASE, voice=9, customSound=media_id), custom_hz=800)
    assert by_name["pcm_sha256"] != by_id["pcm_sha256"]
    assert by_name["preview_sha256"] == by_id["preview_sha256"] == baseline["preview_sha256"]
    custom = dict(voice=9, changed=True, by_name=by_name, by_media_id=by_id)
    return dict(fixture=dict(text=TEXT, fps=FPS, frames=FRAMES, preview_frame=PREVIEW,
                             sample_rate=RATE, parameters=BASE), baseline=baseline, results=results,
                customSound=custom)


def main():
    binary = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / "target/release/exomotion"
    digest = hashlib.sha256(binary.read_bytes()).hexdigest()
    with tempfile.TemporaryDirectory(prefix="exo-blips-") as folder:
        env = dict(os.environ, EXOMOTION_PROJECT_PATH=folder + "/active.json",
                   EXOMOTION_PROJECTS_DIR=folder + "/library", TMPDIR=folder)
        with subprocess.Popen([binary, "mcp-stdio"], cwd=folder, env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
            try:
                report = check(proc)
            finally:
                proc.stdin.close()
                proc.wait(timeout=15)
    assert digest == hashlib.sha256(binary.read_bytes()).hexdigest(), "Executable changed during test"
    report["binary_sha256"] = digest
    OUTPUT.parent.mkdir(exist_ok=True, parents=True)
    OUTPUT.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    print("7 Text Blips audio controls and static customSound passed", OUTPUT)


if __name__ == "__main__":
    main()
