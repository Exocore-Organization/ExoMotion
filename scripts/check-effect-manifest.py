"""Validate the published v4 inventory with Python alone, without regenerating it.

Usage: python3 scripts/check-effect-manifest.py [path/to/manifest.json]
Checks recorded evidence for consistency. Does not rerun render or device tests.
"""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
from pathlib import Path
import re
import struct

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "shared/assets/effects"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read(path):
    def unique(pairs):
        obj = dict(pairs)
        require(len(obj) == len(pairs), f"duplicate JSON key in {path}")
        return obj
    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def check_art(pack_hash):
    data = (ROOT / "app/assets/effect-art.bin").read_bytes()
    require(sha256(data).hexdigest() == pack_hash, "art pack hash")
    art = read(ROOT / "shared/effect-art.json")
    offset, names = 0, []
    while offset < len(data):
        n, size = struct.unpack_from("<HI", data, offset)
        offset += 6
        names.append(data[offset:offset + n].decode())
        offset += n
        require(size >= 12 and data[offset:offset + 4] == b"RIFF"
                and data[offset + 8:offset + 12] == b"WEBP"
                and struct.unpack_from("<I", data, offset + 4)[0] + 8 == size, "bad WebP header")
        offset += size
    require(offset == len(data) and sorted(names) == sorted(art), "packed artwork index")
    return art


def option_label(field, text):
    # Compare names independently of numeric order, including sparse menus.
    if field == "direction":
        text = {"φ": "twist", "r": "radial", "φr": "spiral", "x": "horizontal",
                "y": "vertical", "xy": "both"}.get(text.lower(), text)
    elif field in ("channel", "typex", "typey"):
        text = {"Lum": "luminance", "R": "red", "G": "green", "B": "blue", "A": "alpha"}.get(text, text)
    elif field == "component" and text == "Letter":
        text = "Character"
    return re.sub(r"[ (),]", "", text.casefold().replace("grey", "gray"))


def check_reference(row, params, enabled):
    docs = {p["id"]: p for p in row["documented_parameters"]}
    require(len(docs) == len(row["documented_parameters"]), "duplicate public control")
    xml = row["reference"]
    require(bool(xml) == bool(row["url"]), "reference provenance")
    if xml:
        require(xml["id"] == row["id"] and [(p["id"], p["kind"]) for p in xml["controls"]]
                == [(k, v["type"]) for k, v in docs.items()], "XML controls")
        for digest in (xml["sha256"], row["page_sha256"], row["source_assets"]["reference_art_sha256"]):
            require(re.fullmatch("[a-f0-9]{64}", digest), "reference digest")
    else:
        require(not docs, "local effect has public controls")
    article = row["public_comparison"]
    if article is not None:
        require(xml and article["page_sha256"] == row["page_sha256"] and article["rows"] == len(docs)
                and article["xml_id"] and article["tables_match"] and not article["missing_sections"],
                "article comparison")
    aliases = row["legacy_parameter_aliases"]
    require(not params.keys() & aliases.keys() and set(aliases.values()) <= params.keys(), "legacy aliases")
    mapping = row["reference_to_runtime"]
    require(mapping.keys() <= docs.keys() and all(mapping.get(k) == aliases[k] for k in docs.keys() & aliases.keys()),
            "public aliases")
    targets = {k: mapping.get(k, k) for k in docs}
    require(len(set(targets.values())) == len(docs), "public controls share a target")
    require(row["unmatched_controls"] == [k for k, v in targets.items() if v not in enabled], "unmatched controls")
    depth = row["reference_depth_controls"]
    require(set(depth) == {k for k, v in targets.items() if docs[k]["type"] == "xyz" and params[v]["type"] == "point"},
            "depth components")
    require(set(depth.values()) <= enabled - set(targets.values()), "invalid depth control")
    require(row["local_only_controls"] == [k for k in params if k not in targets.values() and k not in depth.values()], "local controls")
    choices = row["reference_choice_indices"]
    require(choices.keys() == {k for k, v in docs.items() if v.get("choices")}, "choice fields")
    for field, indices in choices.items():
        public = docs[field]["choices"]
        options = params[targets[field]]["options"]
        require(sorted(indices) == sorted(str(p["value"]) for p in public)
                and len(set(indices.values())) == len(public), f"{field} choice IDs")
        for p in public:
            i = indices[str(p["value"])]
            require(type(i) is int and 0 <= i < len(options)
                    and option_label(field, p["label"]) == option_label(field, options[i]),
                    f"{field} choice {p['label']} mapped to {i}")


