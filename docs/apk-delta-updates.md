# APK delta updates (EXODLT01)

## User experience

The first installation downloads the full APK. A delta-aware version of
ExoMotion can download only changed bytes for an available exact source/target
pair; it then reconstructs the **official, signed target APK byte for byte**
locally and passes it through the regular Android installer. No custom updater
changes the installed app in place, bypasses confirmation, or resigns an APK.
The very first upgrade *to* a delta-aware version still uses the full APK
because the older installed app does not know this protocol.

All four installed ABIs (ARMv7, ARM64, x86, x86_64) and the separate release/debug
package identities are distinguished. Split installations, missing/insufficient
deltas, unknown installed hashes, verification failure and network errors
offer the regular full APK as an alternative. The updater always pauses and
shows the exact full download size, plus any bytes already spent on a failed
delta. The user must explicitly approve the full APK download, or wait for
Wi-Fi/cancel. No full APK download starts automatically on any network.
The progress bar reflects actual downloaded
bytes, and shows the smaller transfer size and savings when delta mode is
active. Cancel stops download or reconstruction without installing anything.
The existing installer asks the user to confirm and preserves projects/settings.
Neither the patch nor the candidate APK is kept after successful staging;
temporary output is removed on failure or cancellation.

## Generate patches for a real release

Keep the exact **previous official signed APKs** for every ABI. After building
and signing the next full APKs with the existing signing identity, generate
patches locally. For example (replace the release tags and directories with
the actual source and target releases):

```sh
cargo build --release -p exomotion-tools --bin exodelta
python3 scripts/generate-apk-deltas.py \
    --from-tag v1.1.4 --to-tag v1.1.5 \
    --old-dir /path/to/v1.1.4/signed-apks \
    --new-dir /path/to/v1.1.5/signed-apks \
    --output-dir target/dist
```

The helper checks the package, ABI, version code and version name via aapt2;
confirms the same signing certificate (the pinned official certificate for
release packages) using apksigner; generates raw byte patches with the Rust
CLI; independently reconstructs and verifies the exact target SHA-256 and
passes the reconstructed APK through apksigner again. It emits patches only
when the download is at least 10% smaller than its matching full APK. The
manifest records all source/target/patch sizes and SHA-256s. Use `--variant debug`
only for a pair signed by the same debug certificate. Generate from several
previous source releases with separate source tags if skip-version updates
should also have patches.

For an approved release, set `EXOMOTION_INCLUDE_DELTAS=1` when running the
existing release script with generated artifacts in `target/dist`. It validates
the manifest(s), patch framing, checksum and exact published target before
including optional patches in the verified asset list. Keep the full APK for
every ABI available. A release with no patches is still supported. The patch
generator does not sign or upload any APK or release.

The asset filename is:
```text
ExoMotion-{32bit|64bit|x86|x86_64}-{release|debug}-{source_tag}-to-{target_tag}-{full_source_sha256}.exodelta
```
A release also contains `APK-DELTAS-{source_tag}-to-{target_tag}-{variant}.json`.
The Android updater does not need a second manifest download: it identifies the
exact source APK hash in the asset filename and requires GitHub's published
SHA-256 and length for both the patch and the official target APK. The JSON is
a release verification/reporting aid, not a trusted override of asset digests.

## Wire format

All lengths/offsets are unsigned big-endian integers. The file starts with:

| Bytes | Meaning |
|---:|---|
| 8 | ASCII `EXODLT01` |
| 8 | base APK length |
| 8 | target APK length |
| 32 | base APK SHA-256 |
| 32 | target APK SHA-256 |

Then a bounded sequence of commands:

| Opcode | Arguments | Operation |
|---:|---|---|
| 0 | u64 offset, u32 length | Copy an exact byte span from the installed APK |
| 1 | u32 length, literal bytes | Write new bytes |
| 255 | none | End; output must be exactly target length, no trailing bytes |

The host-side Rust generator indexes 4 KiB blocks of the original APK and
finds matching raw byte spans even when offsets changed. It uses more memory
on the release workstation, but never decompresses archives or re-encodes APKs.
Android uses small 64 KiB buffers and random-access reads from the installed
immutable APK. No runtime Rust recompilation, external process or large
compression dictionary is involved.

