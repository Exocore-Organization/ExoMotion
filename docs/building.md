# Build ExoMotion

Run the commands from the workspace root. Install Rust 1.95 or newer.
Desktop video playback and export need FFmpeg on PATH with libx264.
On Debian, install the build and runtime packages with

```sh
sudo apt install build-essential pkg-config libasound2-dev libxkbcommon0 libvulkan1 mesa-vulkan-drivers ffmpeg
```

Run `cargo run --locked` for development or `cargo run --locked --release`
for an optimized desktop build.

Cargo debug caches can grow quickly across host and Android targets. Check
`bash scripts/clean-build-cache.sh --dry-run` before clearing those generated
directories, then run `bash scripts/clean-build-cache.sh` after tests. It keeps
`target/dist/`, release outputs, effect audit evidence and signing files. Debug
builds must be rebuilt after cleanup.

See [playback health](../health/README.md) for the FPS and memory overlay, cache budgets and optional MemCordon worker checks.

See [low-end editor validation](performance-android.md) for the audio-only
test project, desktop measurements and Android capture commands. Each Android
build checks the ELF class and processor of every native library in the APK.
Run `python3 scripts/check-android-abi.py path/to/build.apk armeabi-v7a` or
substitute `arm64-v8a` for a standalone check. Add `--local-only` for a build
that intentionally omits the tunnel executable.

## Test the editor locally

Run `bash scripts/preview.sh --optimized-debug` to test the workspace and build the native DEB and ARM64 APK in `target/dist/preview/`. The APK uses the optimized Rust library with the debug application ID and debug key. It updates the existing debug app and can coexist with the official app. Use `--setup` for missing Android tools and `--arch=armv7`, `--arch=x86` or `--arch=x86_64` to target a different Android ABI. The preview checksum list covers only the requested installers from a successful run.

## Release artwork

The maintainer confirmed permission to distribute this WebP set in public installers. The source files and the generated pack stay outside Git. The signing host uses a SHA-256 allowlist for the exact approved pack. It packages seekable resources inside each APK before signing and inside desktop executables. The publisher checks every installer, including debug builds, and rejects missing, substituted or private artwork.

For a local release build, the publisher reads the approved file from ~/exocore/ExoMotion/effect-thumbnails.local by default. Set EXOMOTION_RELEASE_ART to an absolute path to use another copy of that same file. For CI builds, download and verify the original workflow artifacts first. Stage the installer resources on the signing host before signing the APK matrix.

```bash
python3 scripts/release-art.py --pack "$HOME/exocore/ExoMotion/effect-thumbnails.local" \
    --out target/staged --zipalign "$ANDROID_HOME/build-tools/35.0.0/zipalign" \
    target/ci/*.apk target/ci/*.deb target/ci/ExoMotion.exe
bash scripts/sign-apk-matrix.sh target/staged target/staged
cp target/staged/*.deb target/staged/ExoMotion.exe target/dist/
```

## Personal WebP effect icons

The optional per-user pack belongs in the project library beside `settings.json`. Only use authorized sources. Private packs are separate from the approved release resource. Installed release artwork takes precedence over a loose local pack.

Run once with Python 3, Pillow with WebP support, and the Rust toolchain. The default source is the sibling directory `../alight-motion-docs-main/decompiled_apk/assets/effects/thumb`. An optional first argument selects that directory elsewhere.

```sh
bash scripts/local-thumbnails.sh
cargo --config profile.test.package.exomotion-app.debug=0 test --locked -p exomotion-app --lib -- --ignored local_pack_matches_each_effect private_sheets_decode_and_play
```

The audit checks all frames, resolves the manifest's canonical IDs and verifies the source hashes. The installer keeps 160 × 160 stills for older builds and low-memory fallback. Animated foregrounds also get a timed sheet with up to 32 cells, each at most 80 × 80 pixels. The current pack maps 134 animated sources to 145 effect IDs. Run the installer again if your old pack contains only stills.

The browser decodes visible sheets on a worker and advances the texture coordinates at frame boundaries. Up to 24 visible previews share a 12 MiB budget at normal pressure. Elevated pressure limits this to eight previews and 4 MiB. Large sheets can lower the number playing together. High pressure switches to stills. Of 196 mapped effects, 51 have single-frame WebPs and 145 have animated sheets. Extra effects without a matching WebP remain searchable in a separate ExoMotion list.

