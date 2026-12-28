# Native effects validation

## Desktop preview · 27 December 2026 · d867ce3dee95

The Linux AMD64 package contains the tested 22,645,544-byte binary. The ARM64 Android preview uses an optimized library and debug signing. Both installers contain the exact 251 definitions and thumbnail pack. No Android device was connected for playback tests.

- 495 workspace tests passed with six optional tests excluded. The GPU initialization, GPU pixel comparison and two gallery tests passed separately. Vulkan checks used Intel UHD Graphics (JSL) and llvmpipe. Only Box Blur and Exposure / Gamma use the WGSL fast path.
- All 2,452 MCP parameter validation probes and 290 preset checks passed. The first single-frame comparison changed 1,814 controls. Additional fixtures exercised 628 more. Eight Text Blips controls were checked against decoded audio. HSL range and the extra particle controls were verified through the inspector.
- A desktop launch on a Celeron N5100 under concurrent build and test load opened a render device after 1.177 seconds. Sampled peak RSS was 87,076 KiB. This measures startup only. It does not measure first visible frame or sustained preview FPS.

### Export behavior

All 251 automatic desktop exports passed at frames 0, 6 and 12 (753 comparisons). The largest frame mean absolute RGB error was 6.3695/255 on noise, below the 9/255 limit. FFprobe reported 250 full-color clips and one compatible Text Blips clip. [Compare the frames](remote-export.png) or play the [compositor demo](compositor.mp4). These tests compare the local preview with local export. They do not establish visual equivalence to another editor.

Desktop export selects full color for visible visual effects, including effects in groups. Hardware players may require the Compatible setting. MCP clients can request `"chroma":"420"` explicitly on any platform. Android continues using 4:2:0. The archived 240/251 result below describes the compatible profile on the earlier build. It remains a useful measure of actual color loss. Repeat the desktop comparison with `python3 scripts/check-effect-mcp.py target/release/exomotion --video --automatic`. Its report is separate from the fixed-profile tests.

Video and animated GIF repeats can now sample different source times. Primary layers have priority within the eight simultaneous video samples. Reduce the number of delayed copies if export exceeds this budget. Text effects retain word boundaries over soft wraps and avoid the circular tangent discontinuity. Odd-facet cylinders and rings now join at their cap and wall boundaries.

## Earlier checks · 27 December 2026 · 7c0f37aafce6

The final browser rebuild passed the gallery and preset checks. Its native test executable embeds 251 descriptors and the current 1,011,995-byte pack. All 373 WebPs decoded. All 39 named presets have distinct previews. The four demo MP4s decoded without errors. See `target/effect-audit/tile-recheck.log` for the two focused tests.

The [coverage table](../../EFFECT_COVERAGE.md) lists all 196 public effects and 55 local variants. All 251 have a native operation and focused test evidence. The browser still labels 244 experimental. Cross-device behavior, equivalence to reference output and every possible animated stack remain open. The [manifest](../../shared/effect-manifest.json) separates published metadata, local controls, legacy aliases, input restrictions and per-effect evidence. The counts below describe the Linux build whose SHA-256 starts with `7c0f37aafce6`. Later sections with smaller counts document the earlier builds.

- The workspace suite passed 489 tests. Six optional cases were excluded by default. Both the Vulkan initialization test and the WGSL versus CPU pixel test were also run separately on Intel UHD Graphics (JSL) and llvmpipe. Only Box Blur and Exposure / Gamma have a WGSL fast path. CPU compositing is used for all other operations.
- The stdio MCP client checked valid and invalid values on 2,452 active controls. On a fixed frame 1,814 changed the initial image and 628 more changed under specific input conditions. The remaining ten have separate evidence from eight Text Blips sound controls and two inspector controls. These tests establish that a parameter has an observable effect. They cannot certify its entire response curve.
- The manifest maps 628 menu entries to local indices. A public XML value can differ from a stored choice index. Existing ExoMotion project values retain their ordering. The registry includes 2,001 interpolated, 447 hold and four static controls. Another 235 legacy fields are retained without editing support.
- Pyramid texture coverage includes Tile, Fit, Stretch and the anchor. Scatter Field has nine palette choices, seeded placement and per-copy compositing. Tests cover ramp direction, palette selection and reproducibility. The hybrid depth and random interpolation is an independent interpretation. The particle tempo controls currently use BPM subdivisions. Tracking follows an image patch. Feedback draws historical poses with the current texture.

### Native export checks

