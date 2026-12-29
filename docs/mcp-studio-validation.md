# Native 3D Studio validation

This report covers the working tree based on `1bc554d`. See the [editing walkthrough](../mcp/skills/scene3d.md) for tool arguments and the [tool catalog](mcp-tools.md#native-3d-studio) for supported operations.

## What failed before the changes

| Stage | Reproduction | Result after changes |
| --- | --- | --- |
| Android picker | A host JVM reproduction of the old check rejected 20,971,521 bytes as ordinary media with “Selection exceeds the import limit”. The same size passed the model picker budget with adequate disk. | The picker reports the selected bytes, limit and relevant route. A separate check handles temporary storage. Known lengths are checked before copying, unknown lengths while streaming. |
| glTF validation | The old loader rejected a synthetic document requiring `KHR_materials_pbrSpecularGlossiness` at extensionsRequired[0]. | The loader validates the extension and reads its diffuse RGB. The native process imported a GLB requiring it and rendered the three colored parts. |

These are independent failures. The original phone file and a device trace were unavailable. A picker success only allows staging. A 20 MiB standard GLB still exceeds the native 16 MiB source cap. Use **3D Studio → Import model** for geometry and select the BIN or MTL files with the main document. Check `import_capabilities_get` and run `model_preflight` before inserting. Standard imports also have a 20,000 triangle ceiling, 256 parts and a 16 MiB glTF buffer budget. The MCP staging budget is 64 MiB. Roblox uses a separate native path.

The [Khronos material specification](https://github.com/KhronosGroup/glTF/blob/main/extensions/2.0/Archived/KHR_materials_pbrSpecularGlossiness/README.md) describes diffuse and specular inputs. Studio uses the diffuse RGB factor for legacy materials and base RGB for ordinary metallic-roughness materials. Read the import note for omissions. It does not reproduce textures, alpha, gloss, specular lighting, skin weights or animation clips. Unknown required extensions remain subject to validation. Convert unsupported compressed geometry to ordinary triangle meshes with local buffers. Sparse accessors and remote buffer URLs are unsupported.

## Reproduce the Linux run

Run from the repository root with FFmpeg and FFprobe installed. The test uses a separate temporary project library. Set the optional review directory to an empty location to keep the generated example files.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3
cargo fmt --all -- --check
cargo check --workspace --locked
cargo clippy -p exomotion-app --lib --tests
cargo test -p exomotion-app --lib -- --test-threads=3
cargo build -p exomotion-app --bin exomotion
export EXOMOTION_3D_REVIEW="$(mktemp -d)"
cargo test -p exomotion-app --test studio_stdio -- --nocapture
ffprobe -v error -count_frames -show_entries stream=codec_name,width,height,r_frame_rate,duration,nb_read_frames "$EXOMOTION_3D_REVIEW/Gimbal.mp4"
unzip -t "$EXOMOTION_3D_REVIEW/Gimbal.zip"
```

Formatting, workspace check and desktop build passed. Clippy completed with warnings. App library tests yielded 585 passes, 20 ignored and zero failures in 318.85 seconds. The separate [stdio integration test](../app/tests/studio_stdio.rs) passed in 14.18 seconds.

- Native fixtures cover glTF with BIN, OBJ with MTL, transformed parts, standard and legacy colors, missing or unsafe sidecars, malformed buffers, bad indices, unsupported extensions, source-size boundaries and 19,999, 20,000 and 20,001 triangles. Resource guards have simulated low-memory and low-disk tests.
- The in-process MCP regression `mcp_glb_camera_reopen_export` checked a saved and reopened preview and compared the red triangle centroid at the first and last frames of an eight-frame 160 × 160 MP4 with the contact sheet within two pixels.
- The stdio test launched the real binary, uploaded a generated GLB in two blocks and cancelled an import before commit. It verified an empty scene list and retried using the same upload. If a future run commits first, the test uses Studio undo to restore the empty list.
- The retry inserted three rings with 12,288 triangles total. The test keyed each part and the camera at frames 0 and 47, used cubic easing and added a marker at frame 24. It switched projects, reopened the original, rendered six PNG samples, downloaded both exports and loaded the ZIP as another project. It checked the recovered scene statistics, part track, camera and marker data. FFprobe decoded 48 H.264 frames at 480 × 480, 24 fps over 2 seconds. ZIP integrity passed.

### Single-run measurements

Linux x86_64, Intel Celeron N5100, 7.54 GiB RAM, development build. The timed operations include protocol overhead. Downloads include polling. These measurements do not establish phone performance or a before/after speedup.

| Operation | Bytes | Elapsed |
| --- | ---: | ---: |
| Gimbal GLB import and commit after upload | 443,892 | 1.108 s |
| MP4 creation and download | 499,325 | 1.173 s |
| Editable ZIP creation and download | 159,335 | 1.103 s |

The running editor process reported a peak resident set of 118,374,400 bytes (112.9 MiB) via Linux VmHWM. The separate test client and FFmpeg process are excluded. GPU memory was not measured.

## Android and other platforms

Both `armv7-linux-androideabi` and `aarch64-linux-android` passed `cargo check --locked --target <target> -p exomotion-app --lib` using the Android NDK with API 28. The Java bridge compiled with Java 11 compatibility against Android 35. Host JVM tests `SelectionTest` and `PlaneTest` passed. There was no device in ADB. APK linking, installation, provider permissions, interrupted Android copies, interactive Studio and mobile rendering still need device testing. Windows was unavailable.

## Scope still open

Remote Studio writes use one validated action batch and a revision guard. Live local drafts, orbit and X-ray controls, per-object culling counters, named pose libraries, remote library rename or deletion, whole-model replacement, automatic simplification, general transactions and cross-tool job control are outside this pass. Cancellation during a decode takes effect when that native call returns. Some errors still use native text. The broader audio, subtitle and normal-editor expansion is incomplete.
