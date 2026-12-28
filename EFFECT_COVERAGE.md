# Effect coverage

This is a partial rebuild. No effect has passed the entire requested device, parameter and export matrix.
The reference contains 196 public entries. The app has 251 distinct descriptors, including 55 local variants. Of the 251 operations with native dispatch, 196 map to public entries.
The manifest lists 907 controls that extend beyond the documented parameter lists. 18 documented vectors use a separate depth field. The manifest records 334 direct aliases for legacy properties.
Focused assertions cover 251 entries. 244 operations carry an experimental label. 0 are blocked.
Raw video comparisons cover 251 of 251 native operations. 0 tested entries exceeded the limit. 0 same-frame probes remain inconclusive. 0 more changed after a detailed input/control setup.

The [desktop editor regression](docs/effect-checks/editor-regression.json) ran against the updated Linux x86-64 release binary. For each of the 251 entries, the native MCP test compared 128 × 128 previews with decoded MP4 frames 0, 6 and 12. All 753 comparisons were below the limit of 9 mean absolute RGB levels out of 255. The largest error was 6.3695 for Noise. Every tested track changed its same-frame sample, restored the disabled baseline and repeated the middle frame after seeking backward. These are small fixtures with one primary animated property per effect. They cannot establish reference equivalence, Android behavior or real-time performance.

Separate MCP validation covered all 35 Flip and 3 Text Spacing controls. All 38 passed input and keyframe checks. Thirteen changed the base fixture, and the other 25 changed pixels with their dependent settings enabled. The [Null and title test](docs/performance-android.md) also checks near-edge clipping after Y rotation. The broader property and preset sweeps below are historical and predate the new word spacing control and exposed Flip Y rotation.

Of 2452 sampled properties, 2442 changed pixels and 10 have separate audio or inspector evidence. 0 available controls remain unresolved. 235 other legacy fields are preserved but disabled.
The preset checks matched 290 of 290 tested local entries against explicit edits, including 39 named alternatives. This measures local consistency only.

The private XML inventory has 265 reference preset associations. Local presets are tested against explicit local settings. Matching a reference control ID does not guarantee identical default values, numeric ranges, units or menu indices.
The manifest translates 628 documented option values to local menu indices in reference_choice_indices. Public values can be sparse or use a different order. Local IDs are preserved for existing projects.
The registry exposes 2002 interpolated, 447 stepped and 4 static fields. Read the selected effect’s MCP metadata before editing an enum or track.

Targeted means the named assertion passed for its fixture only. Experimental implementations need more testing even after a focused check passes. Blocked rows have no matching renderer. Catalog and thumbnail tests do not qualify as visual checks.

[Parameter and asset inventory](shared/effect-manifest.json) · [Migration and test notes](docs/effect-checks/README.md) · [Samples](docs/effect-checks/native-renders.png) · [Decoded video comparison](docs/effect-checks/preview-export.png) · [Video](docs/effect-checks/effects.mp4)

The source pack contains 251 effect previews and 39 named preset tiles. [Preset sheet](docs/effect-checks/named-presets.png)

Desktop automatic profile passed 251/251 exports on d867ce3dee95. FFprobe confirmed 250 full-color and 1 compatible outputs. Android uses 4:2:0. [Earlier 4:2:0 limitations](docs/effect-checks/chroma.md) remain relevant for compatible players.

Compared all 196 generated pages against their published articles. Headings, descriptions, tips, effect IDs and 1763 parameter table rows matched. The manifest includes each article digest and the unresolved pixel controls for each operation.

[Twelve native MCP clips in sequence](docs/effect-checks/compositor.mp4)

[Panorama projections from native MCP exports](docs/effect-checks/panorama.mp4)

[Moving 2:1 MP4 input](docs/effect-checks/panorama-input.png) · 39 decoded export frames across three projections, yaw landmarks and reverse seeks. Maximum per-frame RGB mean absolute error 3.1295 on a 0–255 scale.

At frame 6, the 90° layer rotation test compares each projection against a quarter-turn of the unrotated preview. Maximum central 128×128 RGB mean absolute error 0.0000.

[Polar and hexagon animation from native MCP exports](docs/effect-checks/spatial.mp4)

## Public documentation by category

| Category | Documented | Native dispatch | Targeted checks | Blocked |
| --- | ---: | ---: | ---: | ---: |
| 3D | 20 | 20 | 20 | 0 |
| Blur | 20 | 20 | 20 | 0 |
| Color | 32 | 32 | 32 | 0 |
| Distort | 29 | 29 | 29 | 0 |
| Drawing | 17 | 17 | 17 | 0 |
| Matte | 11 | 11 | 11 | 0 |
| Opacity | 7 | 7 | 7 | 0 |
| Other | 8 | 8 | 8 | 0 |
| Procedural | 24 | 24 | 24 | 0 |
| Repeat | 7 | 7 | 7 | 0 |
| Text | 6 | 6 | 6 | 0 |
| Transform | 15 | 15 | 15 | 0 |

## Additional checks

Changing one parameter at a time on frame 6 affected 1814 out of 2452 samples. 638 were unchanged under the default conditions. A second probe with dependent controls or adjusted values changed 628 more, leaving 10 without a visible difference. Separate checks cover 10 of these. See single_control_pixels for the chosen values.
Typed MCP validation exercised 2452 controls, including invalid input. 0 failed. See mcp_boundaries for each result. Each result covers input validation.
Undo, redo, project ZIP import, default render comparison and disabled output passed together for 251 operations.
The client performed duplicate, removal and reordering checks for 251 operations. Reordering checks include restoration and do not require unrelated stages to change pixels.
The stdio client exercised a parameter track on 251 native operations. See the checks field of each manifest row. This does not certify every parameter.
[Remote edits and exported frames](docs/effect-checks/remote-export.png)
Same-frame changes were confirmed for 251 of 251 operations (including 0 after a detailed input/control setup). Decoded H.264 checks cover 251 operations, sampled at 0, 6 and 12 frames. Each raw RGB mean absolute error must be below 9/255. The manifest also reports error after an independent conversion using the detected pixel format.