The client ran a parameter track, duplicate, reorder, removal and restoration on every operation. All 290 local presets matched explicit edits, including 39 named alternatives. The default MP4 sweep passed 240 of 251 tracks. All 11 exceptions passed the desktop 4:4:4 retry. [Color comparisons](chroma.md) give the error by frame. Keep the default 4:2:0 failure visible even if the retry succeeds. The [twelve-clip reel](compositor.mp4) contains actual MCP exports.

The Linux executable and the unsigned ARM64 preview APK both contained the same 251 JSON descriptors and exact artwork pack. The APK was 18,537,184 bytes with SHA-256 `bfd0c74283f4cd4895d05b04917884fd4487ce8667d4d639106d34466dacc753`. The package check reads the native library. Android installation and playback still require a signed build and device. The audited binaries include the earlier 345-tile pack. The refreshed artwork, standard preset fallback and updated MCP guide are later source changes. Rebuild both packages to include them. See [startup and preview measurements](measurements.md).

## Asset migration

The baseline was commit `b042e87`. Before replacement, SHA-256 inventories were written to `target/effect-audit/legacy.json` and `target/effect-audit/reference.json`. The original 245 files, artwork pack and packer are retained under that ignored directory. The verified old directory is also in `target/effect-audit/replaced`. A second verified backup, `.reminder/effect-backup-b042e87.tar.gz`, retains the 245 baseline files, pack, packer and both hash inventories outside Cargo clean. Both locations are ignored by Git. The original tracked assets can also be recovered from the baseline commit. To inspect the backup without changing the working tree, run

```sh
git archive b042e87 shared/assets/effects app/assets/effect-art.bin scripts/pack-effect-art.py > /tmp/exomotion-pre-migration.tar
```

