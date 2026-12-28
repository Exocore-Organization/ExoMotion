"""Summarize a completed MCP video sweep and check-effect-output.py diagnostics."""

import json
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
AUDIT = ROOT / "target/effect-audit"
DOCS = ROOT / "docs/effect-checks"
FRAMES = (0, 6, 12)


def peak(row):
    values = row["mp4_rgb_mae"]
    if len(values) != len(FRAMES):
        raise ValueError("Expected measurements at frames 0, 6 and 12")
    return max(values), FRAMES[values.index(max(values))]


def report(video, detail, full, errors):
    digest = video["binary_sha256"]
    if not digest or any(r["binary_sha256"] != digest for r in (detail, full, errors)):
        raise ValueError("Chroma reports refer to different builds. Rerun the sweep.")
    video, detail, full = (r["results"] for r in (video, detail, full))
    limit = errors["threshold"]
    if limit != 9 or not video:
        raise ValueError("Expected the complete video sweep with a limit of 9")
    failed = {k for k, r in video.items() if peak(r)[0] >= limit}
    samples = {(r["key"], r["frame"]): r for r in errors["frames"]}
    expected = {(k, f) for k in failed for f in FRAMES}
    if (set(full) != failed or not failed <= detail.keys()
            or samples.keys() != expected or len(samples) != len(errors["frames"])):
        raise ValueError("Retry reports or frame diagnostics do not match the failed effects")

    rows, changes = [], []
    conversion_count = encoded_count = 0
    for key in sorted(failed):
        base, large, review = video[key], detail[key], full[key]
        for field in ("track", "end_value"):
            if base[field] != review[field]:
                raise ValueError(f"4:4:4 edit mismatch for {key}")
        if any(base[f] != large[f] for f in ("track", "end_value")):
            changes.append(f"The 384 px test for `{key}` changed the edit from "
                           f"`{base['track']}={base['end_value']}` to `{large['track']}={large['end_value']}`.")
        conversion, encoded = [], []
        for i, frame in enumerate(FRAMES):
            sample = samples[key, frame]
            if (sample["h264_420"] != base["mp4_rgb_mae"][i]
                    or sample["h264_444"] != review["mp4_rgb_mae"][i]):
                raise ValueError(f"Frame measurements disagree for {key} at {frame}")
            if sample["h264_420"] >= limit:
                group = conversion if sample["converted"] >= limit else encoded
                group.append(str(frame))
        conversion_count += len(conversion)
        encoded_count += len(encoded)
        scores = [f"{value:.4f} ({frame})" for value, frame in map(peak, (base, large, review))]
        converted = samples[key, peak(base)[1]]["converted"]
        rows.append(f"| `{key}` | {scores[0]} | {converted:.4f} | {', '.join(conversion) or '—'} "
                    f"| {', '.join(encoded) or '—'} | {scores[1]} | {scores[2]} |")

    residual = max(max(r["mp4_after_420_mae"]) for r in video.values())
    large_pass, review_pass = (sum(peak(run[k])[0] < limit for k in failed) for run in (detail, full))
    return "\n".join([
        "# Native preview and H.264 color fidelity",
        "",
        f"**{len(video) - len(failed)} of {len(video)} effects passed** the default 128 × 128 export check. "
        f"Each sampled frame must have a mean absolute RGB error below {limit} on a 0–255 scale. "
        "The check compares decoded video with the native preview at frames 0, 6 and 12.",
        "",
        f"Of the {conversion_count + encoded_count} failing frames, {conversion_count} reached the limit "
        f"when FFmpeg converted the preview to 4:2:0 and back to RGB without compression. "
        f"The other {encoded_count} crossed the limit only after H.264 encoding. "
        f"Across the full sweep, the largest error between decoded video and the converted preview was {residual:.4f}.",
        "",
        "## Effects that failed the default check",
        "",
        "Peaks show the error followed by the frame number in parentheses. "
        "Conversion error uses the frame with the largest default error. "
        "The next two columns group failing frame numbers by when the error first reached the limit.",
        "",
        "| Effect | 128 px 4:2:0 peak | Conversion error | Conversion alone | After encoding only | 384 px 4:2:0 peak | 128 px 4:4:4 peak |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
        *rows,
        "",
        f"Of these {len(failed)} effects, {large_pass} passed at 384 × 384 and {review_pass} passed "
        "with desktop 4:4:4 at 128 × 128. The desktop review profile preserves full color resolution "
        "and lowers the encoder's CRF from 15 to 10. Both changes affect the result. "
        "The original failures remain in the default count.",
        *changes,
        "",
        "[Compare the frames](chroma-checks.png) · [Frame measurements](chroma-errors.json)",
        "",
        f"Binary SHA-256 `{digest}`",
        "",
        "After the three MCP video sweeps and `scripts/check-effect-output.py`, "
        "run `python3 scripts/report-effect-chroma.py` to rebuild this report.",
        "",
    ])


if __name__ == "__main__":
    sources = [AUDIT / f"mcp-{mode}.json" for mode in ("video", "detail", "444")]
    sources.append(DOCS / "chroma-errors.json")
    markdown = report(*(json.loads(path.read_text()) for path in sources))
    (DOCS / "chroma.md").write_text(markdown, encoding="utf-8")
