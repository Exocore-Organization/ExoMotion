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

For arbitrary geometry, make your own indexed triangle mesh or extruded outline using the existing mesh/extrude actions; split different materials into distinct named parts, keep finite source vertices in ±1.0 (native authoring and archive bounds now match), and arrange parts using transform/parent/group. Import custom models when appropriate. Preview a real frame and orbit the native camera for a second angle; do not substitute a rendered flat image. Save a reusable group using model_library_save, or story_asset_save under a stable private character/location ID for future stories. Use story_asset_open in a new project and inspect its independent copy. Read skill_read story_assets for originals, thumbnails and anime media plates.

## Import a GLB or a multi-file model

Call `import_capabilities_get` for current limits. Use `media_upload` for each original file. Name the file with its real extension and preserve the exact case. Send the decoded file size and first block at offset 0. Encode each block separately in base64. Continue with just upload_id, next_offset as offset, and data_base64. Blocks are at most 393216 decoded bytes.

Use `model/gltf-binary` for GLB, `model/gltf+json` for glTF, `model/obj` for OBJ, and `application/octet-stream` for sidecars or other models. Model uploads are temporary. Inspect `model_upload_status` for received bytes. Keep all upload IDs until the import succeeds.

- GLB usually needs one file. A glTF document can reference local BIN files by filename. Supply each one. Re-export nested paths or remote URLs as a self-contained GLB.
- For OBJ, select the MTL alongside it. For a Roblox place or model, include matching local GLB or OBJ meshes. A ZIP must be a compatible Roblox archive.
- Call `model_preflight` with `upload_ids` to decode without inserting. Read `stats.import_note`. Standalone GLB/glTF can use the large-scene store, up to 64 MiB of source/decoded buffers and the one-million-triangle scene capacity, subject to available RAM. Standalone OBJ/FBX/static BLEND also use the large-scene geometry store, with bounded decoders. Roblox companions retain their smaller documented limits. Read import_capabilities_get for separate bounds. glTF imports geometry, embedded base-color PNG/JPEG/WebP UV textures, authored normals, alpha cutouts, scalar metallic/roughness and bounded emission. Arbitrary alpha blending, texture-map PBR, weighted skinning and imported animation clips do not transfer. Over-limit flat, unrigged, unanimated scenes may consolidate repeated authored mesh names into native tracks; inspect the actual import report for grouped edit granularity.
- Call `model_import` with the same IDs and project_id. Include layer_id only to append to an existing scene. Verify triangle and part counts. Release each upload with `model_upload_status` and `cancel:true`. Idle uploads expire after 15 minutes on subsequent access.

### Authored rigid joints and source units

For new GLB/glTF imports, named mesh nodes keep authored origins and their nearest mesh ancestor as the transform parent. Empty intermediary nodes contribute their full source transforms. A flat file with detached meshes still needs explicit parent actions. Do not overwrite correct origins using guessed object centers.

The preflight/import result exposes `stats.import_normalization` for standalone GLB/glTF: for a point in glTF world space, multiply its XYZ by `axis_sign`, subtract `source_center`, then multiply by `factor` (0.44 divided by the maximum Euclidean vertex radius). The center is in the Y-flipped coordinate frame. Use this for manually mapped camera locations and joint targets; an AABB width ratio is not equivalent. Subsequent GLB/glTF appended to a scene with a verified first-import metric anchor preserve authored relative dimensions and origins; do not apply independent fit-to-unit scaling. Explicit whole-scene Fit updates the anchor. Existing project pivots remain unchanged. Authored pivots outside the editable ±1 range are replaced by mesh centers and reported in the import note. Rigid hierarchy support does not imply weighted skin or bone animation support.

Inspect the sampled local/scene transforms and actual rendered frame together. Verify shared geometric endpoints and visible hand/foot contact, not just reported world pivots. Save, reopen, and compare rendered frames before claiming a working rig.

### Optional organized rig import