def check_evidence(row, enabled, binary_hash):
    checks, flags = row["checks"], row["progress"]
    for flag, value in (("discovered", True), ("native_dispatch", bool(row["stage"])),
                        ("public_reference", bool(row["reference"])), ("targeted_assertions", bool(row["evidence"])),
                        ("comparison", row["public_comparison"] is not None),
                        ("mcp_bounds", checks["mcp_boundaries"] is not None)):
        require(flags[flag] is value, flag)
    for field in ("mcp_boundaries", "single_control_pixels"):
        if checks[field] is not None:
            require(checks[field].keys() == enabled, f"{field} coverage")
    pixels = checks["single_control_pixels"] or {}
    changed = {k for k, p in pixels.items() if p["changed"] or p.get("conditional", {}).get("changed")}
    pending = pixels.keys() - changed
    require(sorted(row["unconfirmed_pixel_controls"]) == sorted(pending), "unconfirmed pixels")
    other = checks["non_pixel_evidence"]
    require(other.keys() <= pending, "non-pixel controls")
    audio = checks.get("mp4_audio")
    if audio:
        require(row["key"] == "textblips" and audio["binary_sha256"] == binary_hash, "audio build")
    for field in other:
        if audio:
            probe = audio["customSound"] if field == "customSound" else audio["results"][field]
            require(probe["changed"] is True, f"{field} audio evidence")
        else:
            test = {("hsl", "range"): "hsl_range_shows_one_band_and_preserves_the_others",
                    ("particles", "more"): "particle_more_expands_and_collapses_extra_fields"}
            require(test.get((row["key"], field)) in row["evidence"], f"{field} inspector evidence")
    require(checks["unresolved_controls"] == sorted(enabled - changed - other.keys()), "unresolved controls")
    primary, detail = checks["mcp_track"] or {}, checks["mcp_detail"] or {}
    require(flags["same_frame"] is any(p.get("changed_at_same_frame") for p in (primary, detail)), "same-frame evidence")
    portable, full = "mcp_track", "mcp_444"
    if flags.get("preview_mp4_automatic") is not None:
        profile = primary["chroma"]
        require(profile in ("420", "444") and "mp4_after_"+profile+"_mae" in primary, "automatic chroma")
        require(flags["preview_mp4_automatic"] is (max(primary["mp4_rgb_mae"]) < 9), "automatic comparison")
        if profile == "444":
            portable, full = "mcp_compatible", "mcp_track"
    for name, flag in ((portable, "preview_mp4_420"), (full, "preview_mp4_444"),
                       ("mcp_detail", None), ("panorama_video", None)):
        probe = checks.get(name) or {}
        if "track" in probe:
            require(probe["track"] in enabled, f"{name} track")
        errors = probe.get("mp4_rgb_mae")
        if errors is not None:
            require(len(errors) == (13 if name == "panorama_video" else 3)
                    and all(0 <= x <= 255 for x in errors), f"{name} decoded frames")
        if flag:
            require(flags[flag] is (max(errors) < 9 if errors else None), flag)
    if "mcp_presets" in checks:
        presets = {p["code"]: p["name"] for p in row["presets"]}
        require({k: v["name"] for k, v in checks["mcp_presets"].items()} == presets, "preset evidence")
    require(row["full_acceptance"] is False, "v4 evidence cannot establish full acceptance")


