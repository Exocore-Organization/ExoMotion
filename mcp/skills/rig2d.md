# Native 2D cutout characters

Ask for the intended character or retrieve the user's existing segmented art. Design a different character/location only when the story asks for it. For a new articulated anime-style body, use separate transparent WebP/PNG or editable native shape/drawing layers for torso, head, pelvis, shoulders, upper arms, elbows/forearms, hands, thighs, shins and feet. Include enough overlapping art at joints so rotating across the pose does not reveal cracks. Draw/view the neutral rest first. A flattened portrait cannot move its internal joints and requires segmentation/redrawing and inspection; do not claim automatic segmentation, inverse kinematics, hair simulation, lip sync or skin deformation.

Import each part using image_add, or create editable shape/vector/drawing layers. Place and scale parts with layer_update to match neutral art, keep them in the same sibling group, no transform keyframes or prior bindings. All artwork is real native main timeline layers. Use one torso or a null root; named joints can be whatever the art requires. Pivot offsets are project pixels (right/down positive) from the selected layer's current visual center before parent transforms. Rotation is native local degrees; position is the normalized project-center layer position before inherited transforms; scale is the native local numeric multiplier on artwork. Parent names must resolve to a single root, with no cycles. Use validate_only first to check a full transaction without saving.

```json
{"name":"rig2d_list","arguments":{"project_id":"$PROJECT"}}
{"name":"rig2d_create","arguments":{"project_id":"$PROJECT","name":"Traveler","root_layer_id":"TORSO","root_joint":"torso","root_pivot_px":[0,20],"joints":[{"joint":"head","layer_id":"HEAD","parent":"torso","pivot_px":[0,30]},{"joint":"upper_arm_l","layer_id":"UPPER_ARM","parent":"torso","pivot_px":[0,-25]},{"joint":"forearm_l","layer_id":"FOREARM","parent":"upper_arm_l","pivot_px":[0,-18]}],"validate_only":true}}
{"name":"rig2d_get","arguments":{"project_id":"$PROJECT","rig_id":"TORSO","frame":0}}
{"name":"rig2d_pose","arguments":{"project_id":"$PROJECT","rig_id":"TORSO","frame":0,"easing":"ease-in-out","joints":[{"joint":"head","rotation":0},{"joint":"forearm_l","rotation":0}]}}
{"name":"rig2d_pose","arguments":{"project_id":"$PROJECT","rig_id":"TORSO","frame":12,"easing":"ease-in-out","joints":[{"joint":"head","rotation":12},{"joint":"forearm_l","rotation":-40}]}}
{"name":"rig2d_pose_sequence","arguments":{"project_id":"$PROJECT","rig_id":"TORSO","poses":[{"frame":0,"joints":[{"joint":"forearm_l","rotation":0,"easing":"ease-in"}]},{"frame":12,"joints":[{"joint":"forearm_l","rotation":-30}]}],"validate_only":true}}
{"name":"rig2d_save","arguments":{"project_id":"$PROJECT","rig_id":"TORSO","name":"Traveler rig"}}
{"name":"rig2d_add","arguments":{"project_id":"$PROJECT","element_id":"ELEMENT","validate_only":true}}
```

Replace example IDs with actual returned IDs. Run the same creation call with validate_only false or omitted after review. Key all desired channels in the neutral rest at its first frame, then use later keys with controlled curves, varying movement as the story requires. Read rig2d_get to inspect exact local transforms. Preview stills at two poses using project_preview and check joints, overlaps, depth order, feet and silhouettes before delivery. Use layer_get to inspect the native per-channel keys.

Save a top-level sibling rig as a reusable private local element with rig2d_save; if it is nested under a transformed containing group, instead reuse the complete project ZIP to preserve the enclosing transform. Remember its returned element ID (the local project library also retains it). Add it with rig2d_add into another exact active project of matching canvas dimensions and frame rate; duration must accommodate existing keys and layer intervals. All native layer/media IDs are newly allocated, parent IDs remapped, and original stays unchanged. Save/ZIP project import preserves rig metadata, native pivots, hierarchy and animation. For different resolution/FPS, or body-part art update, build a new calibrated rest rig instead of distorting its attached joints. Story image assets and rig elements are complementary: always use the same approved art; a single reference image alone is not a rig.

For a portable declarative .exojoint package, read skill_read exojoint. Use actual segmented cutout artwork with validated source crops, pivots and parent hierarchy; a reference-only portrait is not an articulated rig. The compiler uses the same native layer/joint engine described above.


## Coordinated poses and planted contact

Use rig2d_pose_sequence for 1–128 strictly increasing absolute-frame poses, up to 1,024 joint changes in a transaction. An individual joint can specify its own outgoing easing; otherwise it inherits the pose's easing. Native rotation, center and scale channels remain editable. Use poses=[] to plant existing animation without adding poses. Optional pin={joint,start_frame,end_frame,offset_px,target_px?}: one named contact point for 1–240 consecutive frames inclusive, offset_px in unscaled art pixels from that joint's pivot, target_px an explicit pre-camera composition pixel coordinate (defaults to the joint's first posed sample). The solver bakes the rig root's native X/Y keys to hold the chosen point and measures every integer-frame residual; no leg IK, skin deformation, 3D surface collision or camera-aware ground constraint. Requires all top-level rig parts to span the pin interval, no enabled rig effects and an unbound root. Each planted interval affects root position; alternate contact phases and inspect guard transitions, then compare rendered frames under the actual camera. Do not assume a figure planted in composition pixels is glued to an unrelated moving 3D camera or stage. Manual users select a part and open **2D Character Rig** to build a named rig from sibling art, queue joint poses, set per-joint easing and plant a contact.

## Rigid portrait motion presets

Select a real separated, named rig joint and a free timeline interval. `rig2d_motion` writes editable native transform keys with the same engine used by the human **2D character animation → Motion presets** panel. Use `tilt`, `sway`, `breathe`, `blink-scale` or `talk-scale`. Explicitly choose the correct joint(s); the two scale-based facial presets need separately authored facial art and do not perform mesh deformation, speech recognition, or automatic landmark tracking.

```json
{"name":"rig2d_motion","arguments":{"project_id":"$PROJECT","rig_id":"$ROOT","joints":["head"],"preset":"tilt","start_frame":0,"end_frame":24,"strength":0.8,"validate_only":true}}
```

The endpoint rejects intervals with an existing affected-channel key or an interval bracketed by authored keys on that channel; a key-free gap may still interpolate an existing curve. Choose a span before its first or after its last key. This protects authored exterior interpolation. The human panel defaults to a frame-rate-scaled 0.2-second blink or one-second other motion, with manual duration available. After preflight, commit and inspect actual frames. For a natural closed eyelid or closed mouth, use hand-separated alternate artwork and ordinary native poses; a single photograph cannot be automatically split into hidden anatomy.