The supplied documentation source and extracted APK corpus were treated as private references. The audit covered 697 files including 315 effect XML files, 369 WebPs and 13 scene presets. The public documentation sources generate the individual effect pages. The local audit compared the pages with the [online index](https://kuchingneko28.github.io/alight-motion-docs/effects/) and live catalog data for all 196 public IDs. It checked names, categories, descriptions, parameter metadata and choices programmatically. This is structured comparison, with manual review of selected implementations. Independent behavioral review is outstanding for the full set.

All 196 thumbnail bindings resolved to 184 distinct source images. Some reference names point to the same bytes or carry old extensions. All frames of the reference WebPs were decoded for integrity. The other 119 XML entries comprise 86 deprecated variants, 24 blend definitions and 9 other internal definitions. Reused identifiers and legacy import hints do not establish equivalent behavior.

No redistribution grant was established for extracted artwork, executable shader sources or preset projects. They remain outside the application and Git. The refreshed pack contains 251 base previews, 83 alternate standard previews and 39 [named preset previews](named-presets.png). Text Blips uses real waveforms from the extracted PCM of temporary native exports. The other new presets use a frame chosen for its visible difference from standard settings. Standard rows without a dedicated preview reuse the effect tile. The stable keys and provenance of each tile are in [effect-art.json](../../shared/effect-art.json). The gallery decodes visible tiles lazily and retains up to 48 textures. The source packer no longer crops third-party screenshots.

### WebP handoff after the effect implementations

Run `python3 scripts/check-effect-webp.py` with the local `effects/thumb` directory as its optional argument. It reads the manifest's stable canonical IDs, checks the foreground hashes and decodes every frame. Only the private report in `target/effect-audit/webp-bindings.json` is written. In this review the 196 public IDs mapped to 184 foregrounds and 184 matching backgrounds. 134 foregrounds are animated. All 4,399 frames decoded. No files were missing, unbound or byte-identical. Nine foreground names serve multiple effect IDs. Review these visually before binding images, especially the shared axis-cross art for VR Combined. A valid WebP alone does not establish a good visual match.

The user requested the visual switch after the full library works. Leave the native renders active until then. Recheck the distribution rights for the extracted thumbnails before packaging. Preserve original alternatives for unmatched or unlicensed art, and keep the larger background images out of the scrolling tile cache.

## Execution

Cargo embeds descriptors from `shared/assets/effects/index.json` through `shared/build.rs` for native desktop, Android and the embedded MCP server. The registry in `shared/src/effect_runtime.rs` supplies stage and control admission. MCP and the browser also check the selected layer. Incompatible layers and disabled legacy parameters are rejected at admission. Effect schema version 4 migrates recognized legacy parameter names and tracks recursively. Unknown properties remain stored. The public IDs and local IDs are both accepted by the lookup. Old variant hints and unmatched reference controls still need individual translation.

Raster operations work on the current mesh's premultiplied sRGB samples. Color decisions use unassociated RGB and restore alpha on output. Decoded MP4 frames are shared with the render path before texture upload. Numeric, point and color samples use local frame positions. Composition size, source bounds and sample scale are separate inputs. The reference [Box Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/boxblur3.html) definition uses normalized reach. The local reference's pass coordinates indicate a reach of 0.1 times Strength per axis. The implementation therefore uses different X and Y radii on a non-square composition. A separate test sums all samples in a rectangular neighborhood at three strengths and after seeking backward. No reference-device calibration has been performed.

For a single full-mix Exposure or Box Blur pass on a hardware Vulkan preview, the app can use the optional WGSL path. Box Blur uses two one-dimensional passes. Linear RGBA8 storage holds premultiplied sRGB values. The pipeline uses exact texel fetches and a 16-byte uniform per pass. It compiles on a worker on first use. Two slots each retain up to three 1-megapixel textures and two bind groups. GPU readback is used only by the test. Larger radii, larger images, mixed stacks, camera blur, other backends and export use the native Rust path. This still rasterizes source meshes on CPU. GPU acceleration of the entire graph remains outstanding.

## Compositing details

The v0.5.0 baseline treated a subset of color effects as solid-fill adjustments. A textured layer took a different path. Video textures did not have accessible decoded pixels for those CPU operations. A separate blur branch applied outside the stack could change order and clipped strengths over one. This batch retains the decoder's pixel buffer for the current texture and evaluates raster operations in list order. The aligned, unmodulated image-quad path copies source pixels directly. Rotated, fractional, modulated or nonrectangular meshes retain triangle sampling.

Matte inputs use the current alpha rather than a synthetic rectangle. A bounded two-pass distance field estimates edge width with axial and diagonal distances. Key Spill Cleaner filters the surviving interior, then projects its hue onto the luminance of edge pixels. Matte Fringe uses a separate sibling composite for the donor color. Advanced Chroma Key combines up to four exclusion or protection ranges before changing coverage. These are independent algorithms with focused tests. Exact feather falloff and sampling scales remain uncalibrated.

Fractal Ridges now dispatches through the raster stack in the preview and native export. Its procedural field uses deterministic smooth three-dimensional value noise, a folded octave sum, layer-local coordinates and a continuous evolution axis. The focused test independently calculates a one-octave pixel and checks repeatability, coverage, the documented intensity range and each active control. ExoMotion's extra `Alpha` and `Style` controls are recorded as local-only manifest entries because the public page and XML inventory do not document them; the runtime implements both but does not treat them as reference behavior. This is an original approximation, not a calibrated match for the reference renderer.

Polar Coordinates now runs as a raster inverse-map pass in the shared CPU preview/export path. Its mapping uses the documented Angle, Crop, Feather, Scale, Radius, Width, Match Ratio, Mirror, Repeat and Position controls from the [public page](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/polar.html). It samples angle around the horizontal source axis and radius on the vertical axis, clamps to the source layer, and preserves premultiplied alpha. Hidden legacy Amount, Direction and Middle fields remain for projects created with the earlier local descriptor; they do not appear in the normal effect panel. The focused fixture checks known center/perimeter samples, rotation, radial controls, crop/feather, transparent alpha, mirror symmetry and aspect correction. It establishes behavior on the CPU compositor, not GPU parity or measured reference-device pixel parity.

### Hexagon lattice and migration

The preview and export CPU compositor use the same two staggered rectangular lattices to locate the nearest hex center. The center search compares two candidates per pixel. Cell indices seed the translations and random turns, so seeking to a frame does not depend on the history of playback. Sampling uses premultiplied colors. Each pass retains one source and one destination raster.

| Effect | Operation | Independent fixture |
| --- | --- | --- |
| [Hexagon Tile Rotate](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/hexrotate.html) | Inverse rotation about the local center, radius-dependent swirl and seeded per-cell turn | A quarter turn fixes three centers and maps the pixels to their right to the samples above them. |
| [Hexagon Tile Shift](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/hexshift.html) | One seeded direction per cell with a shared travel distance | Compare displacement magnitude and direction within one cell and across two adjacent cells. |
| [Hexagon Tiling](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/hextile.html) | Repeat the texture in local hex coordinates with crop, twirl and transparent or wrapped edges | Check six neighbors, fully transparent gaps, half-covered edges and a wrapped sample against a coordinate chart. |
| [Hexagon Array](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/hexarray.html) | Color by cell, row, sector or underlying center sample and composite into the source alpha | Check the three color classes, partial alpha, alpha-scaled coverage and punch out. |

Project effect version 4 recognizes the old Hexagon and Fractal Ridges property names on both saved values and tracks. The hexagon pitch is expressed as a percentage of the short side in this implementation. A legacy count of 20 gives a pitch of 5%. The old tiling stretch pair becomes a horizontal ratio. Existing canonical properties take priority over aliases. Legacy settings without an established equivalent, including old edge styles, remain stored. The scale convention, seeded directions and decorative sector patterns still need comparison against reference-device captures. The CPU checks do not establish shader parity.

The MCP stack check duplicates each of these five passes, disables the copy and restores the stack. It moves Wipe across each warp to check the direction of sampling across a boundary. For Hexagon Array it moves Invert before and after the solid fill to test which operation sets the center color. The spatial demo remuxes the five native 13-frame MP4s in Polar, Rotate, Shift, Tiling and Array order. Its decoded RGB frames must equal the individual decoded clips byte for byte.

To reproduce a single edit on an imported image, use a layer spanning at least 13 frames. Substitute the layer ID and the effect ID returned by the add call. Frame numbers on the effect track are relative to the layer start.

```json
{"name":"effect_get","arguments":{"layer_id":"LAYER","effect_type":"com.alightcreative.effects.hexrotate"}}
{"name":"layer_effect_add","arguments":{"layer_id":"LAYER","effect_type":"hexagontilerotate","parameters":{"size":10,"rotate":45}}}
{"name":"layer_effect_update","arguments":{"layer_id":"LAYER","effect_id":"EFFECT","keyframes":{"rotate":[{"frame":0,"value":45},{"frame":12,"value":145}]}}}
```

Seek the preview to the layer start and then 6 and 12 frames later. The cell centers should stay fixed while individual image details turn. The compatible desktop MP4 profile uses H.264 4:2:0 at CRF 15. For desktop review of fine color detail, `project_export` accepts `{"format":"mp4","chroma":"444"}`. This opt-in mode uses CRF 10. It may use more storage and some players cannot decode 4:4:4. The audit downloads and discards each temporary export through MCP.

Gradient anchors use layer-centered design units. Palette choices use their numeric IDs, including the nonsequential CGA entry. Channel Remap HSV reserves index 4 for legacy luminance and keeps 5 and 6 for constants. A wheel track contains hue in degrees, saturation from zero to one and level from negative one to one. The editor, MCP and runtime sample each component in local frames. Long Shadow uses parallel occlusion samples. Radial Shadow traces toward a point and Rays accumulates thresholded radiance. Samples are capped at 96. Bump Map 2 uses original procedural surfaces or layer and background luminance. Its shading selector retains a legacy diffuse option at zero. Preset surface appearance, light falloff and shadow reach have no reference-device calibration.

See [the MCP guide](../../mcp/docs/guide.md) for calling the native effect tools. Inspect `runtime.compatible`, `runtime.experimental`, `runtime.unsupported_controls` and `runtime.animation` for the selected layer. Enter the numeric choice index given by the runtime. Check the experimental flag and unsupported controls before choosing a preset or writing a track.

## Reproduce

Run from the repository root. The video checks need FFmpeg. The two artifact scripts need Pillow and the comparison sheet uses DejaVu Sans.

```sh
cargo fmt --all -- --check
cargo clippy --release --workspace --all-targets --offline --locked -j 2
cargo --config profile.test.package.exomotion-app.debug=0 test --workspace --locked --offline -j 2 --no-fail-fast -- --test-threads=2
WGPU_BACKEND=vulkan cargo --config profile.test.package.exomotion-app.debug=0 test -p exomotion-app --lib --locked --offline -- --ignored --nocapture --test-threads=1 renderer_initializes_on_selected_driver gpu_matches
EXO_FX_OUTPUT="$PWD/target/effect-audit/current-demo" cargo --config profile.test.package.exomotion-app.debug=0 test -p exomotion-app --lib --locked --offline -- --ignored --test-threads=1 render_examples render_more_tiles
EXO_FX_OUTPUT="$PWD/target/effect-audit/current-demo" cargo --config profile.test.package.exomotion-app.debug=0 test -p exomotion-app --lib --locked --offline -- --test-threads=1 tracking_mp4_preview_archive_and_disable
cargo build --offline --locked --release -p exomotion-app --bin exomotion -j 2
CARGO_NET_OFFLINE=true EXOMOTION_BUILD_JOBS=1 bash scripts/preview.sh --no-test --optimized-debug
python3 scripts/check-effect-mcp.py target/release/exomotion --controls
python3 scripts/check-effect-mcp.py target/release/exomotion --pixels
python3 scripts/check-effect-mcp.py target/release/exomotion --video --automatic
python3 scripts/check-effect-mcp.py target/release/exomotion --panorama-video
python3 scripts/check-effect-audio.py target/release/exomotion
python3 scripts/check-effect-presets.py target/release/exomotion
python3 scripts/check-effect-output.py target/effect-audit/current-demo
python3 scripts/effect-coverage.py
python3 scripts/check-effect-manifest.py
python3 scripts/check-effect-tiles.py
```

Run the video checks separately. A nonzero exit for a completed sweep records failed comparisons. Keep the output and run both retry profiles. Use `--resume` on an interrupted sweep with the same inputs and binary.

To refresh the offline pack, first run both render generators above. Then run these two commands before rebuilding desktop and Android. The thumbnail pass uses an isolated project and leaves the full preset validation report intact.

```sh
python3 scripts/check-effect-presets.py target/release/exomotion --tiles target/effect-audit/current-demo
python3 scripts/pack-effect-art.py target/effect-audit/current-demo
```

The manifest generator uses the private local `target/effect-audit/references.json`, baseline inventory and test logs. Supply the workspace and GPU test outputs in `target/effect-audit/final.log` and `target/effect-audit/gpu.log`. It is not a build dependency. A checkout without those local files can use the committed manifest, build the app and run the fixture suite.

## Render evidence

The [native video](effects.mp4) contains 48 frames at 24 fps, 320×180. The exposure gamma, box strength and hue tracks have keys at frames 0, 16, 32 and 47. [The comparison sheet](preview-export.png) uses those same frame indices after decoding H.264. Mean absolute RGB errors were 2.35, 2.73, 1.78 and 2.67 on a scale of 255. [Channel measurements](comparison.json) and [native sample renders](native-renders.png) accompany the clip. These are original test patterns. The PNGs are native offscreen renders, separate from the hardware pipeline comparison.

## Motion and instances

Time Quantization holds visual samples at layer-local ticks. It applies to transform, color, opacity, vector and effect evaluation as well as decoded video sampling. The composition clock, audio and half-open trim boundaries keep advancing. Changing the quantizer in the inspector refreshes the selected track at the current playhead. A regression test toggles the effect without a seek. Auto-Shake interpolates seeded samples or holds them in Classic mode. Random Jitter holds positions for the selected frequency. Random Displacement interpolates two noise scales. The depth contribution reaches the camera projection as well as the pose. Stretch Axis inverse-projects onto the user-specified direction. Offset wraps bilinear neighbors inside the unpadded content rectangle.

Linear, Grid, Radial and Scatter Repeat reuse one temporary layer and the existing draw path. Layout effects share a budget of 64 extra instances per source. Simple Repeat has a separate budget of 9,999 and Repeat Along Path allows 150. Echo allows 20 per effect within its 64-copy stack limit. Stacked layouts draw independent copies of the source in stack order. They do not recursively multiply each other's counts. Grid Repeat uses a near-square arrangement with the source in the first cell. Radial Repeat uses a half-open circle for a 360 degree sweep. Scatter Repeat interpolates seeded points in a disk. Range controls use the stored ExoMotion property names in the manifest. The fill control currently changes the solid color of a copy. Other fill types and exact equivalence with reference layouts need further work.

## MP4 alpha and remote checks

The old H.264 writer sent straight RGBA data to an encoder that dropped the alpha plane. A partly keyed pixel could reappear at full brightness. The shared video path now composites over the chosen background with black behind any remaining transparency. PNG output still retains transparency. A native regression test samples a half-covered colored patch in the PNG and both decoded frames. The new behavior applies to the desktop FFmpeg and Android encoder inputs.

The CLI client creates an isolated project and sends real JSON-RPC requests to the executable. The controls test checks minimum, default and maximum track values, or representative valid values for unbounded and discrete types. It also submits a malformed or out-of-range value for each control. The pixel probe changes one property at a time on frame 6. A conditional control, a hidden feature or a neutral value can give identical output. The coverage manifest records these probes separately from behavioral assertions.

The video check requests a temporary 13-frame MP4 per operation, downloads its bytes and discards the remote handle. Each decoded clip is compared to the native PNGs at frames 0, 6 and 12. A second comparison independently converts those PNGs through YUV 4:2:0 to help isolate chroma subsampling. The original raw RGB limit of 9/255 remains in force. [Sampled remote edits](remote-export.png) show frame 12 with the chosen track returned to its default, then with the edited value, then in the downloaded MP4.

## Desktop and ARM64 measurements

The table below is historical data from the earlier 124-operation build, measured on an Intel Celeron N5100 with four cores, 7.5 GiB RAM and integrated Intel UHD Graphics (JSL). The editor reported Vulkan under Wayland. The comparison binary was extracted from the local 0.5.0 Debian package. The benchmark uses a private empty library. One launch per binary was sampled every 50 ms for roughly four seconds. Opening the DRM render node is an initialization milestone. Window presentation latency and long idle memory were not measured. These measurements predate the hexagon batch.

| Measurement | Baseline | 124 operations |
| --- | ---: | ---: |
| Release executable bytes | 22,791,928 | 21,581,864 |
| ARM64 debug APK bytes | 36,636,500 | 35,682,132 |
| First observed render node, ms | 306 | 104 |
| Last startup RSS, KiB | 94,696 | 95,352 |
| Peak startup RSS, KiB | 95,896 | 97,052 |
| Peak DRM total system memory, KiB | 215,180 | 227,628 |
| Peak DRM resident system memory, KiB | 214,512 | 214,640 |
| Box Blur median preview request, ms | 33.30 | 38.54 |
| Box Blur preview requests per second | 30.03 | 25.95 |
| Box Blur peak RSS, KiB | 20,664 | 19,480 |
| Exposure median preview request, ms | 24.50 | 26.41 |
| Exposure preview requests per second | 40.82 | 37.87 |
| Exposure peak RSS, KiB | 20,136 | 19,116 |

The 134-operation Linux executable is 21,688,344 bytes (SHA-256 `40c99f838abec85ec93e087ccc4b69ae9dfdab4dbb9ec818e75f9713a34715fd`). `check-effect-package.py` found all 251 descriptor files and the complete 615,158-byte art pack embedded in that executable. The 35,714,900-byte ARM64 preview APK predates Fractal Ridges and the five spatial effects. Its embedded artwork is also older. No Android device was attached for this run.

| Preview RPC probe | 0.5.0 baseline | Earlier 128-operation build |
| --- | ---: | ---: |
| Box Blur median, ms | 33.71 | 40.33 |
| Box Blur requests/s | 29.66 | 24.79 |
| Box Blur peak RSS, KiB | 20,440 | 19,464 |
| Exposure median, ms | 25.48 | 26.44 |
| Exposure requests/s | 39.25 | 37.82 |
| Exposure peak RSS, KiB | 20,088 | 18,972 |

Those earlier Box Blur and Exposure probes were slower than the baseline in that run; they were measured before Fractal Ridges and predate this 134-operation executable. Exposure now returns the intended +1-stop center sample `(128, 200, 255)` instead of leaving the baseline sample unchanged. These measurements do not show a performance improvement.

The request timings include 320×180 native rendering, PNG encoding, base64, stdio and JSON parsing for 20 frames following a warm-up frame. They measure single-client throughput. Interactive preview FPS and GPU frame times are still unknown. Both requests took longer in this run. In the baseline the exposure request left the input center at RGB (64, 100, 144). The updated code returned (128, 200, 255) at +1 stop. These two exposure timings cover different amounts of useful work.

```sh
old=target/effect-audit/baseline/usr/bin/exomotion
python3 scripts/measure-effect-startup.py "$old" target/release/exomotion
python3 scripts/measure-effect-preview.py "$old" target/release/exomotion
python3 scripts/measure-effect-preview.py --spatial target/release/exomotion
```

The earlier 128-operation video sweep kept its failure threshold. Its 128×128 4:2:0 raw checks failed for Cartoon, Stripes, Grid, Dissolve and Noise. Repeating those tracks at 384×384 gave respective worst-frame errors of 4.64, 5.28, 5.24, 11.16 and 59.41. The last two still exceed 9. A separate 128×128 H.264 4:4:4 export brought Cartoon, Stripes, Grid and Dissolve under 9; Noise remained over at 10.24. Once the 4:2:0 references also undergo the independent subsampling step, Dissolve and Noise fall under 9, but that does not clear the raw threshold. Four same-frame probes that were inconclusive at default settings changed after the input or control setup was adjusted. The old 755-control sensitivity matrix had a visible result for every sampled parameter after using an asymmetric chart, non-centered layers and edge-reaching tile settings. That evidence belongs to the older binary hash. The 129-operation build only had current-binary MP4 evidence for Fractal Ridges. The current sweep and any failed comparisons are tracked separately in [the coverage table](../../EFFECT_COVERAGE.md).

## Earlier spatial batch results

The Linux release test run passed 296 application, 34 shared, 3 raster and 1 tools test. Five optional app tests were ignored in that run. The demo and existing Vulkan parity checks ran separately and passed. The latter compares Exposure and Box Blur only. The five new CPU implementations passed focused pixel tests, the shared history and archive checks, duplicate and stack order checks, disabling and reverse seeks. All ten newly rendered spatial thumbnail and default preset files matched the packed input files from the first render.

The MCP client exercised animated edits on 134 native operations. 130 initial probes showed a difference at the same timestamp. More specific input and control combinations confirmed the remaining four, Fade, Particles, Random Jitter and Timecode. Across all 824 editable parameters, 626 samples changed the default fixture and another 198 changed a conditional setup. Match Ratio on Polar needs a non-square raster. The test sets the media action to Stretch before resizing, then restores Fit and the original transform. A positive sensitivity test alone cannot confirm the visual meaning of a parameter.

| Effect | 128 px 4:2:0 | 384 px 4:2:0 retest | 128 px 4:4:4 retest |
| --- | ---: | ---: | ---: |
| Polar Coordinates | 4.64 | — | — |
| Hexagon Tile Rotate | 7.55 | — | — |
| Hexagon Tile Shift | 7.18 | — | — |
| Hexagon Tiling | 12.48 | 5.55 | 4.98 |
| Hexagon Array | 15.42 | 5.86 | 3.31 |

Values show the largest per-frame mean absolute RGB error on a 0–255 scale for frames 0, 6 and 12. The acceptance limit is below 9. The default 128×128 test still fails for Cartoon, Dissolve, Grid, Hexagon Array, Hexagon Tiling, Noise and Stripes. Only Dissolve and Noise failed the 384×384 retest. All seven passed the optional desktop 4:4:4 retest, including Noise with a maximum error of 6.37. The default and detailed runs exit with a failing status by design when a comparison fails. The full-color profile changes both chroma sampling and quantization, so the comparison cannot isolate their individual contributions.

[Spatial animation](spatial.mp4) · [Default and full-color exports](chroma-checks.png) · [Current MCP comparison](remote-export.png)

The comparison sheet shows the default at frame 12, then the preview and both exports at the frame with the largest 4:2:0 error. A completely dissolved final frame would obscure the lost detail, so the Dissolve comparison uses frame 0.

### Linux measurements for the spatial batch

One launch per binary used an isolated library on Xvfb with Vulkan llvmpipe on the four-core Celeron N5100, 7.5 GiB RAM. The 0.5.0 Debian baseline opened its first render node after 0.256 s and the current executable after 0.205 s. This measures device initialization, not the first visible frame. At the end of the four-second sample the baseline process used 158,616 KiB RSS and the new process used 159,688 KiB. Peak RSS was 161,952 and 163,276 KiB respectively. The software driver supplied no DRM memory counters. These runs cannot measure physical GPU memory or predict Android performance.

The table measures a warm-up and 20 subsequent 320×180 requests with the original asymmetric fixture. The app rendered each requested frame and sent it over stdio as a PNG. Compilation was paused during these measurements.

| Effect | Baseline median ms | Current median ms | Current requests/s | Current peak RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| Box Blur | 40.94 | 41.64 | 24.02 | 19,464 |
| Exposure | 28.82 | 26.87 | 37.21 | 19,220 |
| Polar Coordinates | — | 38.58 | 25.92 | 19,732 |
| Hexagon Tile Rotate | — | 40.13 | 24.92 | 19,548 |
| Hexagon Tile Shift | — | 39.69 | 25.19 | 19,384 |
| Hexagon Tiling | — | 49.64 | 20.15 | 19,056 |
| Hexagon Array | — | 33.26 | 30.07 | 18,968 |

The baseline Exposure request left the fixture unchanged. The new Exposure request at one stop returned the expected center pixel. Box Blur had a slightly higher median latency in this run. These RPC measurements do not establish a general performance gain or real-time UI playback.

## Panorama batch

[360º Viewer](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/vr-player.html), [360º Reorient Sphere](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/360-reorient-sphere.html) and [VR Combined](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/vr-combined.html) use the existing raster stage on image and video layers. The CPU renderer maps camera rays back to longitude and latitude. Sampling wraps at the image seam, clamps at the poles and blends premultiplied colors. Yaw alone skips per-pixel trigonometry in equirectangular output.

Use `rotate` in degrees for multiple turns and `orient` for quaternion orientation along the shortest arc. See the [MCP examples](../../mcp/docs/guide.md). Native viewer aspect indices are 0–4. Foreign sparse spinner values are not automatically converted. Positive yaw looks right and positive pitch looks up. The default perspective view uses a 90° horizontal field of view. The projection convention, lens calibration and legacy controls remain experimental.

Before the two edge fixes the optimized workspace run passed 338 tests and skipped five optional tests. Four new checks covered the seam and poles, camera landmarks, projection mode and frame ratio, and animated orientation with reopen. Native example rendering and the Vulkan check passed separately. The Vulkan comparison covers Exposure and Box Blur only.

Two further regression tests check every pixel across half-pixel raster boundaries, then compare landmarks in a reopened project after 45° and 90° media rotation. The media mesh now rotates after panorama projection. After those changes, 302 application tests passed and five optional tests were ignored. The Vulkan parity test passed separately. Reproduce the application run without extra app debug symbols with `cargo --config profile.test.package.exomotion-app.debug=0 test --locked --offline -j 2 -p exomotion-app --lib -- --test-threads=2`.

The moving clip test also compares the central 128×128 pixels at frame 6 after a 90° media rotation against the same region rotated by the test client. The first release build had RGB mean absolute error 106.8017 for Reorient. The corrected release produced 0 for each of the three projections. Returning the layer to 0° restored its original frame exactly.

For layers that use backdrop effects on the same stack, the backdrop path still rasterizes over the whole stage. A rotated or off-center panorama combined with a backdrop can sample stage padding. This case needs a separate local-to-stage pass.

```sh
python3 scripts/check-effect-mcp.py target/release/exomotion --panorama-video
python3 scripts/check-effect-mcp.py target/release/exomotion --video --keys=viewer360,reorient360,vrcombined --chunk=sphere
```

The [moving input check](panorama-input.png) imports a generated 256×128 H.264 clip through MCP. It compares yaw landmarks at 0°, 45° and 90° against the corresponding source frames, checks reverse seeks and removes each effect to recover the unmodified source. It decodes all 13 frames per projection. The worst per-frame RGB mean absolute errors on a 0–255 scale were 3.1295 for Reorient, 1.8688 for Viewer and 1.2613 for Combined. The [animated chart demo](panorama.mp4) uses separate source and keyframe fixtures.

The corrected build's MCP control suite exercised 847 parameter boundaries, invalid values and animation settings. Of the isolated pixel probes, 644 changed the primary fixture and 203 needed specific layer or parameter conditions. All 23 controls for the panorama family gave a visible change. For VR Combined, distance, width and height need Flatten enabled. This checks responsiveness. Landmark tests separately check the projection math.

The corrected release (`c43240193c171d428c04f469cb416d9e720d858b2a635d2abc876d1917edcf2c`) tested 137 operations through MCP. 130 met the 128×128 raw H.264 comparison threshold. Cartoon, Hexagon Tiling, Hexagon Array, Stripes, Grid, Dissolve and Noise exceeded it. Dissolve and Noise still exceeded it at 384×384. All seven passed with optional desktop 4:4:4. The report retains the initial failures. The three new panorama chart tests peaked at 1.4931, 4.1710 and 4.1734 for Viewer, Reorient and Combined respectively.

### Linux measurements for the panorama batch

One Xvfb run per binary on the Celeron N5100 used Vulkan llvmpipe. Both opened a render device descriptor at 0.153 s, which does not measure first visible frame. The earlier baseline and latest executable were 22,791,928 and 21,711,928 bytes. Their final resident samples were 162,500 and 159,168 KiB and their peaks were 162,500 and 162,652 KiB. No hardware GPU memory counters were available.

The 320×180 preview benchmark used a warm-up followed by twenty requests over stdio. These rates include encoding and transport and do not measure interactive playback.

| Effect | Median ms | Requests/s | Peak RSS KiB |
| --- | ---: | ---: | ---: |
| Viewer | 30.76 | 32.51 | 18,884 |
| Reorient Sphere | 37.17 | 26.90 | 19,260 |
| VR Combined | 35.14 | 28.45 | 19,588 |

## Outstanding work

- Verify experimental operations against reference-device fixtures, including every supported keyframe combination, media type and interaction between stages. The named local presets do not reproduce every private XML preset association.
- Raster filters run per tessellated mesh. Backdrop operations can sample lower visible siblings, but the general raster path does not yet flatten mixed-texture groups. Transform, text and stroke phases precede the raster stack. They cannot yet interleave arbitrarily with raster effects.
- Preview intermediates have a 2048-pixel side limit and a 3-megapixel budget. Export allows 8192 pixels per side and 12 megapixels. Very large surfaces may be resampled. Repeat budgets are described above. Full glyph shaping and repeated media sampling at independent delays need further verification.
- The private source may include proprietary-only functionality. No corresponding entitlement check has been changed. All added visual implementations are original to ExoMotion.
- Physical Android playback, thermal throttling, interactive frame pacing and measurements on an Intel i3 remain unverified.