```sh
export EXO_FX_OUTPUT="$PWD/target/native-previews"
EXO_FX_MOTION=1 cargo --config profile.test.package.exomotion-app.debug=0 test --locked -p exomotion-app --lib -- --include-ignored render_examples render_more_tiles tracking_mp4_preview_archive_and_disable
python3 scripts/pack-effect-motion.py "$EXO_FX_OUTPUT"
unset EXO_FX_OUTPUT
```

The installer atomically replaces `~/exocore/ExoMotion/effect-thumbnails.local` or uses `EXOMOTION_PROJECTS_DIR` if set. Desktop sessions that use a separate project folder also look in the default library for this file. Restart the editor to load the new index. For Windows use `%USERPROFILE%\exocore\ExoMotion`. Rename the local file and restart to restore all bundled previews. A damaged file can fall back to bundled artwork.

### Android on your own device

For an existing GitHub release installation, use the following command on the local signing machine with the personal pack already installed.

```sh
bash scripts/package-apk.sh --personal-release --arch=64bit
```

Choose `--arch=32bit` for ARMv7. The output is `target/dist/preview/ExoMotion-64bit-personal-release.apk` or its 32-bit counterpart. It uses the release app ID and signing certificate so you can install it over the matching release without uninstalling. Open **Effects → Color & Light** to inspect the WebPs. For an existing debug app use `--optimized-debug` instead.

The APK contains a seekable copy of the local pack. No in-app import is required. A later public update replaces the APK and its embedded artwork. Rebuild the personal variant for each update if you want to keep these previews. Keep personal builds private. The signing script checks the embedded bytes against the local pack, and the publisher rejects private packs. A personal release build fails if the pack is missing or if it runs in CI. Source builds without the installer pack use ExoMotion fallback artwork.

## Packages

