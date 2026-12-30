# Native 3D Studio

Use this guide to create editable meshes and animate individual parts and the camera. For a flat layer tilted in perspective, read `rotation_3d`. For sound, read `media` and check `media_list` first.

## Start a scene

1. Read `editor_get`. Confirm the active project and its frame rate. Use `project_create` for new work. Save a copy with `project_duplicate` before experimenting on a user's project.
2. Call `scene3d_list` with `project_id`. Pass the latest returned `revision` on edits. Re-read if another editor changes the document.
3. Choose a starting point. Use `scene3d_create` with `seed` set to `cube`, `character` or `actions`. With `actions`, start with text, an extrusion, a mesh, a cube or a character. Use `model_import` to start from a file. All return the new `layer_id`. Set an explicit `start_frame` and exclusive `end_frame` inside the project.
4. Use `scene3d_get` with project and layer IDs. Each row has a zero-based `part`, a group owner, a transform parent, a local pose and a world pivot. Include `part` for its keys and source bounds. Include `frame` to sample the animation without seeking the UI. Re-read indices after every group, split, append or delete.
5. Submit one ordered `scene3d_edit` with up to 128 actions and 128 KiB of action JSON. Use `validate_only:true` for a disposable trial. To commit, send the same actions without that flag and with the same revision. A failed action discards the whole batch. Success includes `committed:true`. Do not retry a timed-out write blindly. Inspect the revision and scene first.

## Build native worlds, houses, characters and props

Use `scene3d_build` for real low-poly, individually editable starter geometry. Presets: `house` (pitched roof, separate windows/trim and hinged door), `person` (rounded limbs, face and rigid parent-joints), `courtyard` (house, garden, walkway, road and props), `park` (two trees, fountain, bench and lamp), `tree`, `bench`, `lamp` and `crate`. Set a distinctive asset_name and palette, then append or create another scene. Each asset has a group with named child mesh parts and a root transform. The optional palette keys primary, secondary, accent and skin accept RGB byte triples; individual objects can be recolored later. Position XYZ is -1..1 and uniform scale is 0.05..2. Build geometry is normalized to native project archive bounds. Use `layer_id` to append an asset to the existing scene, or omit it to create a native 3D layer. For new layers, set timing explicitly. Do **not** start a new project when continuing an existing one.

```json
  {"name":"scene3d_build","arguments":{"project_id":"$PROJECT","revision":"$REV","preset":"courtyard","name":"Residential street","asset_name":"Warm neighborhood","palette":{"primary":[217,201,170],"accent":[143,83,61]},"start_frame":0,"end_frame":48}}
  {"name":"scene3d_build","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","revision":"$REV","preset":"person","asset_name":"New traveler","palette":{"secondary":[39,105,120],"skin":[194,143,107]},"position":[0.11,0.20,0.24],"scale":0.36,"validate_only":true}}
```

For a trial, use validate_only:true, inspect the result and then send the same request with the latest revision and validate_only:false to commit. Use scene3d_get, choose the returned group and part names, and key actual rigid joints or camera (do not guess indices). Use an original story and vary locations, architecture, objects, body colors and camera angles. These are starter meshes with RGB surfaces, not photorealistic PBR, weighted bones, physics or an infinite open world.

For arbitrary geometry, make your own indexed triangle mesh or extruded outline using the existing mesh/extrude actions; split different materials into distinct named parts, keep vertices in ±0.45 for archive compatibility, and arrange parts using transform/parent/group. Import custom models when appropriate. Preview a real frame and orbit the native camera for a second angle; do not substitute a rendered flat image. Save a reusable group using model_library_save, or story_asset_save under a stable private character/location ID for future stories. Use story_asset_open in a new project and inspect its independent copy. Read skill_read story_assets for originals, thumbnails and anime media plates.

## Import a GLB or a multi-file model

Call `import_capabilities_get` for current limits. Use `media_upload` for each original file. Name the file with its real extension and preserve the exact case. Send the decoded file size and first block at offset 0. Encode each block separately in base64. Continue with just upload_id, next_offset as offset, and data_base64. Blocks are at most 393216 decoded bytes.

Use `model/gltf-binary` for GLB, `model/gltf+json` for glTF, `model/obj` for OBJ, and `application/octet-stream` for sidecars or other models. Model uploads are temporary. Inspect `model_upload_status` for received bytes. Keep all upload IDs until the import succeeds.

- GLB usually needs one file. A glTF document can reference local BIN files by filename. Supply each one. Re-export nested paths or remote URLs as a self-contained GLB.
- For OBJ, select the MTL alongside it. For a Roblox place or model, include matching local GLB or OBJ meshes. A ZIP must be a compatible Roblox archive.
- Call `model_preflight` with `upload_ids` to decode without inserting. Read `stats.import_note`. Standalone GLB/glTF can use the large-scene store, up to 64 MiB of source/decoded buffers and the one-million-triangle scene capacity, subject to available RAM. Standalone OBJ/FBX/static BLEND also use the large-scene geometry store, with bounded decoders. Roblox companions retain their smaller documented limits. Read import_capabilities_get for separate bounds. glTF imports geometry and base or legacy diffuse RGB. Textures, gloss, transparency, skinning and animation clips do not transfer.
- Call `model_import` with the same IDs and project_id. Include layer_id only to append to an existing scene. Verify triangle and part counts. Release each upload with `model_upload_status` and `cancel:true`. Idle uploads expire after 15 minutes on subsequent access.

## Animate a part and the actual scene camera

Replace $PROJECT with the active ID and $SCENE and $REV with the layer_id and revision returned by scene3d_create. This example assumes frames 0–24 exist. Frame numbers are absolute project frames, including on trimmed layers.

