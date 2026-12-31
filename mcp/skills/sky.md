# Sky Replacement and 3D Environment

The shared offline library has 42 procedural sky presets across 14 categories. Use stable preset IDs rather than a display name. Presets are original rendered sky fields, not copied photo assets or paid downloads.

1. Resolve the correct existing project ID and layer ID; never create a project just to edit its sky.
2. Call `sky_presets_list` (optional category filter).
3. For a photo or video layer, call `sky_replacement_get`, then `sky_replacement_set` with project ID, layer ID and preset, sensitivity 0–1 and strength 0–1. `validate_only:true` validates configuration without mutation. Automatic detection is a top-connected, conservative color/texture matte, not semantic recognition. Interior photos and ambiguous areas may correctly remain unchanged. A video uses motion/cut-aware temporal analysis; verify multiple frames including boundaries and moving occluders. Original media/audio/timing remain unchanged.
4. Inspect `project_preview` at before/after frames; never claim a successful visible replacement if pixels do not change or foreground damage is visible. Lower sensitivity for false positives. Set `enabled:false` to restore original. Save and reopen/edit the original configuration.
5. For a native 3D scene, use `scene3d_edit` with `actions:[{"op":"sky","settings":{"preset":"supreme-cumulus","rotation":0,"ambient":0.22}}]` and the active scene revision. Clear with `settings:null`. A panoramic background is evaluated relative to the scene camera; it is not a flat image layer. Verify the renderer is supported and inspect camera changes.

Human editing: select an image/video, open Layer Actions and use the second page (swipe or arrows), then Sky Replacement. The native picker groups skies by category; swipe or tap arrows on mobile, use the dropdown/arrows on desktop. Tap a preset to apply it immediately; sensitivity and blend have an Apply adjustments action. Browsing categories does not change the layer. 3D Studio has its own Sky control using the shared library.

## Deep analysis and brush corrections

Set `analysis:"deep"` for slower multiscale sky/edge refinement; `analysis:"fast"` uses the coarse mode. Deep is the default for newly configured media; older projects retain their chosen mode. If sky gaps remain, use `sky_mask_refine` with:

- `mode:"add_sky"` to include missed sky or `mode:"restore"` to preserve original foreground.
- `diameter` in 0.001–0.5, relative to the shorter source edge; `hardness` 0–1 and normalized `points`.
- Video: inclusive clip-local `start_frame` and `end_frame`, or explicitly authorized `whole_clip:true` only for a consistent shot. Do not assume a static brush automatically tracks moving content. Verify before/after and neighboring frames or cuts.
- Use action append, replace or clear. `validate_only:true` does not commit.

Brush edits are stored in source-space coordinates, not zoomed screen coordinates, and remain editable. Inspect pixels when changing preset or analysis mode. Never claim flawless sky segmentation in arbitrary media.


For visual continuity after replacement, set `sky_replacement_set(lighting:0.65)` (strength 0–1). This is bounded foreground color/exposure matching, not physical relighting. Zero preserves original foreground colors. New media defaults to 0.65, legacy projects keep zero. Inspect actual frame colors and neighboring scenes; no convincing sky means no automatic grade.

The preset catalog now reports each `lighting_condition`. A nighttime/eclipsed sky uses a stronger highlight roll-off than daylight or sunset, driven by measured sky luminance difference. This retains readable dark texture while reducing the original direct-sun look. Scene lighting 0 restores the foreground RGB; use approximately 65% as a starting point and review. Native 3D ambient match uses a condition-aware highlight response as well, with ambient 0 preserving original material colors. Neither is physically accurate shadow reconstruction.

## MCP example
Choose an actual sky preset from the returned list and replace the placeholders with IDs from the selected project and its image/video layer.

```json
{"name":"sky_presets_list","arguments":{}}
{"name":"sky_replacement_set","arguments":{"project_id":"$PROJECT","layer_id":"$A","preset":"supreme-cumulus","analysis":"deep","lighting":0.65}}
{"name":"sky_replacement_get","arguments":{"project_id":"$PROJECT","layer_id":"$A"}}
```