Build outputs go under `target/dist/`. Building a package leaves it on your
machine. [Publishing to GitHub](#publish-to-github-releases) is a separate step.

- Debian 13 on amd64. Run `scripts/package-deb.sh` with the Rust build dependencies,
  dpkg-dev and xz-utils. Install the result with
  `sudo apt install ./target/dist/exomotion_1.1.5-1_amd64.deb`. The app menu entry
  is ExoMotion. The CLI is `exomotion`, including `exomotion mcp-stdio`.
- Windows x64. Run `./scripts/package-exe.ps1` in Visual Studio Developer
  PowerShell with MSVC, Windows SDK and the Rust x86_64-pc-windows-msvc target.
  The unsigned portable executable needs FFmpeg on PATH for video and GIF.
- Android Debug and Release use separate package IDs and signing identities. All architectures of the same variant share its ID and key.
  Both require Android 9 or newer with OpenGL ES 3.0 or compatible Vulkan 1.1 graphics. The system document picker
  imports files into the app. The two project libraries are independent.
  Export a ZIP before clearing data or uninstalling either app.

Android and Debian packages include [cloudflared](cloudflared.md) by default.
The first build needs a network connection for verified downloads. For local
testing without the helper, prefix each packaging command with
`EXOMOTION_LOCAL_ONLY=1`. Those outputs stay in `target/dist/local-only/`
and the publisher excludes them.

## Publish to GitHub Releases

To push only committed source, run `bash scripts/release.sh --push-main`.
It checks the branch, working tree and SSH remote, then pushes main without
tags or uploads. Use `--dry-run` with it to preview the push offline.

For a release, put current APKs and DEBs directly in `target/dist/`. Move
older APKs to `target/dist/archive/` before building because APK filenames
are reused. The script checks the Android package ID, version code, version
name, architecture and signature. It includes only DEBs matching the
workspace version and verifies the metadata against each filename. It also
uploads `SHA256SUMS` and `APK-SHA256SUMS`. Preview builds stay local.

On Linux, sign in with `gh auth login` or supply a GitHub token with
**Contents** read and write access to this repository. The script tries
`GH_TOKEN`, `GITHUB_TOKEN` and the GitHub CLI login, then prompts for
a token with input hidden. Use the Android build host with the JDK, SDK
build tools, Bash, curl, jq, unzip, dpkg-deb and sha256sum. Keep credentials out of Git and shell history.

If the API rejects a token with HTTP 401, use browser sign-in. On Debian
install the GitHub CLI with `sudo apt install gh`, then add `--web` to your
release command. This ignores stale token environment variables for this
run. Keep your existing SSH key for Git pushes. If an older GitHub CLI
asks to upload a key that's already registered, choose Skip.

### Publish a new version

Match the version in `app/Cargo.toml` across the workspace, update the Android
version code, and commit the release notes under `docs/releases/vX.Y.Z.md`.
Tag the clean main commit locally. The script allows later changes only
to this guide and the release script itself. For example, use
`git tag -a v1.1.5 -m "ExoMotion v1.1.5"` if the tag does not yet exist.
On a configured signing machine with the Android release key and Debian
cross-toolchains, `bash scripts/release.sh --build --publish` builds four
Android ABIs in Debug and Release plus the i386 and amd64 Debian packages,
verifies them and publishes.

The manual Native test packages workflow also produces optimized unsigned
Release APKs and test Debug APKs for all four ABIs. Download the release
artifacts into `target/dist/ci-release/` and debug artifacts into
`target/dist/ci-debug/`, then run `bash scripts/sign-apk-matrix.sh`. It checks
the manifest, ABI, alignment and signing fingerprints before writing signed
installers to `target/dist/`. Both private keystores stay local.
To include Windows, copy the same run’s Windows x64 executable to
`target/dist/ExoMotion.exe` and export `EXOMOTION_WINDOWS_SHA256` with the
lowercase SHA-256 of the downloaded artifact before both release commands.
Without this variable, the script excludes any Windows binary left in the folder.
Add `--dry-run` to build and check the packages without publishing. When you
already have the packages, run the offline preview before publishing.

```sh
bash scripts/release.sh --publish --dry-run
bash scripts/release.sh --publish
```

Publishing checks the package versions with the local Android build tools
and dpkg. It pushes main and the tag together via the repository’s SSH
origin, creates or resumes a GitHub draft, verifies each upload and makes
the release public. If a branch history change was explicitly agreed on,
`--lease=OLD_SHA` permits replacing main only at the reviewed remote commit.
It never forces a tag update.

For Git pushes without API credentials, use `bash scripts/release.sh --ssh-only`.
This pushes main and the tag and prints a link to the GitHub release form.
Choose the pushed tag, paste the release notes and attach the APKs, DEBs
and checksum files manually. You can also run `--publish --web` later
to finish a release that has not yet been published.

### Add files to an existing release

Run `bash scripts/release.sh --dry-run` for a local preview, then
`bash scripts/release.sh` to upload. This mode leaves the tag and notes
unchanged. Reruns skip identical assets. For a filename with different
contents, review it before using `--replace`. The script verifies the new
file before swapping names. After an interruption, inspect any
`.pending-` or `.previous-` files on GitHub before retrying.

## Android builds

| Variant | APK in `target/dist/` | Android package | Local MCP port |
| --- | --- | --- | --- |
| ExoMotion Debug | `ExoMotion-64bit-debug.apk` | `org.exocore.exomotion.debug` | 20344 |
| ExoMotion | `ExoMotion-64bit-release.apk` | `org.exocore.exomotion` | 20343 |

Android builds need no FFmpeg binary. The app reads video frames with
`MediaMetadataRetriever` and writes MP4 with `MediaCodec` and `MediaMuxer`
(H.264/AVC video and AAC audio when present). Supported resolutions and
frame rates depend on the device’s codecs. The GIF encoder runs in Rust.
See the [editing guide](editing.md#export-a-video-gif-or-project-zip) for
save locations and Android folder access.

On a configured signing machine, one command builds both APKs.

```sh
bash scripts/package-apk.sh
(cd target/dist && sha256sum -c APK-SHA256SUMS)
```

The script finds an existing SDK in `~/Android/Sdk` and NDK 28.2.13676358
under that SDK. Use `--debug` on a checkout without the release signing
key. The [manual build workflow](../.github/workflows/native-packages.yml)
uses that option and runs the Windows build in a separate job.

Run `bash scripts/package-apk.sh --setup --debug` for a test build on
Linux x64 with rustup, curl, zip, unzip and JDK 17 or newer. Setup installs
the selected Rust target and missing SDK tools under ANDROID_HOME (default
`~/Android/Sdk`) and prompts for applicable licenses. With an existing SDK,
set ANDROID_HOME and ANDROID_NDK_HOME, put the JDK on PATH and omit
`--setup`. Use platform 35, build-tools 35.0.0 and NDK r28 or newer.

The debug build enables debugging, uses the Rust dev profile and
retains full symbols in `target/aarch64-linux-android/debug/` for LLDB.
Preserve `target/exomotion-debug.jks` before cleaning the build directory
if you need to update the original local test app. CI test keys can differ.

On the signing machine, use `--release` for the optimized direct-install
APK or `--both` for both builds. Release signing checks the public
certificate digest in `packaging/android/release-cert.sha256` before
building and after signing. Keep separate private backups of the original
keystore and password file outside the repository. Future releases need
the same key and a higher versionCode in AndroidManifest.xml. Restore the
original identity on a new build machine. The initialization script is for
a new identity only. Building an APK does not publish it to a store.

## Verify Android downloads

Google Play Protect can [request a scan of an unfamiliar APK](https://developers.google.com/android/play-protect/warning-dev-guidance).
Signing identifies the publisher's key. Google evaluates the app separately.
For a single download, find the file's SHA-256 on the matching GitHub release
and compare it with `sha256sum ExoMotion-64bit-release.apk` (use your exact filename).
If the values differ, stop and download the file again from the official release.

To check the full published set, put the eight APKs in `target/dist/` and run
`bash scripts/android-verification.sh` from the matching source version.
This uses the Android build tools, curl and jq. It reads public GitHub metadata
and checks the digests, package IDs, versions and signing certificates locally.
The report in `target/dist/android-verification/v<version>.txt` separates each
file hash from the signing certificate fingerprint. The script uploads nothing.

## Register the release package

For GitHub distribution, the publisher can [verify their identity in Android Developer Console](https://developer.android.com/developer-verification/guides/android-developer-console).
If you already use [Play Console](https://developer.android.com/developer-verification/guides/google-play-console),
use its Android developer verification page. Registration links a developer to
the package and does not guarantee that Play Protect will skip scans.

1. Register `org.exocore.exomotion` with the **signing certificate SHA-256**
   in [release-cert.sha256](../packaging/android/release-cert.sha256). All four
   release builds share this identity. The debug package has a different key and ID.
   The v1.1.9 package replaces the old install ID, not its signing certificate;
   follow [the migration guide](android-package-migration.md).
2. Only if Google [requests proof of ownership](https://support.google.com/android-developer-console/answer/16640821),
   run `bash scripts/android-verification.sh --proof` on the signing machine.
   Paste the snippet from your own console at the hidden prompt. Keep it out of
   chat, Git and shell history. Never send anyone the keystore or its password.
3. Upload `target/dist/android-verification/ownership-only.apk` to that challenge.
   This minimal APK contains the challenge and has no editor or launcher.
   Keep it private and remove it after verification. Check the status in the console.

## Additional CPU architectures

For testing, install Python 3 and run the preview commands from the workspace root.
These write to `target/dist/preview/` and keep release files separate.
The APK command defaults to debug signing with `--preview`.

```sh
bash scripts/package-apk.sh --setup --preview --arch=all
bash scripts/package-deb.sh --preview
```

| Device | APK flag | Android ABI | Debian host |
| --- | --- | --- | --- |
| ARM 32-bit | `--arch=armv7` | `armeabi-v7a` | `armhf` |
| ARM 64-bit | `--arch=arm64` | `arm64-v8a` | `arm64` |
| Intel/AMD 32-bit | `--arch=x86` | `x86` | `i386` |
| Intel/AMD 64-bit | `--arch=x86_64` | `x86_64` | `amd64` |

Run `adb shell getprop ro.product.cpu.abilist` on a connected Android device
to identify its preferred ABI. Setup needs network access for missing Rust targets
and SDK components. If a build fails, the script tries the other architectures
and reports all failures at the end. Retry a single ABI with its flag above.

Each preview checks the native binary's architecture and embedded fonts.
The official template catalog starts empty. Verify Project ZIP upload with an
authorized test project, and check Home's official website and social links.

The default APK is ARM64. The short flags `--arch=32bit` and `--arch=64bit` select ARMv7 and ARM64 respectively. Select one architecture with `--arch=armv7`,
`--arch=arm64`, `--arch=x86` or `--arch=x86_64`. The editor and its private
Cloudflare executable use the same ABI. Build and sign each variant on a
Linux x86_64 build machine with the Android NDK.

```sh
bash scripts/package-apk.sh --setup --arch=all --both
```

Each APK is written separately under `target/dist`. Install the one matching
the phone or emulator. Run the manual Native test packages workflow to build
debug packages for all four targets without the release key.

Release builds publish eight distinct APKs: `ExoMotion-32bit-{debug,release}.apk`
for 32-bit ARM, `ExoMotion-64bit-{debug,release}.apk` for 64-bit ARM,
`ExoMotion-x86-{debug,release}.apk` for 32-bit Intel/AMD, and
`ExoMotion-x86_64-{debug,release}.apk` for 64-bit Intel/AMD. Each APK carries
only its named ABI, so Android can install the matching build directly.

For Debian x86 packages, `bash scripts/package-deb.sh --arch=x86` builds
`amd64` and `i386` separately. The 64-bit `amd64` Debian package is the
Linux `x86_64` build; Debian does not use `x86_64` as a second architecture
name. The 32-bit package is compiled for `i686` and is named `i386`.
Cross-building i386 from amd64 needs the Rust target, GCC multilib (`gcc -m32`),
and i386 development libraries for ALSA, X11, Wayland, EGL and GLES. The
manual Native test packages workflow installs these and builds both DEBs.
On Debian amd64, enable the i386 package architecture first, then install
`gcc-multilib`, `libc6-dev-i386` and the matching `:i386` development packages
listed in that workflow; install `i686-unknown-linux-gnu` with rustup.
`--arch=amd64`, `--arch=i386`, `--arch=arm64` and `--arch=armhf` also select
individual package targets. ARM Debian packages require their matching
native host or configured cross compiler and target libraries. The 32-bit
Cloudflare helper uses the pinned Go toolchain and verified upstream source.
A 64-bit Linux package cannot be converted to a 32-bit build by renaming it.

## Launcher icons

The master icon is `app/assets/brand/exomotion.png`. Regenerate PNG, ICO and
Android resources with `python3 scripts/icons.py` (Pillow), then run `python3 scripts/check-icons.py`.
The generated assets are included so normal builds don't need Python.
Use `python3 scripts/check-deb.py target/dist/exomotion_1.1.5-1_amd64.deb`
with GTK 3 and PyGObject to test desktop launch metadata and PNG lookup
at each installed size. The check unpacks the package in a temporary directory.

## Development checks

```sh
cargo fmt --all -- --check
cargo check --locked --workspace
cargo test --locked --workspace
```

## Graphics startup

Android checks the device's graphics features and memory pressure before starting the renderer. It uses OpenGL ES on devices without Vulkan 1.1 and prefers it on low-memory devices. The editor checks the available adapters against the display and texture limits. The loading screen identifies the selected backend while settings and the workspace load.

If startup fails before the first graphics frame, the next launch tries OpenGL where available. A successful recovery keeps that choice. On desktop you can test a specific backend for a single launch with `WGPU_BACKEND=gl cargo run` or `WGPU_BACKEND=vulkan cargo run`. An explicit selection disables automatic retry for that launch. To restore automatic detection, close the app and remove the empty `.graphics-startup` directory from the project library if present.

For a headless device initialization check, run `WGPU_BACKEND=gl cargo test -p exomotion-app --lib renderer_initializes_on_selected_driver -- --ignored --nocapture`. Use `WGPU_BACKEND=vulkan` for the Vulkan check. A headless check cannot verify presentation to a physical screen.

### Android in-app updates

For the sideloaded Android app, **Update now** downloads the matching GitHub
release APK into private cache, with real byte progress. A compatible delta
update transfers only changed/raw non-matching APK bytes, then reconstructs the
complete original signed APK offline using the installed base APK. Selection is based on
the installed Rust binary's ABI and package name, not the device's preferred
ABI. All four official variants are supported; a debug installation updates
only from a matching debug asset with its existing certificate. Releases without
a matching asset or published SHA-256 digest are refused. The updater checks
size, SHA-256, package, version code, version name, signing certificate and the
native APK library before staging in Android PackageInstaller.

If no compatible delta is published, the installed version/hash or ABI/variant
differs, the installed app uses split APKs, or the delta fails verification, the
updater offers the verified full matching APK with its transfer size and waits
for explicit approval before downloading it. A failed delta also shows bytes
already spent, allowing the user to wait for Wi-Fi or cancel. The updater must
itself
already support EXODLT01; upgrading older builds to the first delta-aware build
requires a full APK. New users always install a full APK.

See [APK delta generation and release verification](apk-delta-updates.md).

Android may ask the user to allow installations from this app, then to confirm
the update. No projects are deleted, no silent install or forced app relaunch
is attempted, and the private temporary download is deleted when the installer
owns its copy or the operation fails/cancels. On successful replacement, the
notification offers reopening ExoMotion. Notification access is requested for
MCP keep-alive on first use; if declined, users may enable it explicitly later.
Project import/export uses the system document picker rather than blanket
storage access. No microphone permission is requested until a recording feature
actually needs it.