Use `scene3d_create` with `seed:"character_grouped"` for a native practice character in one identity group; use `seed:"character"` for separate parts. For `model_import`, optional `grouped:true` wraps imported parts in one native editable group (default false). All source geometry, authored pivots, parent links and keys are retained; refresh part indices from scene3d_get because the group adds one track. When adding to an existing scene, use scene3d_edit action `{"op":"character_grouped"}` or plain `character`. Existing group actions also work without flattening. Human users can drag the yellow joints on the collapsed group and tap to edit an individual group member.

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
| camera_track | track object: inclusive start_frame/end_frame; eye_start and eye_end world XYZ; target_part to follow its evaluated world pivot or fixed target XYZ; optional target_offset XYZ, relative_eye true to add eye offsets to moving target; lens_start/lens_end (−600–600 percent), optional step 1–120 and easing (linear/ease-in/ease-out/ease-in-out). At most 240 samples, 4096 camera keys, replaces camera keys inside interval. Writes ordinary editable free-camera keys. |
| aspect | size [width,height]. **Changes the entire project canvas** and resets the scene layer scale to 1. Use even dimensions 64–4096 with a maximum ratio of 16 to 1. |
| key | frame and action. Specify part for an object or omit it for camera. Use "delete", {"move":15}, {"duplicate":30} or {"curve":"Hold"}. Copy a curve by reading it and setting the same value on another key. |
| marker | frame and enabled true to add or false to remove a project marker. |
| pivot, parent | part and point XYZ from −1 to 1 for pivot. For parent specify part and parent index, or null to unlink. Cycles are rejected. |
| arrange | parts sharing a transform parent, axis x, y or z and mode align or distribute. Align centers at the midpoint of the outer pivots. Distribute spaces at least three pivots evenly. Supply frame for animated tracks. |
| planar_ik | upper, lower, end (direct mesh parent chain), axis x/y/z, target native world XYZ, bend -1 or 1, frame. Optional end_rotation is desired relative-parent axial orientation in degrees (use 0 for flat shoe); optional curve. Solves and keys three real joint tracks. The target must be reachable and lie in the end rotation plane. Unit-scale, same-axis rigid meshes, zero lower/end offsets; ancestors may be transformed. Errors do not commit. |
| copy_pose | from and to part indices, source_frame and destination frame. Optional mirror_x reflects local X translation and Y/Z rotations. Choose the opposite limb explicitly. |
| group, ungroup | group takes parts, an array of at least two sibling indices. ungroup takes the group's part index. Use the owner field to find its contents. |
| cube, character, duplicate, delete | cube and character append native geometry. duplicate and delete take part. Deleting a group also removes its members. Remove a whole scene with layer_delete. |
| rename, visible | part plus name or visible boolean. |
| color, light | part and rgb as three bytes for color. Light uses one nonzero direction vector with components from −1 to 1. Use null to clear the override. |
| fit | Fit before adding object keys. Rigid parented descendants retain their relative geometry. |
| text | text of 1–32 characters and depth 0.01–0.5. Optional font Inter, Mono or Lora, or one font_upload_id from a TTF/OTF upload per batch. Include part to update existing text. |
| split_letters | part of editable 3D text. Alternatively set split true on text creation. Animate each resulting mesh separately. Keep a copy if the wording may change. |
| extrude | name, depth 0.01–0.5 and points, a closed outline of 3–128 XY pairs in −1 to 1. |
| mesh | name, vertices as XYZ points in −0.45 to 0.45 for saved-project compatibility, triangles as zero-based index triples, and rgb. Include part to replace a mesh while preserving its track. |
| media_start | part and frame to set the start of a scene image, GIF or silent video. |

For a rigid character, inspect parent links and rotate the relevant limb parts about their pivots. Save a pose as the returned local position, rotation and scale arrays. Reapply them together at a new frame using transform actions. This workflow uses rigid joints. Use planar_ik for bounded two-joint hand/foot placement at individual frames. Bake explicitly timed stance/swing targets and inspect real rendered contacts; there is no automatic walk generator, arbitrary 3D IK, or weighted bone skinning.

Independent rig example (not a continuation of the cube tutorial above): first call scene3d_get on the actual rig to obtain its current revision and chain. Substitute real indices and the desired target before trying this request:

```json
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","revision":"$REV","actions":[{"op":"planar_ik","upper":6,"lower":7,"end":8,"axis":"z","target":[0.12,0.30,0.04],"bend":1,"frame":12,"end_rotation":0,"curve":{"Cubic":[0,0,1,1]}}],"validate_only":true}}
```

Seed the neutral pose at frame 0, key the root travel first, and solve every required stance/swing sample at its own frame. Remove validate_only only after the trial succeeds; then inspect the end joint via scene3d_get and compare the actual rendered foot or hand to nearby geometry. IK targets are the **end mesh pivot**, not necessarily the physical sole or palm surface. A contact marker at the sole/palm or an offset from that geometry is required for exact visual ground/hand contact.

