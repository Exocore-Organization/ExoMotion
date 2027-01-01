# Low-end editor validation

## Phase 1 · Audio and beat markers

The reproducible failure on the development host was synchronous work. Import decoded a recording for duration and waveform construction. The first playback update then decoded it again before the mixer could start. A UI callback lasting several seconds is a credible freeze mechanism. There is no Android trace tying this exact path to the reported Redmi ANR.

The desktop and Android file picker now prepares the audio on its existing worker. Direct inserts can transfer one decoded recording up to 16 MiB into the playback cache. Larger and reopened clips use a shared background decoder with two queued requests, a single pending job per player, bounded results and packet cancellation. Pausing, leaving the clip or switching projects invalidates obsolete work. A dedicated thread owns device open and teardown. The editor polls with a five-second startup timeout. Hardware opening is limited to two owners across playback and audition. Active recordings still use whole decoded PCM, capped at 16,777,216 samples per player. The input limit remains 20 MiB. This is not streaming playback.

The presentation clock discards time spent idle, opening the audio device or waiting for the initial decode. It resumes from the selected frame rather than using Rodio's sample-pull cursor as the audible hardware clock. Buffered samples must not move the timeline ahead or repeatedly restart a voice. Genuine seeks reschedule at the exact source offset; persistent mixer lag may recover by rescheduling a voice. The deterministic mixer regression simulates delayed device startup and 400 ms of read-ahead. Physical output latency still depends on the platform audio buffer and requires a device test.

Markers are sorted at load and insertion. Painting jumps to the first on-screen marker and stops at the right edge. The selected audio strip reuses its stored waveform. Waveform generation still finishes before insertion.

### Desktop measurements

Intel Celeron N5100, 7.5 GiB RAM, Linux x86-64, unoptimized Rust test profile, 30 seconds of stereo 44.1 kHz 128 kbps MP3, 120 markers. One run per revision. Peak RSS covers the test process. The fixture uses the actual playback code and an in-process rodio mixer. It excludes platform audio startup, GPU work and drawing the timeline.

| Measurement | Before | After warm transfer |
|---|---:|---:|
| Synchronous insert including preparation | 3698 ms | 3686 ms preparation plus 0.219 ms insertion |
| First playback update | 3693 ms | 0.089 ms |
| First nonzero mixer output from update start | 3693 ms | 0.121 ms |
| Peak RSS | 58,408 KiB | 49,204 KiB |
| Process user CPU | 7.44 s | 3.76 s |

The second run also exercised 1,000 seek and pause updates in 19.2 ms without drawing. These are development measurements of the import handoff. They do not predict phone FPS or device audio latency.

```sh
mkdir -p target/p0
ffmpeg -v error -f lavfi -i sine=frequency=500:sample_rate=44100:duration=30 -ac 2 -b:a 128k -y target/p0/test.mp3
EXO_AUDIO_BENCH="$PWD/target/p0/test.mp3" cargo --config profile.test.package.exomotion-app.debug=0 test --locked -j1 -p exomotion-app --lib audio_marker_first_play -- --ignored --nocapture
```

### Thirty-minute desktop session

The headless test ran the actual timeline drawing code at 360 × 240, with
the same audio and markers, a target cadence of 30 updates per second,
repeated scrubbing, ten paused ticks per 300 updates and mixer consumption.
It completed 53,743 updates in 1,800.032 seconds (29.86 updates per second).
The slowest measured CPU-side tick took 59.42 ms. Peak process RSS was
59,324 KiB. User CPU time was 200.62 seconds and system CPU time was
0.85 seconds. This measures the warm-buffer path before the final change to
handle worker creation failure and the projected layer clipping correction.
It excludes hardware audio output, GPU presentation and the Android event loop.

```sh
EXO_AUDIO_BENCH="$PWD/target/p0/test.mp3" cargo --config profile.test.package.exomotion-app.debug=0 test --locked -j1 -p exomotion-app --lib audio_timeline_soak -- --ignored --nocapture
```

## Phase 2 · Editor

The resolution menu sets a live target for video decoding and layer raster filters. The preview cache includes that target. Half and quarter divide each project dimension by two and four, rounding up. Vector artwork and interface elements still render to the viewport. Safety limits on texture edges and pixel budgets can reduce the effective resolution. Auto uses frame intervals, device tier, Android thermal and low-memory signals and RAM pressure. Recovery needs five fast measurement windows. This does not measure GPU timestamps or decoder throughput separately. Preview settings do not alter offline export.

Auto also samples completed background render times and keeps the adapted target on pause. Economy devices start at quarter. The overlay reports UI cadence and target size. A slow composition can display fewer distinct frames than that UI rate.

During playback, eligible cached projects with effects and a reduced target up to 1,048,576 pixels can use one background compositor. It takes the newest pending time and holds the previous picture while the next one renders. Each completed frame enters the cache at its rendered time. Other projects use the direct viewport path. The editor resizes visible stills and image fills asynchronously from the original source, preserving layout dimensions. A video decoder can still need full-size input surfaces.

Run the desktop regression check in a graphical session with the following commands.