Both APKs are limited to 256 MiB; the decoder caps operations at 262,144,
checks every read/write length and copy offset, and refuses trailing bytes and
wrong checksums. Before starting, the updater reserves enough available space
for the reconstructed APK plus staging copy and 32 MiB of headroom. The
installed APK remains intact. The delta itself is verified against the
official release asset digest before reconstruction; the base and resulting
APK are checked against their exact SHA-256s, and the target still passes the
normal package, version, ABI and signer checks.

## Testing

```sh
cargo test -p exomotion-tools --bin exodelta
# The Android package script runs ApkUpdaterTest and ApkDeltaTest on the host JVM.
# To test a generated fixture directly:
java -cp /path/to/compiled/classes com.exomotion.ApkDeltaTest \
    old.apk patch.exodelta official-target.apk
```

Android device installer and physical-device performance still need separate
QA. Do not claim a fixed download saving for every update: a changed artwork
pack or re-compressed native library may require much more new data.

## Future releases: direct updates from several older versions

Users do not need to install intermediate versions. The updater can select a
matching patch directly from their **exact** installed release to the latest
release, including v1.1.7 → v1.4.2 *if* a compatible, worthwhile direct delta
was published. The release policy in [scripts/delta-policy.json](../scripts/delta-policy.json)
keeps v1.1.7 as a compatibility anchor, alongside the latest three prior
stable releases (v1.1.4 and newer). Adjust this tracked policy as support
requirements change; add more exact prior releases with `--include vOLD`.
Up to eight unique bases are allowed per run, pins take priority over recent
versions, and the default new-download budget is 2 GiB.

After building the final complete signed target APKs, Windows executable,
Linux executables and Debian packages, **plan** the direct updates:

```sh
bash scripts/generate-release-deltas.sh --multi v1.4.2 /verified/new
```

The plan reads public GitHub release metadata but downloads no installer
assets and builds no generator. If it looks good, the one-command generation is:

```sh
bash scripts/generate-release-deltas.sh --multi v1.4.2 /verified/new --execute
```

Options (repeat where needed):

- `--last 3`, `--include v1.1.5`, `--min-base v1.1.4`, and
  `--no-anchors` override selection. Drafts, prereleases, and versions at or
  above the target are never selected. The rolling list uses stable version
  ordering across the latest 100 public records; explicit older pins are
  fetched separately as metadata.
- `--kind apk-64bit` (or `apk-32bit`, `apk-x86`, `apk-x86_64`,
  `windows-x64`, `linux-amd64`, `linux-i386`, `deb-amd64`, `deb-i386`)
  limits artifact pairs.
- `--base-dir v1.1.7=/verified/old` uses predownloaded, exact official
  source bytes; `--cache-dir /verified/cache` selects the reusable cache.
  The script checks GitHub's published size and SHA-256 for every base file.
  It refuses mismatched cached bytes rather than replacing them.
- `--release-index /verified/releases.json` uses an offline saved JSON
  array of public GitHub release records. Execution requires compatible
  verified base files locally, and never downloads on this mode.
- `--max-download-mib 2048` controls the uncached source byte budget, applied
  in priority order by whole base, with explicitly logged skipped bases.
- `--apk-min-savings 10` and `--desktop-min-savings 5` set minimum percentage
  savings. APK minimum must be at least 10% and desktop at least 1%.
  Missing digest, missing platform, or insufficient savings means full fallback.

The original APK/desktop generators independently reconstruct each candidate
against its final target, check APK signer/ABI/package/version or desktop
architecture/DEB version, and produce the same per-base manifests and names
that current clients understand. Existing output manifests are verified
against their target and retained without overwrite; to add a platform to
an already generated manifest use a fresh staging directory and review the
replacement manually. Sources and already published releases are never changed.
The source cache persists for reuse; remove only your own unnecessary cache
files when freeing disk space. No automatic CI downloads, signing, or
publication occur.

Review the results, then use the existing approved release script, setting
`EXOMOTION_INCLUDE_DELTAS=1` and/or `EXOMOTION_INCLUDE_DESKTOP_DELTAS=1` only
when that family has generated manifests in target/dist. The release script
verifies the manifests, full packages, patch framing, and includes their
SHA-256s in release checksums. Keep every full installer available as the
verified fallback. An unsupported, repackaged or modified older installation
will not match, and an old app without update protocol support cannot use
skip-version patches. Full fallback requires explicit user approval.

Offline regression (with the Rust generator already built):

```sh
EXOMOTION_DELTA_GENERATOR="$PWD/target/release/exodelta" \
    python3 scripts/check-multi-release-deltas.py
```
