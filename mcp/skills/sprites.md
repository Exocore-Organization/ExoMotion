# Native 2D Sprite Animator

The sprite compiler creates a real embedded GIF media layer from **source pixels**. Do not generate an unrelated imitation of a supplied character. Open the desired atlas or still image, then choose the exact frames in visual playback order.

## Editor

1. Insert a sheet from Media or an installed Template Pack. Select the still layer.
2. Open **Image Studio → Sprite Animator · select frames**. Mobile opens a full-screen Sprite Picker with Poses, Sheet and Options pages and fixed sequence/output controls. Auto Detect suggests pixel rectangles; tap an outline or a paginated pose thumbnail. Detection never creates timeline layers. For a known uniform atlas, enable Keep grid cell anchors, set rows and columns, and Detect / Refresh to select only nonempty cells while preserving their original shared origin.
3. Irregular alpha sheets use connected-component grouping with a configurable join gap, minimum pixel count and minimum crop side. Opaque sheets use an explicit or inferred background key, with the actual tolerance reported. Labels, decorative borders, disconnected features and complex backgrounds can confuse suggestions. Review them; adjust key tolerance or use Refine boxes to merge, split, remove or replace a selected candidate with exact X/Y/W/H. Grid cells and Manual crop remain available. The selection order is playback order.
4. Tap a selected thumbnail and use Earlier/Later or Remove frame to refine. Repeat any frame to create a hold. Preview the selection.
5. Preserve source alpha, or pick the sheet's exact background color and set a small tolerance. GIF supports binary alpha, so do not use this compiler for semitransparent painterly animations. Use appropriate source art.
6. Choose 1–60 FPS and nearest-neighbor scale 1–8×. The compiler bottom-center aligns different rectangle sizes on a common transparent canvas. For more precise anchor control, use uniformly sized cells prepared with an intentional shared sprite origin.
7. Add pose creates one real still WebP media layer. Keep selecting is enabled by default, retaining the selected hidden source sheet, candidate page and ordered sequence for more pose insertions. Open pose jumps to the last inserted pose; turn off Keep selecting to exit after insertion. Create looping GIF layer compiles the ordered frames, including deliberate repeats. The original sheet remains editable and hidden by default.
8. Adjust its ordinary layer Speed, position, scale, duration and transforms. Select a GIF layer and use **Animation Playback → Loop / Play once** in Layer Actions or Speed. Loop repeats for the layer duration; Play once holds the final pose until the layer ends, useful for single attacks or reactions. Source bytes, timing and other layers stay intact. A switch applies to native preview and export. Keep a running sprite's anchor stationary while independently moving background and ground. Use character rig tools for manual joint-driven battle choreography; sheet frames themselves are not automatically rigged.

## MCP

Resolve the existing project ID before edits. Stage a verified installed pack atlas using `template_asset_download` with `stage_media:true`, then use `media_layer_add`, or use `media_layer_add` for user-provided images. Inspect the actual image and map each chosen frame to source-pixel [x,y,width,height]. The following fixture assumes two 32×32 frames at x=0 and x=32. Use real atlas dimensions and source positions in actual work.

```json
{"name":"sprite_sheet_inspect","arguments":{"project_id":"$PROJECT","layer_id":"$A"}}
{"name":"sprite_sheet_detect","arguments":{"project_id":"$PROJECT","layer_id":"$A","grid":[3,3],"color_key":[92,172,227],"tolerance":12}}
{"name":"sprite_pose_add","arguments":{"project_id":"$PROJECT","layer_id":"$A","rect":[0,0,32,32],"hide_sheet":false,"validate_only":true}}
{"name":"sprite_animation_create","arguments":{"project_id":"$PROJECT","layer_id":"$A","frames":[[0,0,32,32],[32,0,32,32]],"fps":12,"scale":2,"validate_only":true}}
{"name":"sprite_animation_create","arguments":{"project_id":"$PROJECT","layer_id":"$A","frames":[[0,0,32,32],[32,0,32,32]],"fps":12,"scale":2,"hide_sheet":true,"name":"Run cycle"}}
```

The tool returns actual GIF byte count, dimensions, frame count, cycle period and layer ID after commit. `validate_only` compiles in memory but leaves the timeline unchanged. Up to 256 frames, max output side 1024 px, cumulative 16 megapixels, and the existing 20 MiB embedded media limit protect low-memory devices. GIF delays are quantized to centiseconds with cumulative rounding to avoid unnecessary timing drift. Keep alpha-compatible pixel art and check the actual frame previews, save/reopen and temporary export, including the wrap point.

The optional `playback` field on `sprite_animation_create` accepts `loop` (default) or `once`. To change an already inserted GIF, first inspect its returned layer ID using `sprite_playback_get`, then call `sprite_playback_set` with `playback: "once"` or `"loop"`. To inspect the intended operation first, pass `validate_only:true`. Trim the GIF layer to remove it after the final pose if another action should take over.

For faster or slower movement, use the generated layer's ordinary speed and timing controls. For new actions, reselect from the preserved source sheet and create another clip. For user-selected template art and sounds, use the exact verified local pack; no external assets are needed. Review the rights of imported assets before publishing the result.
