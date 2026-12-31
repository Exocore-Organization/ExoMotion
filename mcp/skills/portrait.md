# Portrait Rig — native single-image 2D mesh

Use a real embedded still PNG/JPEG/WebP. In the human editor select the image → Portrait Rig → Create character, then adjust normalized points if the suggested face is not accurate. The original artwork is preserved on a hidden layer. The generated Rig layer is an editable native texture mesh with head, gaze, mouth, hair and body controls. Drag the on-screen nodes or use the Controls pad. Pose presets write keys at the playhead. Motion presets generate editable keys during the selected interval. Settings switches automatic blink/breathing and refined source-based closed-eye/mouth expression artwork independently. Check patch availability in rig metadata; no patches means ordinary mesh deformation.

MCP: call `portrait_create` with project_id and image layer_id, read `portrait_get`, check six landmarks and face_size, adjust with `portrait_points_set`. `portrait_pose_set` accepts normalized signed controls and blink 0–1; absolute frame authors a pose key. `portrait_motion` accepts explicit start/end frames and named preset. `portrait_settings` accepts optional `idle` and `refined_expression` booleans; supply at least one. Optional `hair_follow` and `hair_strength` (0–1) control delayed hair follow-through. Use `motion_region` (3–48 normalized polygon points, [] clears) to pin the background. `portrait_motion` preset `body-sway` authors body-only motion. For explicit open/closed mouth use `mouth:[0,-0.75]` or `mouth:[0,1]`. Routine tool responses list only bounded patch metadata, not encoded image blobs. Always inspect actual previews at multiple frames and save/reopen the project.

Landmark suggestion is a lightweight heuristic, not a universal detector or AI segmentation. Deformation is limited to a single 2D portrait texture, not hidden anatomy, Cubism model compatibility, automatic limb segmentation, audio lip sync or video motion tracking. Full-body wave/walk needs a separately authored cutout rig.

## MCP example
Use the exact selected still layer ID, then substitute the returned editable rig layer ID for `$RIG`. Preview after each authored change.

```json
{"name":"portrait_create","arguments":{"project_id":"$PROJECT","layer_id":"$A"}}
{"name":"portrait_get","arguments":{"project_id":"$PROJECT","layer_id":"$RIG","frame":0}}
{"name":"portrait_pose_set","arguments":{"project_id":"$PROJECT","layer_id":"$RIG","frame":0,"pose":{"mouth":[0,-0.75],"body":[0,0]}}}
```
