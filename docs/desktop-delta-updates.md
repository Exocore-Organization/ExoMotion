# Verified desktop delta updates

ExoMotion stages an official replacement Windows x64 executable, Linux
amd64/i386 standalone executable, or Debian amd64/i386 package with the same
EXODLT01 raw byte patch format used for APKs. The app does not alter the running
binary or bypass apt/dpkg. Use a new download folder (the output filename will
match the official release). The desktop modal checks exact source bytes,
reports actual patch/full download bytes, verifies reconstruction, and saves
the official artifact. Close the editor and run/replace the standalone executable
or install the .deb with your normal package manager. Never overwrite a
package-managed executable. No administrator privileges are requested.

For DEB installations at /usr/bin/exomotion, select the previously downloaded
official .deb when retained, e.g. from downloads or /var/cache/apt/archives.
The installed executable is not an exact copy of the archive. If you no
longer have the archive or its hash differs, approve the displayed full package
download. Standalone builds use the current executable automatically.
The first update to a version supporting desktop deltas still uses a full
download. The update check uses curl (already required by desktop update checks).
Missing digest, changed release, malformed patch, unsupported architecture,
or absent exact base never results in an installed update. For later retries,
the app displays the full asset's published size before asking to download it.
No delta saves bytes if the source file is missing or no sufficiently small
patch exists. An interrupted download never publishes a verified output.
A verified file is staged only; Windows/Linux installer and device QA remains
necessary.

Command-line usage, with actual latest output name in a new folder:

    exomotion update-desktop linux-amd64 /path/to/old/exomotion /new/folder/exomotion-linux-amd64
    exomotion update-desktop deb-amd64 /path/to/old.deb /new/folder/exomotion_1.1.5-1_amd64.deb
    ExoMotion.exe update-desktop windows-x64 C:\\old\\ExoMotion.exe C:\\new\\ExoMotion.exe

Use --full only after reviewing the reported full asset size; the base
argument is ignored for explicit full download.
The client only downloads repository-controlled exact release names over HTTPS
with GitHub's published size and SHA-256. Every delta is hashed before bounded
streaming application; every target is hashed again before exclusive staging.
SHA-256 provides integrity relative to GitHub's release metadata, not a replacement
for publisher account security or OS signatures.

## Release generation

After obtaining exact prior official release assets and building/verifying
final new artifacts (including standalone binaries extracted from the
matching DEBs), run from repo root:

    cargo build --release -p exomotion-tools --bin exodelta
    python3 scripts/desktop-deltas.py generate --old v1.1.4 --new v1.1.5 --old-dir /verified/old --new-dir /verified/new --output target/dist
    python3 scripts/desktop-deltas.py verify --new v1.1.5 --directory target/dist

Repeat --kind to select available pairs: windows-x64, linux-amd64, linux-i386,
deb-amd64 and deb-i386. The generator validates package metadata/architecture,
binary architecture, exact source/target SHA-256 and reconstructs each target
independently. It omits deltas less than 1% smaller than the full asset. Compressed DEB archives may offer relatively modest savings.
Source and target release version for standalone executable provenance must
be verified when obtaining official assets; ELF/PE header checks alone do
not establish build version. For approved publication set
EXOMOTION_INCLUDE_DESKTOP_DELTAS=1 when running the existing release script.
Keep all official full artifacts downloadable. The generator does not upload.

For all Android and desktop deltas together, after final APK signing and
verification of the official EXE/ELFs/DEBs, use:

    bash scripts/generate-release-deltas.sh v1.1.4 v1.1.5 /verified/old /verified/new

Set `EXOMOTION_DELTA_GENERATOR` or `EXOMOTION_ANDROID_BUILD_TOOLS` only if
using explicitly installed local release tools. The wrapper generates and
verifies patch assets in the new release directory; it does not publish.

## Multi-base direct updates

The shared [multi-base release workflow](apk-delta-updates.md#future-releases-direct-updates-from-several-older-versions)
selects rolling stable source versions plus pinned compatibility anchors.
By default it pins v1.1.7 and checks the latest three prior stable versions.
Use the same one-command plan and explicit `--execute` after preparing
the final release artifacts. Existing desktop patches are preserved. Direct
updates are only offered for matching exact source file hashes, so users
can skip intermediate releases only when a verified compatible direct
patch was generated. In particular, DEBs are compressed; if a direct patch
does not meet the configured savings threshold, the normal full-download
approval remains available. Retain official full packages for every platform.