## Media, review and recovery

Use `media3d_import` with a scene layer_id and one media asset_id or upload_id. Include replace_part and frame to replace an existing picture and keep its transform track. Images, animated GIFs and MP4 picture planes use native playback. **Videos are silent inside Studio.** Put sound on the main timeline with `audio_track_add` and verify synchronization in an MP4.

Use `editor_view` with `add_tab:"scene"` to show the Add menu. Set `preview_3d_mode` to Auto, Full, Half or Quarter. Request `open_studio:true` and a scene layer_id only when ready to hand control to a human. The native window can be busy or absent. Check the observed UI through editor_get. Ask the human editor to save an open local draft with Back or Done before switching projects, or explicitly confirm Discard draft if they intend to abandon it. Ordinary Back is not a discard.

Inspect `project_preview` for a single PNG. Use `project_contact_sheet` for 1–12 frames at 64–384 pixels per tile. Both render the whole composition, including any covering layers. Check the first, middle and final visible frames. Use `project_export` for MP4 or the full editable ZIP. Poll export_status, read export_download chunks in order, then export_discard.

Use `model_export_exomodel` for a temporary model download. The last sequential chunk releases it. Use `model_library_save` for a new named copy in Studio's Saved tab. Both accept optional part to extract a branch. Use `model_library_list` and `model_library_open` to reuse a saved model. Keep a project ZIP for layer camera keys, markers, audio and effects.

Use `scene3d_history` with project_id, the current revision and action undo or redo. History is session-local, up to eight recent Studio writes. Intervening saves, app restarts and project changes invalidate it. Other editor tools have their own behavior.

## Background imports

Set `background:true` on model_import or model_preflight to queue a decode. Poll model_import_status with the returned job_id. Only one import worker runs at a time. Keep the uploads until done. When phase is finished, read result. Only a model_import result with committed true confirms a project change. On failure inspect error.code, stage and recovery. Read the result before submitting another job, which replaces it.

Pass cancel true to model_import_status to request cancellation before the commit stage. A running native decoder finishes its current call before discarding the result. Once commit starts, check the final result and use scene3d_history if needed.


## Native camera choreography

Author object motion first. Use scene3d_get to identify the exact moving target part. Bake a short camera path after the motion keys exist. For example (refresh project/layer/revision IDs and use a valid part):

```json
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","actions":[{"op":"camera_track","track":{"start_frame":0,"end_frame":24,"target_part":0,"relative_eye":true,"eye_start":[0,-0.1,1.8],"eye_end":[0.35,-0.1,1.4],"lens_start":0,"lens_end":12,"step":1,"easing":"ease-in-out"}}],"validate_only":true}}
```

The flight camera stays aimed at the actual sampled pivot, with shortest-angle yaw continuity and an eased linear eye path. In relative mode the eye offsets are relative to the sampled part; in absolute mode they are world coordinates. This is a native baked path, not a permanent target constraint: regenerate if the target animation changes, inspect motion at every relevant frame, and choose step=1 for exact frame-by-frame aiming. Use the manual Camera → Camera shot tracking panel for the same editable bake.


## Native cinematic look and surface detail

For editable solid mesh scenes, `scene3d_edit` action `look` sets a real bounded directional cast-shadow map from scene mesh geometry, screen-space contact shading, camera-depth haze, warmth, and vignette. The light is anchored in scene coordinates in cinematic mode. Legacy scenes are unchanged until enabled. Manual users find these settings in native 3D Studio → Light, with Warm interior, Cool outdoors, and Neutral presets. Use `settings:null` to reset. Shadow strength, occlusion, haze and vignette 0–1; warmth −1–1. Transparent media planes respect occlusion but are not shadow casters. Imported sampled camera shots retain their own renderer.

`material` sets per-solid-part procedural object-local albedo detail: wood, fabric, plaster, stone, grass, or water. Scale 0.5–64 and amount 0–1. It follows edits and 3D transforms, remains editable in native Color → Surface pattern, and is rendered from source-local coordinates (not arbitrary imported UV/PBR textures). Use `settings:null` to restore flat color. Water ripples here are color detail, not simulated liquid or reflections. Check part IDs in scene3d_get and preview actual pixels before delivery.