```json
{"name":"scene3d_create","arguments":{"project_id":"$PROJECT","seed":"cube","start_frame":0}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","revision":"$REV","actions":[{"op":"transform","part":0,"frame":0,"position":[-0.2,0,0],"curve":{"Cubic":[0.4,0,0.6,1]}},{"op":"transform","part":0,"frame":24,"position":[0.2,0,0]},{"op":"camera","frame":0,"rotation":[0,0,0]},{"op":"camera","frame":24,"rotation":[0,35,0]},{"op":"marker","frame":12,"enabled":true}]}}
{"name":"project_contact_sheet","arguments":{"project_id":"$PROJECT","frames":[0,12,24],"tile_size":320}}
```

Use `frame` to insert or update a key. Without a frame, transform or camera changes apply to an unanimated track. Set the outgoing `curve` on the earlier key. Use `"Hold"`, `{"Preset":"ease-in-out"}` or `{"Cubic":[x1,y1,x2,y2]}`. X must be in 0–1.

| Action | Fields and behavior |
| --- | --- |
| transform | part and one or more XYZ arrays. position −1 to 1, rotation −360° to 360°, scale 0.01 to 5. Reset with zero angles, zero position and unit scale. |
| camera | rotation in degrees, position as two values from −2 to 2, lens from −1000 to 1000, eye as fly-camera XYZ from −100 to 100, or reset true. Key eye at both ends of a flight. |
| aspect | size [width,height]. **Changes the entire project canvas** and resets the scene layer scale to 1. Use even dimensions 64–4096 with a maximum ratio of 16 to 1. |
| key | frame and action. Specify part for an object or omit it for camera. Use "delete", {"move":15}, {"duplicate":30} or {"curve":"Hold"}. Copy a curve by reading it and setting the same value on another key. |
| marker | frame and enabled true to add or false to remove a project marker. |
| pivot, parent | part and point XYZ from −1 to 1 for pivot. For parent specify part and parent index, or null to unlink. Cycles are rejected. |
| arrange | parts sharing a transform parent, axis x, y or z and mode align or distribute. Align centers at the midpoint of the outer pivots. Distribute spaces at least three pivots evenly. Supply frame for animated tracks. |
| copy_pose | from and to part indices, source_frame and destination frame. Optional mirror_x reflects local X translation and Y/Z rotations. Choose the opposite limb explicitly. |
| group, ungroup | group takes parts, an array of at least two sibling indices. ungroup takes the group's part index. Use the owner field to find its contents. |
| cube, character, duplicate, delete | cube and character append native geometry. duplicate and delete take part. Deleting a group also removes its members. Remove a whole scene with layer_delete. |
| rename, visible | part plus name or visible boolean. |
| color, light | part and rgb as three bytes for color. Light uses one nonzero direction vector with components from −1 to 1. Use null to clear the override. |
| fit | Fit before parenting or adding object keys. |
| text | text of 1–32 characters and depth 0.01–0.5. Optional font Inter, Mono or Lora, or one font_upload_id from a TTF/OTF upload per batch. Include part to update existing text. |
| split_letters | part of editable 3D text. Alternatively set split true on text creation. Animate each resulting mesh separately. Keep a copy if the wording may change. |
| extrude | name, depth 0.01–0.5 and points, a closed outline of 3–128 XY pairs in −1 to 1. |
| mesh | name, vertices as XYZ points in −0.45 to 0.45 for saved-project compatibility, triangles as zero-based index triples, and rgb. Include part to replace a mesh while preserving its track. |
| media_start | part and frame to set the start of a scene image, GIF or silent video. |

For a rigid character, inspect parent links and rotate the relevant limb parts about their pivots. Save a pose as the returned local position, rotation and scale arrays. Reapply them together at a new frame using transform actions. This workflow uses rigid joints. Weighted bones and IK are unavailable.

## Media, review and recovery

Use `media3d_import` with a scene layer_id and one media asset_id or upload_id. Include replace_part and frame to replace an existing picture and keep its transform track. Images, animated GIFs and MP4 picture planes use native playback. **Videos are silent inside Studio.** Put sound on the main timeline with `audio_track_add` and verify synchronization in an MP4.

Use `editor_view` with `add_tab:"scene"` to show the Add menu. Set `preview_3d_mode` to Auto, Full, Half or Quarter. Request `open_studio:true` and a scene layer_id only when ready to hand control to a human. The native window can be busy or absent. Check the observed UI through editor_get. Finish or cancel any open local draft before switching projects.

Inspect `project_preview` for a single PNG. Use `project_contact_sheet` for 1–12 frames at 64–384 pixels per tile. Both render the whole composition, including any covering layers. Check the first, middle and final visible frames. Use `project_export` for MP4 or the full editable ZIP. Poll export_status, read export_download chunks in order, then export_discard.

Use `model_export_exomodel` for a temporary model download. The last sequential chunk releases it. Use `model_library_save` for a new named copy in Studio's Saved tab. Both accept optional part to extract a branch. Use `model_library_list` and `model_library_open` to reuse a saved model. Keep a project ZIP for layer camera keys, markers, audio and effects.

Use `scene3d_history` with project_id, the current revision and action undo or redo. History is session-local, up to eight recent Studio writes. Intervening saves, app restarts and project changes invalidate it. Other editor tools have their own behavior.

## Background imports

Set `background:true` on model_import or model_preflight to queue a decode. Poll model_import_status with the returned job_id. Only one import worker runs at a time. Keep the uploads until done. When phase is finished, read result. Only a model_import result with committed true confirms a project change. On failure inspect error.code, stage and recovery. Read the result before submitting another job, which replaces it.

Pass cancel true to model_import_status to request cancellation before the commit stage. A running native decoder finishes its current call before discarding the result. Once commit starts, check the final result and use scene3d_history if needed.
