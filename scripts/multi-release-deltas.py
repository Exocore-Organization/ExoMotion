#!/usr/bin/env python3
"""Plan or explicitly generate verified direct deltas from several official releases."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile
from urllib.parse import urlsplit
from urllib.request import HTTPSHandler, HTTPRedirectHandler, Request, build_opener
from android_identity import compatible_apk_tags

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"
REPO = "Exocore-Organization/ExoMotion"
API = f"https://api.github.com/repos/{REPO}/releases"
DOWNLOAD = f"https://github.com/{REPO}/releases/download"
MAX_ASSET = 256 * 1024 * 1024
MAX_METADATA = 16 * 1024 * 1024
MAX_BASES = 8
APKS = {f"apk-{label}": f"ExoMotion-{label}-release.apk"
        for label in ("32bit", "64bit", "x86", "x86_64")}
DESKTOP = {"windows-x64": "ExoMotion.exe", "linux-amd64": "exomotion-linux-amd64",
           "linux-i386": "exomotion-linux-i386", "deb-amd64": "exomotion_{ver}-1_amd64.deb",
           "deb-i386": "exomotion_{ver}-1_i386.deb"}
KINDS = APKS | DESKTOP


def version(tag):
    if not isinstance(tag, str) or not re.fullmatch(r"v(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", tag):
        raise ValueError(f"Stable vX.Y.Z tag required: {tag!r}")
    return tuple(map(int, tag[1:].split(".")))


def artifact_name(kind, tag):
    return KINDS[kind].format(ver=tag[1:])


def sha(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def real_file(path):
    return path.is_file() and not path.is_symlink()


class GitHubRedirect(HTTPRedirectHandler):
    """Never follow arbitrary publisher-supplied endpoints."""
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        u = urlsplit(newurl)
        if u.scheme != "https" or u.username or u.password or u.port not in (None, 443) or u.hostname not in {
            "api.github.com", "github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com",
        }:
            raise ValueError("Unexpected GitHub redirect")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


OPENER = build_opener(HTTPSHandler(), GitHubRedirect())


def request(url):
    return OPENER.open(Request(url, headers={"User-Agent": "ExoMotion-multibase-deltas",
                                           "Accept": "application/vnd.github+json" if url.startswith(API) else "application/octet-stream"}), timeout=30)


def api_json(url):
    with request(url) as response:
        raw = response.read(MAX_METADATA + 1)
    if len(raw) > MAX_METADATA:
        raise ValueError("Release metadata exceeds limit")
    return json.loads(raw)


def read_index(path):
    if not real_file(path) or path.stat().st_size > MAX_METADATA:
        raise ValueError("Invalid release index")
    rows = json.loads(path.read_bytes())
    if not isinstance(rows, list):
        raise ValueError("Release index must be a JSON array of GitHub release records")
    return rows


def stable_releases(rows, target, minimum):
    releases = {}
    for row in rows:
        if not isinstance(row, dict) or row.get("draft") is not False or row.get("prerelease") is not False:
            continue
        try:
            tag = row.get("tag_name")
            v = version(tag)
        except ValueError:
            continue
        if version(minimum) <= v < version(target):
            if tag in releases:
                raise ValueError(f"Duplicate stable release {tag}")
            releases[tag] = row
    return releases


def select_bases(rows, target, minimum, last, include, anchors):
    releases = stable_releases(rows, target, minimum)
    # Compatibility anchors and explicitly requested tags take precedence
    # over the rolling recent-release window. Stable release dates are not
    # used to infer semantic version ordering.
    tags = []
    for tag in anchors:
        if not version(minimum) <= version(tag) < version(target):
            continue
        if tag not in releases:
            print(f"SKIP compatibility anchor {tag}: no eligible public stable release; full fallback")
        elif tag not in tags:
            tags.append(tag)
    for tag in include:
        if tag not in releases:
            raise ValueError(f"Additional base {tag} is not an eligible public stable release")
        if tag not in tags:
            tags.append(tag)
    for tag in sorted(releases, key=version, reverse=True)[:last]:
        if tag not in tags:
            tags.append(tag)
    if len(tags) > MAX_BASES:
        raise ValueError(f"At most {MAX_BASES} bases per run")
    return [(tag, releases[tag]) for tag in tags]


def official_asset(release, tag, name):
    rows = release.get("assets")
    if not isinstance(rows, list):
        return None
    matches = [r for r in rows if isinstance(r, dict) and r.get("name") == name]
    if len(matches) != 1:
        return None
    a = matches[0]
    digest = a.get("digest")
    size = a.get("size")
    url = f"{DOWNLOAD}/{tag}/{name}"
    if (a.get("state") != "uploaded" or type(size) is not int or not 0 < size <= MAX_ASSET
            or not isinstance(digest, str) or not re.fullmatch(r"sha256:[0-9a-f]{64}", digest)
            or a.get("browser_download_url") != url):
        return None
    return {"name": name, "size": size, "sha256": digest[7:], "url": url}


def checked(path, asset):
    return real_file(path) and path.stat().st_size == asset["size"] and sha(path) == asset["sha256"]


def download_asset(asset, destination):
    # Cache writes are staged; existing files, including bad copies, are
    # never overwritten. The explicit execute mode is the only network path.
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.parent.is_symlink() or destination.exists() or destination.is_symlink():
        raise ValueError(f"Refusing to overwrite cache: {destination}")
    with tempfile.TemporaryDirectory(prefix=".fetch-", dir=destination.parent) as tmp:
        staged = Path(tmp) / "asset"
        total = 0
        h = hashlib.sha256()
        deadline = time.monotonic() + 15*60
        with request(asset["url"]) as response, staged.open("xb") as f:
            while True:
                if time.monotonic() > deadline:
                    raise ValueError(f"Timed out fetching {asset['name']}")
                block = response.read(min(1024 * 1024, asset["size"] + 1 - total))
                if not block:
                    break
                total += len(block)
                if total > asset["size"]:
                    raise ValueError(f"Download exceeds official length: {asset['name']}")
                h.update(block)
                f.write(block)
        if total != asset["size"] or h.hexdigest() != asset["sha256"]:
            raise ValueError(f"Official source checksum/length mismatch: {asset['name']}")
        os.link(staged, destination)


def manifest_name(tag, target, family):
    return (f"APK-DELTAS-{tag}-to-{target}-release.json" if family == "apk"
            else f"DESKTOP-DELTAS-{tag}-to-{target}.json")


def run(*args):
    subprocess.run([str(x) for x in args], cwd=ROOT, check=True)


def verify_manifests(directory, target, family):
    if family == "apk":
        run(sys.executable, SCRIPTS / "check-apk-deltas.py", target, directory)
    else:
        run(sys.executable, SCRIPTS / "desktop-deltas.py", "verify", "--new", target, "--directory", directory)


def get_generator():
    configured = os.environ.get("EXOMOTION_DELTA_GENERATOR")
    if not configured:
        run("cargo", "build", "--locked", "--release", "-p", "exomotion-tools", "--bin", "exodelta")
        configured = str(Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "release/exodelta")
    generator = Path(configured).resolve()
    if not generator.is_file() or not os.access(generator, os.X_OK):
        raise ValueError(f"Missing exodelta executable: {generator}")
    return generator


def parse_base_dirs(values):
    dirs = {}
    for value in values:
        tag, sep, path = value.partition("=")
        version(tag)
        if not sep or not path or tag in dirs:
            raise ValueError("Use a single --base-dir vX.Y.Z=/verified/directory per base")
        p = Path(path).resolve(strict=True)
        if not p.is_dir():
            raise ValueError(f"Not a directory: {p}")
        dirs[tag] = p
    return dirs


def plan(args, bases):
    selected = set(args.kind or KINDS)
    dirs = parse_base_dirs(args.base_dir)
    for tag in dirs:
        if tag not in dict(bases):
            raise ValueError(f"--base-dir {tag} was not selected; add --include {tag}")
        if dirs[tag] == args.new_dir:
            raise ValueError("Old and new artifact directories must differ")
    jobs = []
    existing = set()
    total = 0
    for tag, release in bases:
        for kind in KINDS:
            if kind not in selected:
                continue
            family = "apk" if kind in APKS else "desktop"
            if family == "apk" and not compatible_apk_tags(tag, args.target):
                print(f"SKIP {tag} {kind}: Android install identity changed; full fresh APK only")
                continue
            manifest = args.new_dir / manifest_name(tag, args.target, family)
            if manifest.exists() or manifest.is_symlink():
                existing.add(family)
                print(f"EXISTS {tag} {family}: existing manifest retained; no overwrite")
                continue
            target = args.new_dir / artifact_name(kind, args.target)
            if not real_file(target) or not 0 < target.stat().st_size <= MAX_ASSET:
                print(f"SKIP {tag} {kind}: missing or invalid final target")
                continue
            a = official_asset(release, tag, artifact_name(kind, tag))
            if a is None:
                print(f"SKIP {tag} {kind}: no exact SHA-256/length official base; full fallback")
                continue
            cache = args.cache_dir / tag / a["name"]
            source = dirs.get(tag, cache.parent) / a["name"]
            if source.exists() or source.is_symlink():
                if not checked(source, a):
                    raise ValueError(f"Base checksum mismatch; remove only the bad cache or supply exact official bytes: {source}")
                transfer = 0
            elif tag in dirs:
                print(f"SKIP {tag} {kind}: supplied base directory lacks {a['name']}")
                continue
            else:
                transfer = a["size"]
            total += transfer
            jobs.append((tag, kind, a, source, target, transfer))
            print(f"PLAN {tag} -> {args.target} {kind}: {transfer:,} download bytes")
    return jobs, total, existing


def validation_helpers():
    # Reuse the exact platform/signature checks from the existing generators.
    def load(name, filename):
        spec=importlib.util.spec_from_file_location(name,SCRIPTS/filename)
        module=importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module
    return load("multi_apk","generate-apk-deltas.py"),load("multi_desktop","desktop-deltas.py")


def target_validation(args,jobs):
    apk,desktop=validation_helpers()
    default_sdk=Path(os.environ.get("ANDROID_SDK_ROOT",os.environ.get("ANDROID_HOME",Path.home()/"Android/Sdk")))
    build_tools=Path(os.environ.get("EXOMOTION_ANDROID_BUILD_TOOLS",default_sdk/"build-tools"/os.environ.get("ANDROID_BUILD_TOOLS","35.0.0")))
    pin=(ROOT/"packaging/android/release-cert.sha256").read_text().strip()
    def inspect(kind,path,tag):
        if kind in APKS:
            return apk.inspect(path,tag,"release",apk.ABIS[kind[4:]],build_tools/"aapt2",build_tools/"apksigner",pin)
        return desktop.artifact(path,kind,tag)
    checked_targets={}
    for _,kind,_,_,target,_ in jobs:
        if kind not in checked_targets:
            # Fail before fetching old installers if the target is not a
            # correctly signed/versioned final release artifact.
            checked_targets[kind]=inspect(kind,target,args.target)
    return inspect,checked_targets


def generate_group(args, tag, jobs, generator, inspect, targets):
    # Work in an isolated same-filesystem directory. Generators reconstruct
    # every result and their separate verifiers read final target bytes.
    with tempfile.TemporaryDirectory(prefix=".multibase-", dir=args.new_dir) as tmp:
        stage = Path(tmp)
        old_dir = stage / "old"
        output = stage / "verified"
        old_dir.mkdir()
        output.mkdir()
        compatible=[]
        for job in jobs:
            _,kind,asset,source,target,_=job
            if not checked(source, asset):
                raise ValueError(f"Base changed since planning: {source}")
            # Copy/hard-link only exact full artifacts. No old directory modified.
            try:
                os.link(source, old_dir / asset["name"])
            except OSError:
                shutil.copyfile(source, old_dir / asset["name"])
            if not checked(old_dir / asset["name"], asset):
                raise ValueError("Base changed during staging")
            try:
                source_info=inspect(kind,old_dir/asset["name"],tag)
                if kind in APKS and (source_info[0]!=targets[kind][0] or source_info[1]>=targets[kind][1]):
                    raise ValueError("APK signer/versionCode mismatch")
            except (ValueError,OSError,subprocess.CalledProcessError,zipfile.BadZipFile) as error:
                print(f"SKIP {tag} {kind}: incompatible verified old artifact ({error}); full fallback")
                continue
            os.link(target, output / target.name)
            compatible.append(job)
        jobs=compatible
        android = [kind[4:] for _, kind, *_ in jobs if kind in APKS]
        desktop = [kind for _, kind, *_ in jobs if kind in DESKTOP]
        families = []
        if android:
            cmd = [sys.executable, SCRIPTS / "generate-apk-deltas.py", "--from-tag", tag,
                   "--to-tag", args.target, "--old-dir", old_dir, "--new-dir", output,
                   "--output-dir", output, "--generator", generator,
                   "--min-savings-percent", args.apk_min_savings]
            for label in android:
                cmd.extend(["--abi", label])
            if os.environ.get("EXOMOTION_ANDROID_BUILD_TOOLS"):
                tools = Path(os.environ["EXOMOTION_ANDROID_BUILD_TOOLS"])
                cmd.extend(["--apksigner", tools / "apksigner", "--aapt2", tools / "aapt2"])
            run(*cmd)
            families.append("apk")
        if desktop:
            cmd = [sys.executable, SCRIPTS / "desktop-deltas.py", "generate", "--old", tag,
                   "--new", args.target, "--old-dir", old_dir, "--new-dir", output, "--output", output,
                   "--generator", generator, "--min-savings-percent", args.desktop_min_savings]
            for kind in desktop:
                cmd.extend(["--kind", kind])
            run(*cmd)
            families.append("desktop")
        publish = []
        expected = {kind: (asset, target) for _,kind,asset,_,target,_ in jobs}
        abi_label = {"armeabi-v7a":"apk-32bit","arm64-v8a":"apk-64bit","x86":"apk-x86","x86_64":"apk-x86_64"}
        for family in families:
            verify_manifests(output, args.target, family)
            manifest = output / manifest_name(tag, args.target, family)
            rows = json.loads(manifest.read_text())["deltas"]
            if not rows:
                print(f"SKIP {tag} {family}: no patch met savings threshold; full fallback")
                continue
            for row in rows:
                kind = abi_label[row["abi"]] if family=="apk" else row["kind"]
                asset,target = expected[kind]
                if (row["baseSha256"],row["baseSize"]) != (asset["sha256"],asset["size"]):
                    raise ValueError("Generated patch base does not match verified GitHub asset")
                if (row["targetSha256"],row["targetSize"]) != (sha(target),target.stat().st_size):
                    raise ValueError("Generated patch target changed during verification")
            publish.extend(output / row["patchName"] for row in rows)
            publish.append(manifest)
        if any((args.new_dir / p.name).exists() or (args.new_dir / p.name).is_symlink() for p in publish):
            raise ValueError("Existing output collision; never overwriting release assets")
        created = []
        try:
            # Link manifests last. The verifier exposes only referenced patches.
            for p in sorted(publish, key=lambda p: p.suffix == ".json"):
                dest = args.new_dir / p.name
                os.link(p, dest)
                created.append(dest)
        except Exception:
            for p in created:
                p.unlink()
            raise
        print(f"VERIFIED {tag}: {sum(p.suffix=='.exodelta' for p in publish)} direct patches, no upload")
        return len(publish)


def main():
    policy = json.loads((SCRIPTS/"delta-policy.json").read_text())
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("target", help="Future stable target tag, e.g. v1.4.2")
    p.add_argument("new_dir", type=Path, help="Final signed official target artifacts")
    p.add_argument("--last", type=int, default=policy["recentBases"], help="Rolling recent prior stable compatible bases (policy default)")
    p.add_argument("--include", action="append", default=[], help="Additional exact stable source tag (repeat)")
    p.add_argument("--min-base", default=policy["minimumBase"], help="Oldest supported delta-aware version")
    p.add_argument("--no-anchors",action="store_true", help="Disable compatibility anchors from delta-policy.json for this run")
    p.add_argument("--kind", action="append", choices=KINDS, help="Limit to specific APK/desktop types (repeat)")
    p.add_argument("--cache-dir", type=Path, default=ROOT / "target/delta-bases")
    p.add_argument("--base-dir", action="append", default=[], help="Use existing exact official sources: vOLD=/dir (repeat)")
    p.add_argument("--release-index", type=Path, help="Offline saved public GitHub release JSON array; no downloads allowed")
    p.add_argument("--execute", action="store_true", help="Explicitly fetch missing verified bases and generate; default is metadata-only plan")
    p.add_argument("--max-download-mib", type=int, default=policy["maxDownloadMiB"], help="Total uncached source download budget")
    p.add_argument("--apk-min-savings", type=int, default=policy["apkMinimumSavingsPercent"])
    p.add_argument("--desktop-min-savings", type=int, default=policy["desktopMinimumSavingsPercent"])
    args = p.parse_args()
    version(args.target)
    version(args.min_base)
    if not 0 <= args.last <= MAX_BASES or not 10 <= args.apk_min_savings <= 99 or not 1 <= args.desktop_min_savings <= 99 or args.max_download_mib < 0:
        p.error("Invalid base count, savings thresholds or download budget")
    args.new_dir = args.new_dir.resolve(strict=True)
    args.cache_dir = args.cache_dir.resolve()
    if not args.new_dir.is_dir() or args.cache_dir == args.new_dir:
        p.error("Use separate target and cache directories")
    anchors=[] if args.no_anchors else policy["compatibilityAnchors"]
    for tag in anchors+args.include:
        version(tag)
    if len(anchors)+len(args.include)>MAX_BASES*2:
        p.error("Too many explicit tags")
    if args.release_index:
        rows = read_index(args.release_index)
    else:
        # Public metadata only; at most the 100 latest publication records,
        # with exact additional older tags fetched separately on request.
        rows = api_json(f"{API}?per_page=100")
        if not isinstance(rows, list):
            raise ValueError("Invalid GitHub release list")
        known = {r.get("tag_name") for r in rows if isinstance(r, dict)}
        for tag in dict.fromkeys(anchors+args.include):
            if tag not in known and version(args.min_base)<=version(tag)<version(args.target):
                try:
                    rows.append(api_json(f"{API}/tags/{tag}"))
                except OSError as error:
                    if tag in args.include:
                        raise
                    print(f"Could not read compatibility anchor {tag}: {error}")
    bases = select_bases(rows, args.target, args.min_base, args.last, args.include, anchors)
    jobs, _, existing = plan(args, bases)
    # Budget is hard and applied by whole source release. Pinned compatibility
    # bases are considered first; do not silently spend on an unchecked chain.
    remaining=args.max_download_mib*2**20
    eligible=[]
    for tag,_ in bases:
        group=[job for job in jobs if job[0]==tag]
        needed=sum(job[-1] for job in group)
        if needed>remaining:
            print(f"SKIP {tag}: {needed:,} uncached bytes exceed remaining budget {remaining:,}; full fallback")
        else:
            eligible.extend(group)
            remaining-=needed
    jobs=eligible
    download_bytes=sum(job[-1] for job in jobs)
    print(f"Selected {len(bases)} bases; {len(jobs)} budgeted new artifact pairs; {download_bytes:,} uncached bytes ({download_bytes/2**20:.1f} MiB).")
    if not args.execute:
        print("Plan only; no asset download, generation or publication. Add --execute to proceed.")
        return
    if args.release_index and download_bytes:
        raise ValueError("Offline release index requires all selected official sources in cache or --base-dir")
    # Verify existing manifests without replacing them; generated patches
    # additionally undergo full reconstruction with each exact source.
    for family in existing:
        verify_manifests(args.new_dir, args.target, family)
    if not jobs:
        print("No new pairs to generate; full artifacts remain the fallback.")
        return
    args.cache_dir.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(args.cache_dir).free < download_bytes:
        raise ValueError("Insufficient source cache space")
    worst_output = sum(target.stat().st_size for *_, target, transfer in jobs)
    # A cache on another filesystem requires one base group's temporary
    # source copies, and reconstruction needs one target-sized temporary file.
    max_source_group = max(sum(job[2]["size"] for job in jobs if job[0] == tag) for tag,_ in bases)
    needed_output = worst_output + max_source_group + max(target.stat().st_size for *_, target, transfer in jobs)
    if args.cache_dir.stat().st_dev == args.new_dir.stat().st_dev:
        needed_output += download_bytes
    if shutil.disk_usage(args.new_dir).free < needed_output:
        raise ValueError("Insufficient target staging space (worst-case patch/reconstruction size)")
    inspect,targets=target_validation(args,jobs)
    generator = get_generator()
    count = 0
    for tag, _ in bases:
        group = [job for job in jobs if job[0] == tag]
        if not group:
            continue
        for _, _, asset, source, _, transfer in group:
            if transfer:
                download_asset(asset, source)
        count += generate_group(args, tag, group, generator, inspect, targets)
    print(f"Generated {count} verified patch/manifest assets. No upload performed. Review before release.")
    print("Publish only with existing release.sh and EXOMOTION_INCLUDE_DELTAS/EXOMOTION_INCLUDE_DESKTOP_DELTAS opt-ins.")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError, json.JSONDecodeError) as error:
        print(f"Error: {error}", file=sys.stderr)
        raise SystemExit(1)