For examples, use the two independent actions below inside your own scene3d_edit batch (exact existing project ID, 3D layer ID, and part index). The example enables rather than bakes the look:

- `{"op":"look","settings":{"shadow":0.8,"occlusion":0.6,"haze":0.1,"warmth":0.35,"vignette":0.2}}`
- `{"op":"material","part":0,"settings":{"kind":"wood","scale":8,"amount":0.7}}`

For round faces, eyes, cloth bodies and curved props, a native material can set `"smooth":true` to blend actual shared vertex lighting normals on parts up to 65,536 triangles. Set `amount:0` for pure smooth shading without a surface pattern. Manual Color → Surface pattern → Smooth mesh lighting uses the same control. Do not enable it indiscriminately on crisp furniture edges. Larger models still support ordinary flat/patterned materials; imported artistic UV/PBR and weighted skinning remain separate unsupported features.

### Keyed practical lights in editable 3D scenes

For a lantern, sign, monitor glow, sunlight cue, or other scene-local light event, set `scene3d_edit` action `practical_light` with settings: world position (XYZ −5…5 in scene units), RGB color bytes, radius 0.02…5, base power 0…2. It applies a real attenuated color fill using the native rendered camera depth and estimated facing on visible solid/image surfaces. It is not an emissive PBR material, does not cast local point-light shadows, and does not light unrelated separate timeline layers. The directional cinematic shadow map remains independent. Create a power key with another practical_light action using frame and power (absolute project frame). At most 600 editable power keys, interpolated with smooth cue transitions. Use neighboring keys for fast on/off. Set settings:null without frame or power to clear the light. The native Light panel exposes Practical color light, XYZ, color, radius, and key power at playhead.

Example actions for a lantern ignition (replace frame/position with actual shot values):
- `{"op":"practical_light","settings":{"position":[0.105,0.028,0.215],"color":[255,178,70],"radius":0.6,"power":0}}`
- `{"op":"practical_light","frame":100,"power":0}`
- `{"op":"practical_light","frame":108,"power":1.6}`

Inspect before/after at the same shot exposure and camera; ensure eyes/face remain readable and surfaces near the prop actually respond. Make a character recoil, anticipation, and reaction key timed to the light event, not merely a color change. Respect the user's requested audio policy.

For advanced shader effects read `advanced_shaders` and call `scene_shader_capabilities`; native mesh material parameters now include optional procedural normal detail, roughness variation, artist scattering, rim, caustics and explicit emission, and `look.softness` is directional 9-tap PCF. `planar_reflection` renders real mirrored solid geometry on a coplanar receiver (no media planes, up to two). `finish` applies bounded native WGSL AO, DOF, HDR bloom, view-local unshadowed volume, ACES-fit and vignette if a compatible GPU adapter is actually available. Manual Studio Color and Light panels expose the same model options. The source renderer still supports low-memory native CPU behavior when GPU finish is not enabled or unavailable.

## Native sky environment

Use `scene_shader_presets` to discover the same 42 procedural sky presets
and 14 categories available in the 3D Studio **Sky** tool. Apply or clear a
sky in an ordinary `scene3d_edit` action.

```json
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","revision":"$REV","actions":[{"op":"sky","settings":{"preset":"supreme-cumulus","rotation":0,"ambient":0.24}}]}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","revision":"$REV","actions":[{"op":"sky","settings":{"preset":"dusk-flame","rotation":-25,"ambient":0.36}}]}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","revision":"$REV","actions":[{"op":"sky","settings":null}]}}
```

Sky is stored on the native scene and rendered behind actual editable geometry
and transparent image/media objects. Native camera yaw and pitch change the
world-space sky sample; camera translation cannot shift an infinitely distant
environment. Original sky illustrations repeat as seamless directional tiles
around the environment (not a measured HDRI panorama), retaining visible cloud
texture with typical native lens settings. Rotation is a stable panorama offset in degrees (−360…360).
Ambient 0…1 applies a restrained color/exposure grade to visible geometry;
it does not provide PBR/HDR reflections or cast shadows. Existing cinematic
lighting controls are independent. Imported sampled-shot cameras remain
unsupported; `scene3d_get.sky_supported` reports availability.

Sky fills the native scene layer's camera frame, not unrelated 2D layers. For
a full composition background explicitly set a matching camera frame with the
existing aspect action; the human Sky tool also offers **Fit sky to project
frame**. Reopen the project and inspect an actual composition frame after
changing the sky.