def check_effect(row, art, binary_hash):
    key = row["key"]
    path = ASSETS / f"{key}.json"
    d = read(path)
    require(sha256(path.read_bytes()).hexdigest() == row["source_assets"]["descriptor_sha256"], "descriptor hash")
    require(d["id"] == key and d.get("canonical", key) == row["id"] and d.get("documentation") == row["url"]
            and row["project_id"] == "absent." + key and row["aliases"] == [row["project_id"], key], "identity")
    params = {p["id"]: dict(p) for p in row["parameters"]}
    enabled = params.keys() - set(row["unsupported_controls"])
    require(sorted(row["unsupported_controls"]) == sorted(params.keys() - enabled), "disabled controls")
    for name, p in params.items():
        mode = "linear, bezier, hold"
        if p["type"] in ("choice", "switch"):
            mode = "hold"
        elif p["type"] == "text" or (key, name) == ("facetrack", "target"):
            mode = "static"
        require(p.pop("animation") == (mode if name in enabled else "blocked"), f"{name} animation")
    require(len(params) == len(row["parameters"]) and list(params.values()) == d["params"], "descriptor controls")
    require([p["name"] for p in row["xml_properties"]] == list(params), "property names")
    presets = {p["code"]: p for p in row["presets"]}
    require(len(presets) == len(row["presets"]) and presets[""]["params"] == {}
            and all(p["params"].keys() <= enabled for p in presets.values()), "preset IDs or fields")
    for i, p in enumerate(d.get("presets", []), 1):
        saved = presets[f"{i:02}"]
        require(saved["name"] == p["name"] and saved["params"] == p["params"], "descriptor presets")
    tile = row["thumbnail"]
    require(tile["key"] == key and tile["kind"] == art[key]
            and tile["presets"] == sorted(k for k in art if k.startswith(key + "@"))
            and {k.split("@", 1)[1] for k in tile["presets"] if not k.endswith("@")} == set(presets)-{""},
            "art bindings")
    check_reference(row, params, enabled)
    check_evidence(row, enabled, binary_hash)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", nargs="?", type=Path, default=ROOT / "shared/effect-manifest.json")
    report = read(parser.parse_args().manifest)
    require(report["version"] == report["project_effect_version"] == 4, "expected a v4 effect manifest")
    rows = report["effects"]
    keys = read(ASSETS / "index.json")
    require([r["key"] for r in rows] == keys and len(keys) == len(set(keys)) == len({r["id"] for r in rows}),
            "catalog identity or order")
    art = check_art(report["art_pack_sha256"])
    require({name.split("@")[0] for name in art} == set(keys), "unknown artwork key")
    cases = read(ROOT / "scripts/effect-cases.json")
    require(cases == {r["key"]: [r["implementation"], r["verification_target"]] for r in rows}, "effect cases")
    bindings = defaultdict(list)
    for row in rows:
        try:
            check_effect(row, art, report["native_binary_sha256"])
        except (ValueError, KeyError, TypeError, IndexError) as error:
            raise ValueError(f"{row['key']} / {error}") from error
        if row["reference"]:
            bindings[row["thumbnail"]["reference_only"]].append(row["key"])
    require({k: sorted(v) for k, v in bindings.items() if len(v) > 1}
            == {k: sorted(v) for k, v in report["duplicate_art"].items()}, "shared reference artwork")
    extra = report["additional_xml"]
    require(len({e["file"] for e in extra}) == len(extra)
            and all(e["status"] == "reference only" and e["proposed_alias"] == report["legacy_import_hints"].get(e["id"])
                    for e in extra), "additional XML metadata")
    controls = sum(len(r["documented_parameters"]) for r in rows)
    options = sum(len(v) for r in rows for v in r["reference_choice_indices"].values())
    unresolved = sum(len(r["checks"]["unresolved_controls"]) for r in rows)
    print(f"Manifest consistent for {len(rows)} effects, {controls} public controls, {options} menu values, "
          f"{len(art)} tiles and {len(extra)} additional XML definitions.")
    print(f"{unresolved} enabled controls unresolved. Recorded statuses {dict(Counter(r['status'] for r in rows))}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError, IndexError, struct.error) as exc:
        raise SystemExit(f"Manifest check failed: {exc}")