```sh
cargo build --locked -p exomotion-app --bin exomotion
python3 scripts/check-preview-quality.py target/debug/exomotion
```

The check starts a separate app with a temporary project library, plays a 1080p title with Box Blur, cycles the preview modes, enables Low from Home and reopens the app. It reads the observed editor state. The Rust test `low_playback_outputs_real_quarter_frame_and_drops_it_on_full` separately checks the uploaded texture dimensions and pixels.

On a phone, enable **Playback stats** and **Low Quality Preview** in Home settings. Play a 1920 × 1080 composition with an animated effect. Check for **480×270** in the overlay, scrub backwards, then switch to Full to inspect details. Switch back to Quarter, reopen the editor and confirm the mode persisted. Compare identical exports from both modes at the same output size.

Use the [preview MCP guide](../mcp/skills/preview.md) to change the live editor target. A project_preview PNG has its own max_size. Its dimensions alone cannot verify playback resolution.

Select a Null and use the Null button in the preview tools. It temporarily bypasses the editor camera and hides grid and transform handles. Scrub or play normally to inspect linked layers. Exit restores the ordinary view. The underlying project and camera remain unchanged.

Move & Transform → Rotation → 3D Rotation projects the existing layer mesh before camera and parent transforms. New edits use rotation keys directly. Loaded models keep the base mesh shared across undo history and use a depth buffer for each view. Live preview limits the model texture to 768 pixels on each side, 256 under elevated memory pressure and 128 under high pressure. Offline model renders have an independent 1024-pixel limit. Each rendering context retains up to four model textures, limited to the texel count of two maximum-size textures at the current quality. A new pose replaces the previous one for that model. Half and Quarter playback can use the existing background worker.

Text Spacing now accepts an animated Word Spacing adjustment in em for ordinary spaces. Its neutral value keeps the original text layout.

MCP editor_view accepts preview_mode (Auto, Full, Half or Quarter) and null_preview. The observational view includes the mode and requested resolution, plus audio_pending and null_preview inside editor.

### Check the 3D sample pack on desktop

Extract the supplied sample pack locally. Set `EXO_MODELS` to the folder containing `Matched-ExoBot`, `Assimp` and `Khronos`. The complete set uses Blender 4.3+ on PATH. The ExoBot turntable alone needs the GLB file, FFmpeg and Python with Pillow. Use a new output directory for each run.

```bash
export EXO_MODELS="$PWD/target/ux/ExoMotion-3D-Samples"
export EXO_DEMO_OUTPUT="$PWD/target/dist/preview/ExoBot-edit"
cargo build --locked -p exomotion-app --bin exomotion
cargo test --locked -p exomotion-app --lib spatial::tests::sample_models -- --ignored
cargo test --locked -p exomotion-app --lib spatial::tests::animated_model_archive -- --ignored
python3 scripts/check-null-preview.py --binary target/debug/exomotion --turntable "$EXO_DEMO_OUTPUT"
```

The first test compares the same pose across five ExoBot formats and saves sample frames next to the extracted directory. The second writes an editable ZIP and a 72-frame turntable from the reopened project. The Python check imports the ZIP in an isolated MCP session. The top row of `preview-export.png` shows MCP previews and the bottom row shows decoded MP4 frames. This checks image agreement only. Measure interaction latency and playback FPS on the target device separately.

## Phase 3 · Device validation still required

The command `python3 scripts/check-null-preview.py --audio` creates
`target/dist/examples/Audio-120-markers.zip` from a synthesized 500 Hz tone.
It reopens the ZIP in an isolated desktop session and checks the single audio
track and all 120 marker timestamps. Keep playback volume low for the test tone.
Use **Upload ZIP** to open it on a phone. To test fresh import separately,
add the generated MP3 via the audio picker in an empty project.

With one authorized phone connected, open the signed build and the audio project. Run `bash scripts/android-editor-profile.sh 1800` while repeatedly playing, pausing, seeking, switching preview modes, changing projects, backgrounding and resuming. The script records private diagnostics under target, samples memory every ten seconds and writes a peak summary. It filters available ANR and crash event logs by device start time and package, including on early exit. A missing log or an empty events buffer cannot rule out a hang. Check the timestamps against the test interval and collect a system trace for any hang. Android frame statistics may omit native surface frames. Repeat on a 32-bit OS and a 64-bit OS. Confirm actual installation, output latency, memory under pressure, preview and exported frames, MP4 and GIF output, and foreground service behavior before release.

Open work includes true long-recording streaming, multi-resolution waveforms, peak memory across simultaneous imports and exports, asynchronous CPU raster work, GPU timing and full intermediate surface scaling. The complete effect and animation device matrix is outstanding.

## Desktop and package test record

The release MCP test uses temporary projects. The Null rig moves two animated
text layers along X. One rotates around X, the other around Y with animated
word spacing. The first run exposed clipping outside the flat input rectangle.
The projection now calculates padding for the tilted surface. The test checks
near-edge height and title motion, reverse seeking, markers and an unchanged
offline frame across view requests. At frames 0, 12 and 23 of the 640 × 360
24 fps MP4, mean absolute RGB errors against the preview were 0.034, 0.064
and 0.079 on a 0–255 scale. The offline frame check tests isolation from
editor settings. It does not measure the live viewport’s adaptive frame rate.

