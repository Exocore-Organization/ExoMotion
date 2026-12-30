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
    --from-tag v1.1.2 --to-tag v1.1.3 \
    --old-dir /path/to/v1.1.2/signed-apks \
    --new-dir /path/to/v1.1.3/signed-apks \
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