## 3D

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| 3D Fracture (local) | fracture3d | Raster | targeted checks passed | solid_fracture3d. progress · 444 · max frame MAE 1.56. Additional local fields include progress, pieces, seed, impact, force, spread, direction, gravity, spin, depthPush, thickness, light, intensity, fade |
| 3D Scatter (local) | scatter3d | Raster | targeted checks passed | solid_scatter3d. shape · 444 · max frame MAE 2.58. Additional local fields include shape, spacing, size, depth, depthSpacing, scatter, seed, spin, rotX, rotY, rotZ, axis, twist, perspective, light, lightHeight, intensity, shading |
| [Box](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-box.html) | box | Raster | targeted checks passed | solid_box. rotate · 444 · max frame MAE 1.26. 13 disabled controls. Additional local fields include rotX, rotY, rotZ, smoothing, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texMirror, texAnchor, alight, alLight, alElev, faceStyle, lightStyle |
| [Cube](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/cube2.html) | cube | Raster | targeted checks passed | solid_cube. rotate · 444 · max frame MAE 0.60. 15 disabled controls. Additional local fields include rotX, rotY, rotZ, edge, smoothing, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texRepeatX, texRepeatY, texMirror, texAngle, texOffset, texAnchor, style, alight, alLight, alElev, alHeight, alDepth, alShading |
| [Cylinder](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-cylinder.html) | cylinder | Raster | targeted checks passed | solid_cylinder, cylinder_odd_facets_keep_the_front_rim_closed. rotate · 444 · max frame MAE 0.63. 11 disabled controls. Additional local fields include rotX, rotY, rotZ, smoothing, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texMirror, texAnchor, alight, alLight, alElev |
| [Ellipsoid](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-ellipsoid.html) | ellipsoid | Raster | targeted checks passed | solid_ellipsoid. rotate · 444 · max frame MAE 1.04. 12 disabled controls. Additional local fields include rotX, rotY, rotZ, squeezeRatio, flattenRatio, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texMirror, texAnchor, alight, alLight, alElev |
| [Flip Layer](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/flip3.html) | flip | Raster | targeted checks passed | symmetry_and_projected_corners, solid_flip, projection_texture_modes_and_corner_anchor, flip_light_preserves_alpha_and_tints_diffuse_and_specular. angle · 444 · max frame MAE 1.27. 5/5 local preset checks. 6 disabled controls. Additional local fields include rotX, rotY, rotZ, back, backColor, position, scale, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texRepeatX, texRepeatY, texMirror, texAngle, texOffset, texCrop, texAnchor, pivotDepth, style, alZ, depthTravel |
| [Heart](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-heart2.html) | heart | Raster | targeted checks passed | solid_heart. rotate · 444 · max frame MAE 1.11. 14 disabled controls. Additional local fields include rotX, rotY, rotZ, heartSize, depth, smoothing, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texRepeatX, texRepeatY, texMirror, texAnchor, style, alight, alLight, alElev |
| [Hexagonal Prism](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-hexprism.html) | hexprism | Raster | targeted checks passed | solid_hexprism. rotate · 444 · max frame MAE 0.80. 12 disabled controls. Additional local fields include rotX, rotY, rotZ, depth, smoothing, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texMirror, texAnchor, alight, alLight, alElev |
| [Hollow Box](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-hollowbox.html) | hollowbox | Raster | targeted checks passed | solid_hollowbox. rotate · 444 · max frame MAE 0.66. 14 disabled controls. Additional local fields include rotX, rotY, rotZ, thickness, smoothing, interior, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texMirror, texAnchor, style, alight, alLight, alElev |
| [Octahedron](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-octahedron.html) | octahedron | Raster | targeted checks passed | solid_octahedron. rotate · 444 · max frame MAE 1.68. 12 disabled controls. Additional local fields include rotX, rotY, rotZ, radius, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texMirror, texAnchor, alight, alLight, alElev, alHeight |
| [Page Curl](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/pagecurl.html) | pagecurl | Raster | targeted checks passed | solid_pagecurl. progress · 444 · max frame MAE 0.95. 7 disabled controls. Additional local fields include shine, shadow, follow, style, roll, space, rollAlpha, frontShadow |
| [Pyramid](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-pyramid.html) | pyramid | Raster | targeted checks passed | fx_projection_lighting_and_disabled_state_round_trip_to_png, pyramid_texture_normals_and_edge_samples, solid_pyramid, pyramid_mapping_modes_with_materialized_defaults, projection_texture_modes_and_corner_anchor. rotate · 444 · max frame MAE 1.04. 8 disabled controls. Additional local fields include rotX, perspective, rotY, rotZ, base, shading, light, lighting, lightHeight, glossiness, texMode, texMirror, texAnchor, alight, alLight, alElev |
| [Raster Extrude](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-extrude.html) | rasterextrude | Raster | targeted checks passed | solid_rasterextrude. rotate · 444 · max frame MAE 1.11. 9 disabled controls. Additional local fields include rotX, rotY, rotZ, interior, perspective, shading, light, lighting, lightHeight, glossiness, style, alLight, alElev |
| [Ring](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-ring.html) | ring | Raster | targeted checks passed | solid_ring. rotate · 444 · max frame MAE 0.42. 5 disabled controls. Additional local fields include orientA, orientB, orientG, rotX, rotY, rotZ, smoothing, intensity, texMirror |
| [Spherize](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/spherize2.html) | spherize | Raster | targeted checks passed | solid_spherize. rotate · 444 · max frame MAE 1.04. 10 disabled controls. Additional local fields include rotX, rotY, rotZ, coverage, projection, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texRepeatX, texRepeatY, texMirror, texAnchor, alight, alLight, alElev |
| [Star Polyhedron](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-starpoly.html) | starpolyhedron | Raster | targeted checks passed | solid_starpolyhedron. rotate · 444 · max frame MAE 1.12. 27 disabled controls. Additional local fields include orientA, orientB, orientG, rotX, rotY, rotZ, starSize, starDepth, smoothing, points, alPos, alScale, radius, perspective, intensity, alShine, alAmbient, alColor, shading, light, lighting, lightHeight, glossiness, alMirror, alRepeatX, alRepeatY, alTexAngle, alCrop, texMode, texMirror, texAnchor, style |
| [Star Prism](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-starprism.html) | starprism | Raster | targeted checks passed | solid_starprism. rotate · 444 · max frame MAE 0.68. 15 disabled controls. Additional local fields include rotX, rotY, rotZ, points, radius, inner, depth, smoothing, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texMirror, texAnchor, starStyle, style, alight, alLight, alElev |
| [Three-axis Cross](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-plus.html) | cross | Raster | targeted checks passed | solid_cross. rotate · 444 · max frame MAE 0.65. 15 disabled controls. Additional local fields include rotX, rotY, rotZ, reach, thickness, smoothing, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texMirror, texAnchor, keep, style, alight, alLight, alElev |
| [Torus](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-torus.html) | torus | Raster | targeted checks passed | solid_torus. rotate · 444 · max frame MAE 1.44. 10 disabled controls. Additional local fields include rotX, rotY, rotZ, perspective, shading, light, lighting, lightHeight, glossiness, texMode, texMirror, texAnchor, alight, alLight, alElev |
| [Triangular Prism](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/s3d-triprism2.html) | triprism | Raster | targeted checks passed | solid_triprism. orient · 444 · max frame MAE 0.57 |
| [Tunnel](https://kuchingneko28.github.io/alight-motion-docs/effects/3d/tunnel.html) | tunnel | Raster | targeted checks passed | solid_tunnel. depth · 444 · max frame MAE 2.09. 10 disabled controls. Additional local fields include rotX, rotY, rotZ, speed, twist, repeat, position, scale, style, wrapStyle |

## Blur

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| Beat Blur (local) | beatblur | Raster | targeted checks passed | local_beatblur. strength · 444 · max frame MAE 1.38. Additional local fields include strength, decay, beats, offset, bpm |
| Blur (local) | blur | Raster | targeted checks passed | local_blur. strength · 444 · max frame MAE 1.23. Additional local fields include strength, shape, iterations, style |
| [Box Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/boxblur3.html) | boxblur | Raster | targeted checks passed | rectangular_average_and_layer_time, gpu_matches_premultiplied_cpu_reference, box_blur_softens_edges_and_fade_changes_frame_alpha, remote_cut_skill_renders_native_fx_and_adjacent_shots. strength · 444 · max frame MAE 1.54. 3/3 local preset checks |
| [Chromatic Vortex Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/chromatic-vortexblur.html) | chromaticvortexblur | Raster | targeted checks passed | chromatic_shutters_separate_channels_and_warp_obeys_axis. centerPoint · 444 · max frame MAE 0.87 |
| [Chromatic Zoom Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/chromatic-zoomblur.html) | chromaticzoomblur | Raster | targeted checks passed | chromatic_shutters_separate_channels_and_warp_obeys_axis. centerPoint · 444 · max frame MAE 1.08 |
| Denoise (local) | denoise | Raster | targeted checks passed | local_denoise. strength · 444 · max frame MAE 0.90. Additional local fields include strength, radius, detail |
| [Directional Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/dblur.html) | directionalblur | Raster | targeted checks passed | directional_kernel_gaussian_mass_and_inner_alpha. strength · 444 · max frame MAE 1.27 |
| [Gaussian Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/gaussianblur.html) | gaussianblur | Raster | targeted checks passed | directional_kernel_gaussian_mass_and_inner_alpha. strength · 444 · max frame MAE 1.58 |
| [Inner Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/innerblur.html) | innerblur | Raster | targeted checks passed | directional_kernel_gaussian_mass_and_inner_alpha. strength · 444 · max frame MAE 1.38 |
| [Lens Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/lensblur2.html) | lensblur | Raster | targeted checks passed | shutter_direction_maxima_focus_and_strip_centers. centerPoint · 444 · max frame MAE 1.02 |
| [Linear Streaks](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/streaks-linear.html) | linearstreaks | Raster | targeted checks passed | directional_kernel_gaussian_mass_and_inner_alpha. strength · 444 · max frame MAE 1.15 |
| [Mask Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/maskblur.html) | maskblur | Backdrop | targeted checks passed | mask_channel_and_copy_background_sample_lower_layer_only. strength · 444 · max frame MAE 0.94 |
| [Mosaic](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/mosaic.html) | mosaic | Raster | targeted checks passed | edge_polarity_sharpness_threshold_and_mosaic_means. size · 444 · max frame MAE 1.66 |
| [Motion Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/motionblur4.html) | motionblur | Raster | targeted checks passed | motion_shutter_respects_layer_start_fps_and_enabled_tracks. tune · 444 · max frame MAE 0.92 |
| [Sharpen](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/sharpen.html) | sharpen | Raster | targeted checks passed | edge_polarity_sharpness_threshold_and_mosaic_means. strength · 444 · max frame MAE 1.38 |
| Smear (local) | smear | Raster | targeted checks passed | local_smear. angle · 444 · max frame MAE 0.99. Additional local fields include angle, length |
| [Spin Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/spinblur2.html) | spinblur | Raster | targeted checks passed | shutter_direction_maxima_focus_and_strip_centers. centerPoint · 444 · max frame MAE 0.90 |
| [Spin Streaks](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/streaks-spin.html) | spinstreaks | Raster | targeted checks passed | shutter_direction_maxima_focus_and_strip_centers. centerPoint · 444 · max frame MAE 0.96 |
| [Streak Strips](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/streakstrips.html) | streakstrips | Raster | targeted checks passed | shutter_direction_maxima_focus_and_strip_centers. amount · 444 · max frame MAE 1.93 |
| [Swirl Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/vortexblur.html) | vortexblur | Raster | targeted checks passed | shutter_direction_maxima_focus_and_strip_centers. centerPoint · 444 · max frame MAE 0.88 |
| True Motion Blur (local) | shutterblur | Raster | targeted checks passed | local_shutterblur. shutter · 444 · max frame MAE 0.86. Additional local fields include shutter, samples |
| [Unsharp Mask](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/unsharpmask.html) | unsharpmask | Raster | targeted checks passed | edge_polarity_sharpness_threshold_and_mosaic_means. strength · 444 · max frame MAE 1.05 |
| [Warp Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/warpblur.html) | warpblur | Raster | targeted checks passed | chromatic_shutters_separate_channels_and_warp_obeys_axis. parr · 444 · max frame MAE 0.94 |
| [Zoom Blur](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/zoomblur3.html) | radialblur | Raster | targeted checks passed | shutter_direction_maxima_focus_and_strip_centers. centerPoint · 444 · max frame MAE 0.93 |
| [Zoom Streaks](https://kuchingneko28.github.io/alight-motion-docs/effects/blur/streaks-zoom.html) | zoomstreaks | Raster | targeted checks passed | shutter_direction_maxima_focus_and_strip_centers. centerPoint · 444 · max frame MAE 0.92 |

## Color

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| Beat Flash (local) | beatflash | Raster | targeted checks passed | local_beatflash. strength · 444 · max frame MAE 1.22. Additional local fields include strength, color, decay, beats, offset, bpm |
| Beat Glow (local) | beatglow | Raster | targeted checks passed | local_beatglow. strength · 444 · max frame MAE 1.53. Additional local fields include strength, threshold, blur, color, decay, beats, offset, bpm |
| Beat Pulse (local) | beatpulse | Raster | targeted checks passed | local_beatpulse. strength · 444 · max frame MAE 1.62. Additional local fields include strength, decay, beats, offset, bpm |
| Beat RGB Split (local) | beatrgbsplit | Raster | targeted checks passed | local_beatrgbsplit. strength · 444 · max frame MAE 2.26. Additional local fields include strength, angle, decay, beats, offset, bpm |
| [Brightness / Contrast](https://kuchingneko28.github.io/alight-motion-docs/effects/color/brightness-contrast-2.html) | brightnesscontrast | Raster | targeted checks passed | color_curves_and_alpha_inversion. brightness · 444 · max frame MAE 1.27. 2/2 local preset checks. Additional local fields include style |
| Bump Map (local) | bumpmap | Raster | targeted checks passed | edge_polarity_sharpness_threshold_and_mosaic_means. angle · 444 · max frame MAE 1.04. Additional local fields include angle, height, ambient, shine, light |
| [Bump Map](https://kuchingneko28.github.io/alight-motion-docs/effects/color/bumpmap2.html) | bumpmap2 | Backdrop | targeted checks passed | surface_diffuse_and_background_height. imgNo · 444 · max frame MAE 1.08 |
| [Cartoon](https://kuchingneko28.github.io/alight-motion-docs/effects/color/cartoon.html) | cartoon | Raster | targeted checks passed | bloom_polarity_outer_light_and_cartoon_contour. strength · 444 · max frame MAE 1.45 |
| Color Adjust (local) | coloradjust | Raster | targeted checks passed | local_coloradjust. brightness · 444 · max frame MAE 1.30. Additional local fields include brightness, contrast, saturation, vibrance |
| [Color Balance](https://kuchingneko28.github.io/alight-motion-docs/effects/color/colorbalance.html) | colorbalance | Raster | targeted checks passed | hue_wheels_gamma_and_tonal_bands. crLow · 444 · max frame MAE 0.91 |
| [Color Temperature](https://kuchingneko28.github.io/alight-motion-docs/effects/color/colortemperature.html) | temperature | Raster | targeted checks passed | color_curves_and_alpha_inversion. temperature · 444 · max frame MAE 1.35 |
| [Color Tune](https://kuchingneko28.github.io/alight-motion-docs/effects/color/colortune2.html) | colorwheels | Raster | targeted checks passed | hue_wheels_gamma_and_tonal_bands. lift · 444 · max frame MAE 1.74 |
| [Colorize](https://kuchingneko28.github.io/alight-motion-docs/effects/color/colorize.html) | colorize | Raster | targeted checks passed | hue_wheels_gamma_and_tonal_bands. tint · 444 · max frame MAE 1.54 |
| [Dark Glow](https://kuchingneko28.github.io/alight-motion-docs/effects/color/darkglow.html) | darkglow | Raster | targeted checks passed | bloom_polarity_outer_light_and_cartoon_contour. strength · 444 · max frame MAE 1.25 |
| Deep Glow (local) | deepglow | Raster | targeted checks passed | local_deepglow. blur · 444 · max frame MAE 1.06. Additional local fields include blur, exposure, intensity, falloff, threshold, knee, opacity, original, outside, saturation, vibrance, hue, tint, tintAmount, limit, low, high, softness, style |
| Difference (local) | difference | Backdrop | targeted checks passed | local_difference. amount · 444 · max frame MAE 0.93. Additional local fields include amount |
| Drop Shadow (local) | dropshadow | Raster | targeted checks passed | local_dropshadow. color · 444 · max frame MAE 0.87. Additional local fields include color, opacity, blur, x, y, spread |
| Duotone (local) | duotone | Raster | targeted checks passed | local_duotone. contrast · 444 · max frame MAE 0.45. Additional local fields include contrast, amount, color1, color2 |
| [Exposure / Gamma](https://kuchingneko28.github.io/alight-motion-docs/effects/color/exposure.html) | exposure | Raster | targeted checks passed | gpu_matches_premultiplied_cpu_reference, exposure_decoded_mp4_pixels, exposure_png_pixels, remote_exposure_is_typed_persistent_and_visible, order_and_mattes. exposure · 444 · max frame MAE 1.47. 3/3 local preset checks |
| [Four-color Gradient](https://kuchingneko28.github.io/alight-motion-docs/effects/color/fourcolorgradient.html) | fourcolor | Raster | targeted checks passed | gradient_stops_spatial_anchors_and_spectrum. color1 · 444 · max frame MAE 0.93 |
| [Gradient Map](https://kuchingneko28.github.io/alight-motion-docs/effects/color/gradientmap.html) | gradientmap | Raster | targeted checks passed | channels_threshold_gradient_and_rgb_gamma. color1 · 444 · max frame MAE 1.52 |
| [Gradient Overlay](https://kuchingneko28.github.io/alight-motion-docs/effects/color/gradientoverlay2.html) | gradientoverlay | Raster | targeted checks passed | gradient_stops_spatial_anchors_and_spectrum. color1 · 444 · max frame MAE 1.33 |
| HSL (local) | hsl | Raster | targeted checks passed | local_hsl, hsl_range_shows_one_band_and_preserves_the_others. redHue · 444 · max frame MAE 1.13. Separate checks for range. Additional local fields include range, redHue, redSaturation, redLightness, orangeHue, orangeSaturation, orangeLightness, yellowHue, yellowSaturation, yellowLightness, greenHue, greenSaturation, greenLightness, cyanHue, cyanSaturation, cyanLightness, blueHue, blueSaturation, blueLightness, purpleHue, purpleSaturation, purpleLightness, magentaHue, magentaSaturation, magentaLightness, brightness, opacity, blend |
| [Highlights and Shadows](https://kuchingneko28.github.io/alight-motion-docs/effects/color/highlight-shadow.html) | highlightshadow | Raster | targeted checks passed | color_curves_and_alpha_inversion. highlights · 444 · max frame MAE 1.45 |
| [Hot Color](https://kuchingneko28.github.io/alight-motion-docs/effects/color/colorhot.html) | splittone | Raster | targeted checks passed | hue_wheels_gamma_and_tonal_bands. color · 444 · max frame MAE 1.51 |
| Hue & Saturation (local) | huesaturation | Raster | targeted checks passed | local_huesaturation. hue · 444 · max frame MAE 1.13. Additional local fields include hue, saturation, vibrance, lightness, style |
| [Hue Shift](https://kuchingneko28.github.io/alight-motion-docs/effects/color/hueshift.html) | hueshift | Raster | targeted checks passed | color_curves_and_alpha_inversion. hue · 444 · max frame MAE 1.19 |
| [Invert](https://kuchingneko28.github.io/alight-motion-docs/effects/color/invert.html) | invert | Raster | targeted checks passed | color_curves_and_alpha_inversion, order_and_mattes, animated_color_fill_round_trips_to_png_and_svg_without_changing_source. amount · 444 · max frame MAE 1.82. Additional local fields include amount, invert_alpha |
| Levels (local) | levels | Raster | targeted checks passed | local_levels. inBlack · 444 · max frame MAE 1.25. Additional local fields include inBlack, inWhite, gamma, outBlack, outWhite |
| [Light Glow](https://kuchingneko28.github.io/alight-motion-docs/effects/color/lightglow.html) | lightglow | Raster | targeted checks passed | bloom_polarity_outer_light_and_cartoon_contour. strength · 444 · max frame MAE 1.27 |
| [Long Shadow](https://kuchingneko28.github.io/alight-motion-docs/effects/color/longshadow2.html) | longshadow | Raster | targeted checks passed | projected_shadow_and_light_transport. size · 444 · max frame MAE 0.86 |
| [Palette Map](https://kuchingneko28.github.io/alight-motion-docs/effects/color/palette-map.html) | palettemap | Raster | targeted checks passed | palette_choices_and_hsv_components. palette · 444 · max frame MAE 1.16 |
| [Posterize](https://kuchingneko28.github.io/alight-motion-docs/effects/color/posterize.html) | posterize | Raster | targeted checks passed | channels_threshold_gradient_and_rgb_gamma. levels · 444 · max frame MAE 1.58. Additional local fields include style |
| [RGB Gamma](https://kuchingneko28.github.io/alight-motion-docs/effects/color/rgb-gamma.html) | rgbgamma | Raster | targeted checks passed | channels_threshold_gradient_and_rgb_gamma. redGamma · 444 · max frame MAE 1.58 |
| [RGB Mixer](https://kuchingneko28.github.io/alight-motion-docs/effects/color/rgb-mixer.html) | channelmixer | Raster | targeted checks passed | selective_color_channels_and_luminance. rmix · 444 · max frame MAE 1.60 |
| [RGB Split](https://kuchingneko28.github.io/alight-motion-docs/effects/color/rgbsep.html) | rgbsplit | Raster | targeted checks passed | selective_color_channels_and_luminance. strength · 444 · max frame MAE 2.49 |
| [Radial Shadow](https://kuchingneko28.github.io/alight-motion-docs/effects/color/radialshadow2.html) | radialshadow | Raster | targeted checks passed | projected_shadow_and_light_transport. light · 444 · max frame MAE 0.86 |
| [Rays](https://kuchingneko28.github.io/alight-motion-docs/effects/color/rays.html) | rays | Raster | targeted checks passed | projected_shadow_and_light_transport. centerPoint · 444 · max frame MAE 0.86 |
| [Replace Color](https://kuchingneko28.github.io/alight-motion-docs/effects/color/replacecolor.html) | replacecolor | Raster | targeted checks passed | selective_color_channels_and_luminance. oldcolor · 444 · max frame MAE 1.33 |
| Retro Dither (local) | retrodither | Raster | targeted checks passed | local_retrodither. pattern · 444 · max frame MAE 2.34. Additional local fields include palette, pattern, dither, pixel, alpha |
| [Saturation / Vibrance](https://kuchingneko28.github.io/alight-motion-docs/effects/color/vibrance-saturation.html) | saturationvibrance | Raster | targeted checks passed | channels_threshold_gradient_and_rgb_gamma. saturation · 444 · max frame MAE 1.95 |
| Sepia (local) | sepia | Raster | targeted checks passed | local_sepia. amount · 444 · max frame MAE 2.21. Additional local fields include amount |
| [Soft Glow](https://kuchingneko28.github.io/alight-motion-docs/effects/color/softglow.html) | softglow | Raster | targeted checks passed | bloom_polarity_outer_light_and_cartoon_contour. strength · 444 · max frame MAE 1.98 |
| [Solid Color](https://kuchingneko28.github.io/alight-motion-docs/effects/color/solidcolor.html) | solid | Raster | targeted checks passed | channels_threshold_gradient_and_rgb_gamma. color · 444 · max frame MAE 0.36 |
| [Spectral Map](https://kuchingneko28.github.io/alight-motion-docs/effects/color/spectralmap.html) | spectralmap | Raster | targeted checks passed | gradient_stops_spatial_anchors_and_spectrum. phase · 444 · max frame MAE 1.64 |
| [Spot Color](https://kuchingneko28.github.io/alight-motion-docs/effects/color/spotcolor2.html) | spotcolor | Raster | targeted checks passed | selective_color_channels_and_luminance. color · 444 · max frame MAE 1.27 |
| [Threshold](https://kuchingneko28.github.io/alight-motion-docs/effects/color/threshold.html) | threshold | Raster | targeted checks passed | channels_threshold_gradient_and_rgb_gamma. threshold · 444 · max frame MAE 0.30 |
| Tint (local) | tint | Raster | targeted checks passed | local_tint. amount · 444 · max frame MAE 1.88. Additional local fields include amount, shadowColor, highlightColor |
| Warm Glow (local) | warmglow | Raster | targeted checks passed | local_warmglow. blur · 444 · max frame MAE 0.97. Additional local fields include blur, mask, maskCenter, maskWidth, maskHeight, sides, feather |

## Distort

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| [360º Reorient Sphere](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/360-reorient-sphere.html) | reorient360 | Raster | targeted checks passed | sphere_yaw_wrap_and_poles, sphere_excludes_guard_pixels_at_half_pixel_bounds, sphere_yaw_stays_in_source_space_on_rotated_media, sphere_orientation_tracks_normalize_and_reopen. orient · 444 · max frame MAE 1.54. Additional local fields include yaw, pitch, roll |
| [360º Viewer](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/vr-player.html) | viewer360 | Raster | targeted checks passed | spherical_viewer_camera_landmarks, sphere_orientation_tracks_normalize_and_reopen. rotate · 444 · max frame MAE 0.63. Additional local fields include yaw, pitch, roll, fov, projection, eyeDistance, frame |
| Beat Glitch (local) | beatglitch | Raster | targeted checks passed | local_beatglitch. strength · 444 · max frame MAE 2.67. Additional local fields include strength, slices, decay, beats, offset, bpm |
| [Bend](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/bend.html) | bend | Raster | targeted checks passed | optics_bend. amount · 444 · max frame MAE 1.79 |
| Broken Glass (local) | brokenglass | Raster | targeted checks passed | local_brokenglass. progress · 444 · max frame MAE 2.73. Additional local fields include debris, progress, impact, pieces, force, spin, tilt, gravity, style, cracks, crackWidth, crackBright, edges, seed |
| [Circular Ripple](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/circularripple2.html) | circularripple | Raster | targeted checks passed | displaced_landmarks_and_tile_anchors. centerPoint · 444 · max frame MAE 0.98 |
| [Curl](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/curl.html) | curl | Raster | targeted checks passed | optics_curl. offset · 444 · max frame MAE 1.41. Additional local fields include edgeStyle |
| Datamosh (local) | datamosh | Raster | targeted checks passed | local_datamosh. intensity · 444 · max frame MAE 2.03. Additional local fields include start, end, intensity, block, decay, glitch, bloom |
| [Displacement Map](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/displacemap3.html) | displacementmap | Backdrop | targeted checks passed | optics_displacementmap. offset · 444 · max frame MAE 0.93. 1 disabled controls. Additional local fields include map, style |
| [Fractal Warp](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/fractalwarp4.html) | fractalwarp | Raster | targeted checks passed | optics_fractalwarp. strength · 444 · max frame MAE 2.09. Additional local fields include evolution, seed, screenSize |
| [Glass](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/glass2.html) | glass | Backdrop | targeted checks passed | optics_glass. fill · 444 · max frame MAE 1.01. 1 disabled controls. Additional local fields include blur, refraction, highlight, color, tint, light, style |
| Glitch (local) | glitch | Raster | targeted checks passed | local_glitch. intensity · 444 · max frame MAE 2.17. Additional local fields include intensity, blockHeight, seed |
| [Gradient Displacement](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/gradientdisplace.html) | gradientdisplace | Raster | targeted checks passed | edge_polarity_sharpness_threshold_and_mosaic_means. strength · 444 · max frame MAE 1.90 |
| [Hexagon Tile Rotate](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/hexrotate.html) | hexagontilerotate | Raster | targeted checks passed | hex_rotate_fixed_centers_and_local_quarter_turns. rotate · 444 · max frame MAE 3.18 |
| [Hexagon Tile Shift](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/hexshift.html) | hexagontileshift | Raster | targeted checks passed | hex_shift_seeded_translation_per_cell. strength · 444 · max frame MAE 3.07 |
| [Hexagon Tiling](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/hextile.html) | hexagontiling | Raster | targeted checks passed | hex_tiling_six_neighbors_seam_and_crop. texTwirl · 444 · max frame MAE 4.98 |
| [Inner Pinch/Bulge](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/pinchbulgeinside.html) | innerbulge | Raster | targeted checks passed | displaced_landmarks_and_tile_anchors. centerPoint · 444 · max frame MAE 0.89 |
| [Kaleidoscope](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/kaleidoscope.html) | kaleidoscope | Raster | targeted checks passed | symmetry_and_projected_corners. rcount · 444 · max frame MAE 1.39 |
| Liquid Glass (local) | liquidglass | Backdrop | targeted checks passed | local_liquidglass. blur · 444 · max frame MAE 0.89. Additional local fields include blur, refraction, frost, dispersion, angle, highlight, color, tint |
| [Mirror](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/mirror.html) | mirror | Raster | targeted checks passed | displaced_landmarks_and_tile_anchors. type · 444 · max frame MAE 1.60 |
| Noise Displace (local) | noisedisplace | Raster | targeted checks passed | local_noisedisplace. amount · 444 · max frame MAE 1.53. Additional local fields include amount, scale, speed |
| [Omino Glass](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/omino-glass.html) | ominoglass | Backdrop | targeted checks passed | optics_ominoglass. blend · 444 · max frame MAE 1.03. 1 disabled controls. Additional local fields include style |
| [Pinch/Bulge](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/pinchbulge2.html) | bulge | Raster | targeted checks passed | symmetry_and_projected_corners. centerPoint · 444 · max frame MAE 0.88 |
| [Pixelate](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/pixelate2.html) | pixelate | Raster | targeted checks passed | displaced_landmarks_and_tile_anchors. size · 444 · max frame MAE 0.93 |
| [Polar Coordinates](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/polar.html) | polar | Raster | targeted checks passed | polar_coordinates_map_angle_radius_and_compatibility. angle · 444 · max frame MAE 2.28. Additional local fields include amount, direction, middle |
| [Polar Displacement Map](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/displacemap-radial.html) | polardisplacement | Backdrop | targeted checks passed | optics_polardisplacement. angle · 444 · max frame MAE 0.90 |
| Puppet Pin (local) | puppet | Raster | targeted checks passed | local_puppet. move4 · 444 · max frame MAE 1.62. Additional local fields include pin1, move1, pin2, move2, pin3, move3, pin4, move4, falloff, density, expansion, sway, swayAmount, swaySpeed, swayDirection, swayAngle, swaySeed, swayPins, selectedPin |
| Ripple (local) | ripple | Raster | targeted checks passed | local_ripple. center · 444 · max frame MAE 2.98. Additional local fields include center, amplitude, wavelength, speed |
| [Squeeze](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/squeeze.html) | squeeze | Raster | targeted checks passed | symmetry_and_projected_corners. strength · 444 · max frame MAE 1.31 |
| [Stretch Segment](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/stretchsegment.html) | stretch | Raster | targeted checks passed | displaced_landmarks_and_tile_anchors. angle · 444 · max frame MAE 1.04 |
| [Swirl](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/swirl4.html) | twirl | Raster | targeted checks passed | symmetry_and_projected_corners. centerPoint · 444 · max frame MAE 0.87 |
| [Tile Rotate](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/tilerotate2.html) | tilerotate | Raster | targeted checks passed | displaced_landmarks_and_tile_anchors. rotation · 444 · max frame MAE 1.39 |
| [Tile Shift](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/tileshift2.html) | tileshift | Raster | targeted checks passed | displaced_landmarks_and_tile_anchors. strength · 444 · max frame MAE 2.07 |
| [Tiles](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/tile.html) | tiles | Raster | targeted checks passed | spatial_tile_wrap_alternation_and_stagger. zoom · 444 · max frame MAE 3.02. Additional local fields include sizing, sampleInset |
| [Turbulent Displace](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/turbulentdisplace3.html) | turbulentdisplace | Raster | targeted checks passed | particle_and_displacement_frames_are_reproducible, turbulent_raster_warps_premultiplied_layer_pixels, turbulence_distinguishes_all_six_axes_and_constrains_sampling, turbulent_outline_and_raster_respect_stack_order, turbulent_screen_space_and_strength_are_seekable. strength · 444 · max frame MAE 2.49. Additional local fields include style |
| VHS (local) | vhs | Raster | targeted checks passed | local_vhs. chroma · 444 · max frame MAE 3.57. Additional local fields include chroma, smear, scanlines, noise, tracking, wobble, saturation, headSwitch, seed |
| [VR Combined](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/vr-combined.html) | vrcombined | Raster | targeted checks passed | spherical_combined_flatten_and_frame_ratio, sphere_orientation_tracks_normalize_and_reopen. rotate · 444 · max frame MAE 1.94 |
| [Wave Warp](https://kuchingneko28.github.io/alight-motion-docs/effects/distort/wavewarp2.html) | wavewarp | Raster | targeted checks passed | displaced_landmarks_and_tile_anchors. phase · 444 · max frame MAE 1.89 |

## Drawing

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| ASCII (local) | ascii | Raster | targeted checks passed | ink_ascii. cell · 444 · max frame MAE 2.16. 7/7 local preset checks. Additional local fields include cell, charset, characters, colorMode, textColor, backgroundMode, background, contrast, brightness, invert, edges |
| [CMYK Halftone Dots](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/halftonecmyk.html) | cmykhalftone | Raster | targeted checks passed | ink_cmykhalftone. amount · 444 · max frame MAE 6.20. Additional local fields include style, alight |
| [Contour Gradient](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/contour-grad.html) | contourgradient | Raster | targeted checks passed | ink_contourgradient. color1 · 444 · max frame MAE 0.87. Additional local fields include spread |
| [Contour Lines](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/contour.html) | contourlines | Raster | targeted checks passed | ink_contourlines. fill · 444 · max frame MAE 1.10. Additional local fields include blur, spread |
| [Drawing Progress](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/drawing-progress.html) | drawingprogress | Stroke | targeted checks passed | timed_geometry_text_and_stroke_cases. start · 444 · max frame MAE 1.00. Additional local fields include style |
| [Edge Glow](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/edgeglow.html) | edgeglow | Raster | targeted checks passed | ink_edgeglow. threshold · 444 · max frame MAE 1.12. Additional local fields include blur, edges, own, mask, style, hardEdges |
| [Electric Edges](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/electricedges.html) | electricedges | Raster | targeted checks passed | ink_electricedges. blur · 444 · max frame MAE 0.88. Additional local fields include blur, contourStyle |
| Emboss (local) | emboss | Raster | targeted checks passed | edge_polarity_sharpness_threshold_and_mosaic_means. angle · 444 · max frame MAE 0.26. Additional local fields include angle, strength |
| [Find Edges](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/findedges.html) | edgedetect | Raster | targeted checks passed | edge_polarity_sharpness_threshold_and_mosaic_means. smoothing · 444 · max frame MAE 0.49 |
| [Glow](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/glow.html) | glow | Raster | targeted checks passed | ink_glow. radius · 444 · max frame MAE 0.87. Additional local fields include spread |
| [Glow Scan](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/glowscan.html) | glowscan | Raster | targeted checks passed | ink_glowscan. threshold · 444 · max frame MAE 1.05. Additional local fields include blur, position, width, softness, intensity, color, show, style |
| [Halftone Dots](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/halftonedots.html) | halftone | Raster | targeted checks passed | ink_halftone. amount · 444 · max frame MAE 4.82. Additional local fields include cell, style, colored, edgeStyle |
| [Halftone Lines](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/halftonelines.html) | halftonelines | Raster | targeted checks passed | ink_halftonelines. amount · 444 · max frame MAE 4.21. Additional local fields include style, edgeStyle |
| [Inner Glow](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/glow-inner.html) | innerglow | Raster | targeted checks passed | ink_innerglow. blur · 444 · max frame MAE 0.97. Additional local fields include intensity, blend, corners, style |
| Light Sweep (local) | lightsweep | Raster | targeted checks passed | ink_lightsweep. position · 444 · max frame MAE 0.56. Additional local fields include angle, width, softness, intensity, position |
| Outline (local) | outline | Raster | targeted checks passed | ink_outline. radius · 444 · max frame MAE 0.86. Additional local fields include radius, color, style |
| Pixel Tiles (local) | pixeltiles | Raster | targeted checks passed | ink_pixeltiles. pattern · 444 · max frame MAE 0.21. Additional local fields include pattern, tone, tile, detail, levels, brightness, contrast, foreground, background, original, transparent, offset, chaos, chaosAmount, seed, chaosSpeed, randomPattern, flip, scramble, alpha |
| [Roughen Edges](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/roughenedges.html) | roughenedges | Raster | targeted checks passed | ink_roughenedges. strength · 444 · max frame MAE 1.16. Additional local fields include blur |
| [Smooth Bevel](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/smoothbevel.html) | smoothbevel | Raster | targeted checks passed | ink_smoothbevel. blur · 444 · max frame MAE 1.02. Additional local fields include angle, depth, intensity, highlight, shadow, style |
| [Smooth Edges](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/smoothedges.html) | smoothedges | Raster | targeted checks passed | spatial_smooth_edges_coverage_preserves_ink. strength · 444 · max frame MAE 1.41 |
| [Stroke Color](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/stroke-color.html) | strokecolor | Stroke | targeted checks passed | timed_geometry_text_and_stroke_cases. color · 444 · max frame MAE 1.19 |
| [Stroke Taper](https://kuchingneko28.github.io/alight-motion-docs/effects/drawing/stroke-taper.html) | stroketaper | Stroke | targeted checks passed | path_stroketaper. start · 444 · max frame MAE 1.06. 1 disabled controls. Additional local fields include style |

## Key

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| Crop (local) | crop | Raster | targeted checks passed | local_crop. left · 444 · max frame MAE 1.08. Additional local fields include left, top, right, bottom, radius, feather |
| Difference Matte (local) | differencematte | Backdrop | targeted checks passed | local_differencematte. threshold · 444 · max frame MAE 0.88. Additional local fields include threshold, feather |

## Matte

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| [Advanced Chroma Key](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/chromakey-advanced.html) | advancedchromakey | Raster | targeted checks passed | matte_keys_protection_and_luma_transfer. c1threshold · 444 · max frame MAE 1.13 |
| [Chroma Key](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/chromakey.html) | chromakey | Raster | targeted checks passed | order_and_mattes. keyColor · 444 · max frame MAE 1.11 |
| [Key Spill Cleaner](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/spill-cleaner.html) | spillclean | Raster | targeted checks passed | matte_spill_uses_interior_and_fringe_uses_background. strength · 444 · max frame MAE 1.73 |
| [Luma Key](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/lumakey3.html) | lumakey | Raster | targeted checks passed | channels_threshold_gradient_and_rgb_gamma. lowThreshold · 444 · max frame MAE 1.14 |
| [Luma Stamper](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/lumastamper.html) | lumastamp | Raster | targeted checks passed | matte_keys_protection_and_luma_transfer. color · 444 · max frame MAE 1.47 |
| [Matte Choker](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/mattechoke2.html) | mattechoker | Raster | targeted checks passed | matte_coverage_punch_and_erosion. choke · 444 · max frame MAE 1.04 |
| [Matte Fringe](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/mattefringe.html) | fringeclean | Backdrop | targeted checks passed | matte_spill_uses_interior_and_fringe_uses_background. thickness · 444 · max frame MAE 0.94 |
| [Radial Wipe](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/radialwipe.html) | radialwipe | Raster | targeted checks passed | quadrant_checker_and_seeded_mask_thresholds. progress · 444 · max frame MAE 0.16 |
| [Solid Matte](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/solidmatte.html) | solidmatte | Raster | targeted checks passed | matte_coverage_punch_and_erosion. color · 444 · max frame MAE 0.89 |
| [Vignette](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/vignette.html) | vignette | Raster | targeted checks passed | matte_coverage_punch_and_erosion. scale · 444 · max frame MAE 1.25 |
| [Wipe](https://kuchingneko28.github.io/alight-motion-docs/effects/matte/wipe2.html) | wipe | Raster | targeted checks passed | channels_threshold_gradient_and_rgb_gamma. start · 444 · max frame MAE 1.07 |

## Move

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| Beat Rotate (local) | beatrotate | Transform | targeted checks passed | local_beatrotate. strength · 444 · max frame MAE 1.04. Additional local fields include strength, alternate, cover, decay, beats, offset, bpm |
| Beat Shake (local) | beatshake | Transform | targeted checks passed | local_beatshake. strength · 444 · max frame MAE 1.07. Additional local fields include strength, frequency, decay, beats, offset, bpm |
| Beat Zoom (local) | beatzoom | Transform | targeted checks passed | local_beatzoom. strength · 444 · max frame MAE 1.01. Additional local fields include strength, decay, beats, offset, bpm |
| Face Tracking (local) | facetrack | Transform | targeted checks passed | local_facetrack, tracking_mp4_preview_archive_and_disable. zoom · 444 · max frame MAE 1.57. Additional local fields include zoom, position, smoothing, target |
| Stabilizer (local) | stabilizer | Transform | targeted checks passed | local_stabilizer, tracking_mp4_preview_archive_and_disable. stabilization · 444 · max frame MAE 1.81. Additional local fields include stabilization |

## Opacity

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| [Blink](https://kuchingneko28.github.io/alight-motion-docs/effects/opacity/blink2.html) | blink | Opacity | targeted checks passed | timed_geometry_text_and_stroke_cases. freq · 444 · max frame MAE 0.93 |
| [Block Dissolve](https://kuchingneko28.github.io/alight-motion-docs/effects/opacity/checkerdissolve2.html) | blockdissolve | Raster | targeted checks passed | quadrant_checker_and_seeded_mask_thresholds. amount · 444 · max frame MAE 0.61 |
| [Dissolve](https://kuchingneko28.github.io/alight-motion-docs/effects/opacity/dissolve.html) | dissolve | Raster | targeted checks passed | quadrant_checker_and_seeded_mask_thresholds. amount · 444 · max frame MAE 2.71 |
| [Fade In/Out](https://kuchingneko28.github.io/alight-motion-docs/effects/opacity/fade.html) | fade | Opacity | targeted checks passed | box_blur_softens_edges_and_fade_changes_frame_alpha. fadeOut · 444 · max frame MAE 0.91. Additional local fields include style |
| [Feather](https://kuchingneko28.github.io/alight-motion-docs/effects/opacity/feather.html) | feather | Raster | targeted checks passed | directional_kernel_gaussian_mass_and_inner_alpha. strength · 444 · max frame MAE 1.45 |
| [Flicker](https://kuchingneko28.github.io/alight-motion-docs/effects/opacity/flicker2.html) | flicker | Opacity | targeted checks passed | sampled_oscillators_and_random_hold. freq · 444 · max frame MAE 0.88 |
| [Pulse Opacity](https://kuchingneko28.github.io/alight-motion-docs/effects/opacity/pulse_opacity2.html) | pulseopacity | Opacity | targeted checks passed | sampled_oscillators_and_random_hold. phase · 444 · max frame MAE 0.95 |

## Other

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| [Channel Remap (HSV)](https://kuchingneko28.github.io/alight-motion-docs/effects/other/channelmaphsv.html) | channelremaphsv | Raster | targeted checks passed | palette_choices_and_hsv_components. hue · 444 · max frame MAE 1.47 |
| [Channel Remap (RGB)](https://kuchingneko28.github.io/alight-motion-docs/effects/other/channelmap.html) | channelremap | Raster | targeted checks passed | color_curves_and_alpha_inversion, channels_threshold_gradient_and_rgb_gamma. red · 444 · max frame MAE 1.47 |
| [Copy Background](https://kuchingneko28.github.io/alight-motion-docs/effects/other/lift.html) | backdrop | Backdrop | targeted checks passed | mask_channel_and_copy_background_sample_lower_layer_only. fill · 444 · max frame MAE 0.91 |
| [Echo Keyframes](https://kuchingneko28.github.io/alight-motion-docs/effects/other/echo-keyframe.html) | echo | Instance | targeted checks passed | path_echo. seconds · 444 · max frame MAE 1.04. 1 disabled controls. Additional local fields include style |
| [Fill Behind](https://kuchingneko28.github.io/alight-motion-docs/effects/other/fillbehind.html) | fillbehind | Raster | targeted checks passed | magnifier_samples_and_fill_background_extent. strength · 444 · max frame MAE 1.10 |
| [Magnify Background](https://kuchingneko28.github.io/alight-motion-docs/effects/other/magnify-background.html) | magnifybackground | Backdrop | targeted checks passed | magnifier_samples_and_fill_background_extent. scale · 444 · max frame MAE 0.89 |
| [Parenting Helper](https://kuchingneko28.github.io/alight-motion-docs/effects/other/parenthelper.html) | parenthelper | Rig | targeted checks passed | scale_assist_and_parenting_helper_respect_attachment_and_independent_locks, parenting_helper_rolls_by_signed_parent_and_child_travel, parenting_helper_roll_preserves_pivot_through_seek_and_rebind. scaleMode · 444 · max frame MAE 1.61. Additional local fields include followPosition |
| [Time Quantization](https://kuchingneko28.github.io/alight-motion-docs/effects/other/timequant.html) | timequant | Temporal | targeted checks passed | stepped_clock_holds_local_pose_through_reopen. stepsPerSecond · 444 · max frame MAE 0.96 |

## Procedural

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| [Block Noise](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/blocknoise2.html) | blocknoise | Raster | targeted checks passed | pattern_pitch_punchout_and_noise_freeze. size · 444 · max frame MAE 2.24 |
| [Checker](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/checker2.html) | checker | Raster | targeted checks passed | quadrant_checker_and_seeded_mask_thresholds. position · 444 · max frame MAE 1.81 |
| [Clouds](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/clouds3.html) | clouds | Raster | targeted checks passed | clouds_semantics. parallax · 444 · max frame MAE 0.77. Additional local fields include contrast |
| [Contour Strips](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/contourstrips.html) | contourstrips | Raster | targeted checks passed | contourstrips_semantics. count · 444 · max frame MAE 2.23. Additional local fields include style, alight |
| [Dots](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/dots2.html) | dots | Raster | targeted checks passed | dots_semantics. zoom · 444 · max frame MAE 0.91 |
| [Energy Beam](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/energybeam.html) | energybeam | Raster | targeted checks passed | energybeam_semantics. from · 444 · max frame MAE 1.08. Additional local fields include width, wiggle, frequency, dim, style |
| Film Grain (local) | filmgrain | Raster | targeted checks passed | filmgrain_semantics. amount · 444 · max frame MAE 3.20. Additional local fields include amount, grainSize, speed |
| [Fractal Ridges](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/ridges2.html) | fractalridges | Raster | targeted checks passed | fractal_ridges_are_seeded_animated_and_alpha_safe. offset · 444 · max frame MAE 0.66. Additional local fields include alpha, style |
| [Grid](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/grid2.html) | grid | Raster | targeted checks passed | pattern_pitch_punchout_and_noise_freeze. position · 444 · max frame MAE 1.87 |
| [Grunge](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/grunge.html) | grunge | Raster | targeted checks passed | grunge_semantics. strength · 444 · max frame MAE 2.50. Additional local fields include grain, blotches, scale, burn, color, tint, seed |
| [Hexagon Array](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/hexarray.html) | hexgrid | Raster | targeted checks passed | hex_array_color_classes_and_partial_coverage. angle · 444 · max frame MAE 3.31 |
| [Iridescence](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/irridescence2.html) | iridescence | Raster | targeted checks passed | iridescence_semantics. scale · 444 · max frame MAE 1.69. Additional local fields include scale, evolution, shift, saturation, alpha, blend, seed |
| [Lens Flare](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/lensflare.html) | lensflare | Raster | targeted checks passed | lensflare_semantics. center · 444 · max frame MAE 1.42. Additional local fields include style, importProfile |
| [Lightning](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/lightning.html) | lightning | Raster | targeted checks passed | lightning_semantics. from · 444 · max frame MAE 1.61. Additional local fields include width, jag |
| [Noise](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/noise3.html) | noise | Raster | targeted checks passed | pattern_pitch_punchout_and_noise_freeze. amount · 444 · max frame MAE 6.37 |
| [Omino Diffusion+](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/omino-diffusion.html) | ominodiffusion | Raster | targeted checks passed | ominodiffusion_semantics. angle · 444 · max frame MAE 3.70 |
| Particles (local) | particles | Geometry | targeted checks passed | particle_and_displacement_frames_are_reproducible, particle_more_expands_and_collapses_extra_fields, ballistic_motion_color_and_perspective, burst_repeat_and_beat_division, prewarm_and_seek_preserve_birth_ids. rate · 444 · max frame MAE 1.50. 11/11 local preset checks. Separate checks for more. Additional local fields include kind, emitter, emission, rate, count, start, every, beats, bpm, lifetime, speed, direction, spread, gravity, wind, swirl, size, color, color2, tint, layer, depth, zSpeed, zSpread, perspective, more, emitterSize, position, prewarm, lifeVariation, speedVariation, drag, swirlSpeed, sizeVariation, endSize, orientation, randomRotation, spin, spinVariation, fadeIn, fadeOut, twinkle, colorMode, colorVariation, blend, seed |
| [Radial Rays](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/radial_rays.html) | radialrays | Raster | targeted checks passed | radialrays_semantics. center · 444 · max frame MAE 1.59. Additional local fields include alight |
| [Ribbon](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/ribbon.html) | ribbon | Raster | targeted checks passed | ribbon_semantics. amplitude · 444 · max frame MAE 2.07 |
| Scanlines (local) | scanlines | Raster | targeted checks passed | scanlines_semantics. spacing · 444 · max frame MAE 2.35. Additional local fields include spacing, darkness, roll_speed |
| [Simple Starfield](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/simplestars2.html) | simplestarfield | Raster | targeted checks passed | simplestarfield_semantics. position · 444 · max frame MAE 0.93. Additional local fields include style |
| [Star](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/star.html) | star | Raster | targeted checks passed | star_semantics. position · 444 · max frame MAE 1.08. Additional local fields include edgeStyle |
| [Starfield](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/starfield3.html) | starfield | Raster | targeted checks passed | starfield_semantics. offset · 444 · max frame MAE 1.31 |
| Static (local) | static | Raster | targeted checks passed | static_semantics. amount · 444 · max frame MAE 2.37. Additional local fields include amount, grain |
| [Stripes](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/stripes.html) | stripes | Raster | targeted checks passed | pattern_pitch_punchout_and_noise_freeze. amount · 444 · max frame MAE 3.71 |
| [Turbulence](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/turbulence2.html) | turbulence | Raster | targeted checks passed | turbulence_semantics. parallax · 444 · max frame MAE 0.70. Additional local fields include style, alight |
| [Volumetric Clouds](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/volumetric-clouds.html) | volumetricclouds | Raster | targeted checks passed | volumetricclouds_semantics. camera · 444 · max frame MAE 1.51 |
| [Voronoi Cells](https://kuchingneko28.github.io/alight-motion-docs/effects/procedural/voronoi2.html) | voronoicells | Raster | targeted checks passed | spatial_voronoi_nearest_site_and_bisectors. phase · 444 · max frame MAE 0.81 |

## Repeat

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| [Grid Repeat](https://kuchingneko28.github.io/alight-motion-docs/effects/repeat/repeat-grid.html) | gridrepeat | Instance | targeted checks passed | spatial_repeat_landmarks_and_seeded_radius. position · 444 · max frame MAE 0.98. Additional local fields include easing, copyDelay, randomPosition, randomRotation, randomScale, randomOpacity |
| [Linear Repeat](https://kuchingneko28.github.io/alight-motion-docs/effects/repeat/repeat-line.html) | linearrepeat | Instance | targeted checks passed | spatial_repeat_landmarks_and_seeded_radius. position · 444 · max frame MAE 0.97. Additional local fields include easing, copyDelay, randomPosition, randomRotation, randomScale, randomOpacity |
| [Radial Repeat](https://kuchingneko28.github.io/alight-motion-docs/effects/repeat/repeat-radial.html) | radialrepeat | Instance | targeted checks passed | spatial_repeat_landmarks_and_seeded_radius. radius · 444 · max frame MAE 1.61. Additional local fields include easing, copyDelay, randomPosition, randomRotation, randomScale, randomOpacity |
| [Repeat](https://kuchingneko28.github.io/alight-motion-docs/effects/repeat/repeat.html) | repeat | Instance | targeted checks passed | repeat_offsets_and_cumulative_opacity, path_repeat_count_limits, delayed_repeat_decodes_source_frames_independently, delayed_repeat_times_are_local_and_bounded. offset · 444 · max frame MAE 1.01 |
| [Repeat Along Path](https://kuchingneko28.github.io/alight-motion-docs/effects/repeat/repeat-path.html) | repeatalongpath | Instance | targeted checks passed | path_repeatalongpath, path_distance_and_tangents, path_repeat_count_limits. count · 444 · max frame MAE 1.32. 1 disabled controls. Additional local fields include easing, copyDelay, randomPosition, randomRotation, randomScale, randomOpacity, style |
| [Scatter Field](https://kuchingneko28.github.io/alight-motion-docs/effects/repeat/shapefield.html) | scatterfield | Instance | targeted checks passed | path_scatterfield, scatterfield_palette_stops_and_seeded_depth, path_scatterfield_blending. density · 444 · max frame MAE 0.95 |
| [Scatter Repeat](https://kuchingneko28.github.io/alight-motion-docs/effects/repeat/repeat-scatter.html) | scatterrepeat | Instance | targeted checks passed | spatial_repeat_landmarks_and_seeded_radius. radius · 444 · max frame MAE 1.24. Additional local fields include easing, copyDelay, randomPosition, randomRotation, randomScale, randomOpacity |
| Tile (local) | tile | Raster | targeted checks passed | local_tile. scale · 444 · max frame MAE 1.82. Additional local fields include scale, offset, mirror |
| Video Feedback (local) | videofeedback | Raster | targeted checks passed | local_videofeedback, local_videofeedback_transform_trails. copies · 444 · max frame MAE 1.18. Additional local fields include copies, zoom, rotation, offset, center, useLayerTransform, fade, hueShift, trails, delay, blend |

## Text

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| [Count Up/Down](https://kuchingneko28.github.io/alight-motion-docs/effects/text/counter.html) | countupdown | Text | targeted checks passed | timed_geometry_text_and_stroke_cases. offset · 444 · max frame MAE 0.93 |
| Font Weight (local) | fontweight | Text | targeted checks passed | local_fontweight. weight · 444 · max frame MAE 0.99. Additional local fields include weight |
| Text Along Path (local) | textpath | Text | targeted checks passed | local_textpath, circle_partial_mix_crosses_tangent_seam_without_flipping. baseline · 444 · max frame MAE 0.90. Additional local fields include shape, position, align, baseline, rotate, reverse, start, control1, control2, end, center, radius |
| Text Blips (local) | textblips | Text | targeted checks passed | local_textblips. speed · 420 · max frame MAE 3.84. 6/6 local preset checks. Separate checks for customSound, every, pause, pitch, seed, variation, voice, volume. Additional local fields include voice, customSound, volume, pitch, variation, speed, every, pause, delay, reveal, seed |
| [Text Progress](https://kuchingneko28.github.io/alight-motion-docs/effects/text/textprogress.html) | textprogress | Text | targeted checks passed | timed_geometry_text_and_stroke_cases. start · 444 · max frame MAE 1.01 |
| [Text Randomizer](https://kuchingneko28.github.io/alight-motion-docs/effects/text/textrand.html) | textrandomizer | Text | targeted checks passed | timed_geometry_text_and_stroke_cases. amount · 444 · max frame MAE 0.97 |
| Text Shake (local) | textshake | Text | targeted checks passed | glyph_textshake, word_transform_survives_soft_wrap_and_resets_on_newline. amount · 444 · max frame MAE 1.11. 8/8 local preset checks. Additional local fields include style, amount, speed, cycles, spread, rotation, tilt, letters, every, unit, start, end, seed |
| [Text Spacing](https://kuchingneko28.github.io/alight-motion-docs/effects/text/text-spacing.html) | textspacing | Text | targeted checks passed | line_spacing_scales_font_metrics, spacing_changes_glyph_ink_bounds, word_spacing_only_moves_following_word. letterspacing · 444 · max frame MAE 1.07 |
| [Text Transform](https://kuchingneko28.github.io/alight-motion-docs/effects/text/text-transform.html) | texttransform | Text | targeted checks passed | glyph_texttransform, texttransform_range_and_curves, word_transform_survives_soft_wrap_and_resets_on_newline. position · 444 · max frame MAE 1.10. 3/3 local preset checks. 2 disabled controls. Additional local fields include version, tint, smoothness, style |
| [Timecode](https://kuchingneko28.github.io/alight-motion-docs/effects/text/timecode.html) | timecode | Text | targeted checks passed | timed_geometry_text_and_stroke_cases. frames · 444 · max frame MAE 1.05 |

## Transform

| Effect | Local key | Stage | Status | Evidence or missing implementation |
| --- | --- | --- | --- | --- |
| [Auto-Shake](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/shake2.html) | autoshake | Transform | targeted checks passed | seeded_motion_has_independent_axes_hold_and_continuity. mag · 444 · max frame MAE 1.07. Additional local fields include pattern |
| [Grow Parts](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/grow-parts.html) | growparts | Geometry | targeted checks passed | path_growparts. progress · 444 · max frame MAE 0.91 |
| [Morph Path](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/morph-path.html) | morphpath | Geometry | targeted checks passed | path_morphpath. progress · 444 · max frame MAE 1.01 |
| [Move Along Path](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/move-along-path3.html) | movealongpath | Transform | targeted checks passed | path_movealongpath, path_distance_and_tangents. progress · 444 · max frame MAE 0.89. 1 disabled controls. Additional local fields include legacyCoordinates, style |
| [Offset](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/offset.html) | offset | Raster | targeted checks passed | local_wrapping_seams_masks_and_axis_projection. offset · 444 · max frame MAE 1.09 |
| [Oscillate](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/oscillate3.html) | oscillate | Transform | targeted checks passed | sampled_oscillators_and_random_hold. phase · 444 · max frame MAE 0.99 |
| [Pulse Size](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/pulsate2.html) | pulsesize | Transform | targeted checks passed | sampled_oscillators_and_random_hold. phase · 444 · max frame MAE 0.99 |
| [Random Displacement](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/randomdisplace.html) | randomdisplace | Transform | targeted checks passed | seeded_motion_has_independent_axes_hold_and_continuity. mag · 444 · max frame MAE 0.97. Additional local fields include speed |
| [Random Jitter](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/jitter.html) | randomjitter | Transform | targeted checks passed | seeded_motion_has_independent_axes_hold_and_continuity. angle · 444 · max frame MAE 1.09 |
| [Raster Transform](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/transform.html) | rastertransform | Raster | targeted checks passed | spatial_transform_inverse_mask_and_fill. angle · 444 · max frame MAE 1.74. 1 disabled controls. Additional local fields include style |
| [Scale Assist](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/scaleassist.html) | scaleassist | Rig | targeted checks passed | png_frame_preserves_transparency_and_animated_scale, scale_assist_and_parenting_helper_respect_attachment_and_independent_locks. scale · 444 · max frame MAE 0.98 |
| [Shake Parts](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/shake-parts.html) | shakeparts | Geometry | targeted checks passed | path_shakeparts. magnitude · 444 · max frame MAE 0.96 |
| [Spin](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/spin.html) | spin | Transform | targeted checks passed | timed_geometry_text_and_stroke_cases. rpm · 444 · max frame MAE 1.02 |
| [Stretch Axis](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/stretch2.html) | stretchaxis | Raster | targeted checks passed | local_wrapping_seams_masks_and_axis_projection. scale · 444 · max frame MAE 1.20 |
| [Swing](https://kuchingneko28.github.io/alight-motion-docs/effects/transform/swing2.html) | swing | Transform | targeted checks passed | sampled_oscillators_and_random_hold. phase · 444 · max frame MAE 1.04 |

## Additional XML definitions

Reference files remain private. Suggested legacy aliases require review before activation.

| Reference file | ID | Kind | Possible local target |
| --- | --- | --- | --- |
| blend-color-burn.xml | com.alightcreative.blend.colorburn | blend | — |
| blend-color-dodge.xml | com.alightcreative.blend.colordodge | blend | — |
| blend-color-multiply.xml | com.alightcreative.blend.colormultiply | blend | — |
| blend-color.xml | com.alightcreative.blend.color | blend | — |
| blend-darken.xml | com.alightcreative.blend.darken | blend | — |
| blend-darker-color.xml | com.alightcreative.blend.darkercolor | blend | — |
| blend-diff.xml | com.alightcreative.blend.diff | blend | — |
| blend-divide.xml | com.alightcreative.blend.divide | blend | — |
| blend-exclusion.xml | com.alightcreative.blend.exclusion | blend | — |
| blend-hard-light.xml | com.alightcreative.blend.hardlight | blend | — |
| blend-hue.xml | com.alightcreative.blend.hue | blend | — |
| blend-lighten.xml | com.alightcreative.blend.lighten | blend | — |
| blend-lighter-color.xml | com.alightcreative.blend.lightercolor | blend | — |
| blend-linear-burn.xml | com.alightcreative.blend.linearburn | blend | — |
| blend-linear-dodge.xml | com.alightcreative.blend.lineardodge | blend | — |
| blend-linear-light.xml | com.alightcreative.blend.linearlight | blend | — |
| blend-luminance.xml | com.alightcreative.blend.luminance | blend | — |
| blend-overlay.xml | com.alightcreative.blend.overlay | blend | — |
| blend-pin-light.xml | com.alightcreative.blend.pinlight | blend | — |
| blend-saturation.xml | com.alightcreative.blend.saturation | blend | — |
| blend-soft-light.xml | com.alightcreative.blend.softlight | blend | — |
| blend-soft-overlay.xml | com.alightcreative.blend.softoverlay | blend | — |
| blend-subtract.xml | com.alightcreative.blend.subtract | blend | — |
| blend-vivid-light.xml | com.alightcreative.blend.vividlight | blend | — |
| blink.xml | com.alightcreative.effects.blink | deprecated | blink |
| blocknoise.xml | com.alightcreative.effects.blocknoise | deprecated | blocknoise |
| boxblur.xml | com.alightcreative.effects.boxblur | deprecated | boxblur |
| boxblur2.xml | com.alightcreative.effects.boxblur2 | deprecated | boxblur |
| brightness-contrast.xml | com.alightcreative.effects.brightcont | deprecated | brightnesscontrast |
| bumpmap.xml | com.alightcreative.effects.bumpmap | deprecated | bumpmap2 |
| checker.xml | com.alightcreative.effects.checker | deprecated | checker |
| checkerdissolve.xml | com.alightcreative.effects.checkerdissolve | deprecated | blockdissolve |
| circularripple.xml | com.alightcreative.effects.circularripple | deprecated | circularripple |
| clouds.xml | com.alightcreative.effects.clouds | deprecated | clouds |
| clouds2.xml | com.alightcreative.effects.clouds2 | deprecated | clouds |
| coloradj.xml | com.alightcreative.effects.coloradj | deprecated | coloradjust |
| colorhot2.xml | com.alightcreative.effects.colorhot2 | deprecated | splittone |
| colortint.xml | com.alightcreative.effects.colortint | deprecated | colorize |
| colortune.xml | com.alightcreative.effects.colortune | deprecated | colorwheels |
| cube.xml | com.alightcreative.effects.cube | deprecated | box |
| difference-matte.xml | com.alightcreative.effects.differencematte | deprecated | differencematte |
| difference.xml | com.alightcreative.effects.diff | internal | difference |
| displacemap.xml | com.alightcreative.effects.displacemap | deprecated | displacementmap |
| displacemap2.xml | com.alightcreative.effects.displacemap2 | deprecated | displacementmap |
| dots.xml | com.alightcreative.effects.dots | deprecated | dots |
| facemotion.xml | com.alightcreative.effects.facemotion | deprecated | — |
| fastboxblur.xml | com.alightcreative.effects.fastboxblur | deprecated | boxblur |
| findedges-edgeglow.xml | com.alightcreative.effects.findedges-edgeglow | internal | edgedetect |
| flicker.xml | com.alightcreative.effects.flicker | deprecated | flicker |
| flip.xml | com.alightcreative.effects.flip | deprecated | flip |
| flip2.xml | com.alightcreative.effects.flip2 | deprecated | flip |
| fractalwarp.xml | com.alightcreative.effects.fractalwarp | deprecated | fractalwarp |
| fractalwarp2.xml | com.alightcreative.effects.fractalwarp2 | deprecated | fractalwarp |
| fractalwarp3.xml | com.alightcreative.effects.fractalwarp3 | deprecated | fractalwarp |
| glass.xml | com.alightcreative.effect.glass | deprecated | glass |
| gradientoverlay.xml | com.alightcreative.gradientoverlay | deprecated | gradientoverlay |
| grid.xml | com.alightcreative.effects.grid | deprecated | grid |
| internal-border-center.xml | com.alightcreative.internal.border-center | internal | — |
| internal-border-inside.xml | com.alightcreative.internal.border-inside | internal | — |
| internal-border-outside.xml | com.alightcreative.internal.border-outside | internal | — |
| internal-border-three.xml | com.alightcreative.internal.border-three | internal | — |
| internal-border-two.xml | com.alightcreative.internal.border-two | internal | — |
| internal-border.xml | com.alightcreative.internal.border | internal | — |
| internal-shadow.xml | com.alightcreative.internal.shadow | internal | — |
| irridescence.xml | com.alightcreative.effects.irridescence | deprecated | iridescence |
| layernormtest.xml | com.alightcreative.effects.layernormtest | deprecated | — |
| lensblur.xml | com.alightcreative.effects.lensblur | deprecated | lensblur |
| longshadow.xml | com.alightcreative.effects.longshadow | deprecated | longshadow |
| lumakey.xml | com.alightcreative.effects.lumakey | deprecated | lumakey |
| lumakey2.xml | com.alightcreative.effects.lumakey2 | deprecated | lumakey |
| mattechoke.xml | com.alightcreative.mattechoke | deprecated | mattechoker |
| motionblur.xml | com.alightcreative.effects.motionblur | deprecated | motionblur |
| motionblur2.xml | com.alightcreative.effects.motionblur2 | deprecated | motionblur |
| motionblur3.xml | com.alightcreative.effects.motionblur3 | deprecated | motionblur |
| move-along-path.xml | com.alightcreative.effect.movealongpath | deprecated | movealongpath |
| move-along-path2.xml | com.alightcreative.effect.movealongpath2 | deprecated | movealongpath |
| noise.xml | com.alightcreative.effects.noise | deprecated | noise |
| noise2.xml | com.alightcreative.effects.noise2 | deprecated | noise |
| oscillate.xml | com.alightcreative.effects.oscillate | deprecated | oscillate |
| oscillate2.xml | com.alightcreative.effects.oscillate2 | deprecated | oscillate |
| outline-bad.xml | com.alightcreative.effects.outlinebad | deprecated | outline |
| outline-basic.xml | com.alightcreative.effects.outlinebasic | deprecated | outline |
| outline.xml | com.alightcreative.effects.outline | deprecated | outline |
| perlindisplace.xml | com.alightcreative.effects.perlindisplace | deprecated | autoshake |
| pinchbulge.xml | com.alightcreative.effects.pinchbulge | deprecated | bulge |
| pixelate.xml | com.alightcreative.effects.pixelate | deprecated | pixelate |
| pulsate.xml | com.alightcreative.effects.pulsate | deprecated | pulsesize |
| pulse-opacity.xml | com.alightcreative.effects.pulseopacity | deprecated | pulseopacity |
| radialshadow.xml | com.alightcreative.effects.radialshadow | deprecated | radialshadow |
| ridges.xml | com.alightcreative.effects.ridges | deprecated | fractalridges |
| s3d-heart.xml | com.alightcreative.effects.heart | deprecated | heart |
| s3d-triprism.xml | com.alightcreative.effects.triprism | deprecated | starprism |
| shadow.xml | com.alightcreative.effects.shadow | deprecated | dropshadow |
| shake.xml | com.alightcreative.effects.shake | deprecated | autoshake |
| simplestars.xml | com.alightcreative.effects.simplestars | deprecated | simplestarfield |
| spherize.xml | com.alightcreative.effects.spherize | deprecated | spherize |
| spinblur.xml | com.alightcreative.effects.spinblur | deprecated | spinblur |
| spotcolor.xml | com.alightcreative.spotcolor | deprecated | spotcolor |
| starfield.xml | com.alightcreative.effects.starfield | deprecated | starfield |
| starfield2.xml | com.alightcreative.effects.starfield2 | deprecated | starfield |
| stretch.xml | com.alightcreative.effects.stretch | deprecated | stretchaxis |
| swing.xml | com.alightcreative.effects.swing | deprecated | swing |
| swirl.xml | com.alightcreative.effects.swirl | deprecated | twirl |
| swirl2.xml | com.alightcreative.effects.swirl2 | deprecated | twirl |
| swirl3.xml | com.alightcreative.effects.swirl3 | deprecated | twirl |
| test.xml | com.alightcreative.effects.test | deprecated | — |
| test2.xml | com.alightcreative.effects.test2 | deprecated | — |
| test3.xml | com.alightcreative.effects.test3 | deprecated | — |
| testblur.xml | com.alightcreative.effects.testblur | deprecated | — |
| tilerotate.xml | com.alightcreative.effects.tilerotate | deprecated | tilerotate |
| tileshift.xml | com.alightcreative.effects.tileshift | deprecated | tileshift |
| turbulence.xml | com.alightcreative.effects.turbulence | deprecated | turbulence |
| turbulentdisplace.xml | com.alightcreative.effects.turbulentdisplace | deprecated | turbulentdisplace |
| turbulentdisplace2.xml | com.alightcreative.effects.turbulentdisplace2 | deprecated | turbulentdisplace |
| voronoi.xml | com.alightcreative.effects.voronoi | deprecated | voronoicells |
| wavewarp.xml | com.alightcreative.effects.wavewarp | deprecated | wavewarp |
| wipe.xml | com.alightcreative.effects.wipe | deprecated | wipe |
| zoomblur.xml | com.alightcreative.effects.zoomblur | deprecated | radialblur |
| zoomblur2.xml | com.alightcreative.effects.zoomblur2 | deprecated | radialblur |