The media test decoded two simultaneous H.264 clips with distinct fading colors,
imported a 3840 × 2160 PNG and verified matching preview pixels through 20
project switches. A 200-second stereo MP3 exceeded the PCM budget. The import
failed with the budget error and the editor could still render the prior image.
A fragmented MP4 with no declared duration was rejected by the importer.
The passing fixture uses a finalized, seekable MP4.

The workspace suite passed 529 tests with 11 ignored by default. This includes
phone GIF duration and cancellation tests on Linux. Two ignored tests were
also run separately under each desktop backend. Startup selected Intel UHD
Graphics (JSL) on Vulkan and Mesa Intel UHD Graphics (JSL) on GL. Both runs
passed the GPU filter comparison with the premultiplied CPU reference.
No GPU timestamp profiling was performed. Clippy completed with warnings
(22 app library and 7 raster library diagnostics).

Run from the workspace root with FFmpeg, Python and Pillow installed.

```sh
cargo fmt --all -- --check
cargo --config profile.test.package.exomotion-app.debug=0 test --locked -j1 --workspace -- --test-threads=2
cargo clippy --locked -p exomotion-app --lib -j1
cargo build --release --locked -j1
for backend in vulkan gl; do
  WGPU_BACKEND="$backend" cargo --config profile.test.package.exomotion-app.debug=0 test --locked -j1 -p exomotion-app --lib -- --ignored --test-threads=1 --nocapture renderer_initializes_on_selected_driver gpu_matches_premultiplied_cpu_reference
done
python3 scripts/check-null-preview.py
python3 scripts/check-null-preview.py --media
python3 scripts/check-null-preview.py --audio
EXOMOTION_BUILD_JOBS=1 bash scripts/package-apk.sh --release --arch=armv7
EXOMOTION_BUILD_JOBS=1 bash scripts/package-apk.sh --release --arch=arm64
python3 scripts/check-effect-package.py target/release/exomotion target/dist/ExoMotion-{32bit,64bit}-release.apk
```

## Scope of the changes

| Area | Files | Behavior and remaining work |
|---|---|---|
| Audio | `app/src/audio.rs`, `audio/playback.rs`, `audio/native.rs`, `media/picker.rs`, `media/browser.rs` | Bounded decode requests and background device lifecycle. Full PCM, pitch shifting and automatic beat analysis still need work. |
| Timeline | `app/src/state.rs`, `timeline.rs` | Sorted markers and visible-range drawing. Ripple edits and virtualization of every type of timeline row remain outside this change. |
| Editor | `app/src/playback.rs`, `viewport.rs`, `frame_cache.rs`, `media/video.rs`, `app/preferences.rs` | Persisted quality and resolution-aware preview cache, plus Null view. Full is a requested target. Raster budgets still cap large work. |
| Animation | `app/src/inspector.rs`, `pixel_effects/solid/projection.rs`, `glyph_effects.rs`, `text_tool.rs` | Reuses keyframed effect controls and existing curve editing. Full 3D parenting, per-glyph 3D, multiple shadows and additional graph modes remain open. |
| Remote editing | `app/src/app/remote.rs`, `server/catalog.rs`, `mcp/skills/SKILL.md` | View controls, observed playback state and title instructions. The isolated stdio tests do not cover network contention during Android playback. |
| Safety | `scripts/check-android-abi.py`, `scripts/package-apk.sh`, `scripts/android-editor-profile.sh` | Architecture validation, memory sampling and ANR collection. Hardware installation, background/resume, sustained thermal behavior, low-memory recovery and interrupted autosave testing remain open. |

The desktop control and video comparisons are recorded in
[effect coverage](../EFFECT_COVERAGE.md). The current preview changes do not
complete the full effects rebuild or add alternate export settings.

## Android packages verified on the build host

Both ARM release builds use package `com.exomotion`, version
0.5.0, version code 6. Their public filenames now identify the bit width.
The build script also accepts the original ARM target flags.

| File | Android ABI | Size in bytes | Native libraries |
|---|---|---:|---|
| ExoMotion-32bit-release.apk | armeabi-v7a | 20,498,264 | ELF32 ARM |
| ExoMotion-64bit-release.apk | arm64-v8a | 20,944,724 | ELF64 AArch64 |

The host checked the signature against the pinned release identity, V3 signing,
alignment, archive integrity, JNI exports and the architecture of both the app
and Cloudflare tunnel libraries. A deliberately mislabeled 64-bit library under
a 32-bit path failed the architecture check. Both app libraries and the
25,148,872-byte Linux executable contain the 251 effect descriptors and both
artwork packs. The APK digests are in `target/dist/APK-SHA256SUMS`.
The Android profile script’s parser was checked with synthetic memory and event
records only. No Android device was attached. No device metrics were inferred
from these builds. The other ABIs and debug packages in the output directory
are older builds and were not rebuilt in this pass.
