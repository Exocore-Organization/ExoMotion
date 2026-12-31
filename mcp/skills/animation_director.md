# Animation director — native ExoMotion production

Use this skill for an original short film, animated story or cartoon directed inside ExoMotion (human editor or MCP). The story is the user's, not a template's canned script. This is not a Python rendering recipe: all production scene geometry, joints, editable artwork, timing, cameras and effects must remain in the native project. Follow the requested duration, format, style, voices and soundtrack; never invent spoken lines for a silent film.

## 1. Confirm the project and understand the references

Before adding a layer, discover actual tools/list and read the relevant skills: projects, scene3d, rig2d, exojoint, story_assets, cuts, keyframes, preview, export, media, and elevenlabs only when wanted and available. Read the returned tool schemas, not guessed command names.

- Continuing an edit: list exact IDs and names, select the user's chosen existing project, resume it, inspect **all** pages and each relevant layer/rig/scene. Review existing project previews and media; don't silently replace or duplicate it.
- New work: use project_create only when requested. For a 30-second vertical short at 30 FPS, choose 1080 × 1920 (or the requested aspect), duration 900 frames; choose smaller previews to reduce RAM and preserve the full canvas. A 900-frame sequence displays frames 0–899. Don't change the requested runtime or aspect later just to accommodate animation.
- Treat supplied clips/notes as visual references. Examine the entire clips, and sample the cuts, the hardest actions, the quiet reactions, the first/last images. Record timestamps and observations: silhouette, depth/occlusion, framing, pace, lighting, facial acting, path/contact with ground, visual texture, how movement motivates camera. Use originals for the new character designs, sets, compositions, story and music if any; no copying the referenced movie or importing it as the finished animation.
- Read the user's private character/location catalog and maintain recurring asset identity. Keep existing approved faces, costume, proportions and colors. Preserve story-series history and concrete asset IDs.

Schema examples (independent calls, not a runnable sequence; substitute actual returned identifiers before a call):

```json
{"name":"project_list","arguments":{"compact":true,"query":"Story name"}}
{"name":"project_resume","arguments":{"project_id":"$PROJECT","limit":32}}
{"name":"project_inspect","arguments":{"project_id":"$PROJECT","offset":0,"limit":32}}
{"name":"media_list","arguments":{}}
{"name":"story_asset_list","arguments":{"kind":"character"}}
{"name":"story_asset_list","arguments":{"kind":"location"}}
{"name":"project_create","arguments":{"title":"Original short","width":1080,"height":1920,"fps":30,"draft":true}}
{"name":"project_settings","arguments":{"project_id":"$PROJECT","duration_frames":900}}
```

## 2. Direct the film before building it

Write a compact shot plan that answers: what does the viewer see, what changes, who wants something, what physical cause creates the consequence, and what is the payoff? Use an immediate, visually understandable opening, a simple conflict, escalation, a visible turning point and a clear ending. A quiet drama, action story, tutorial or abstract edit needs a different rhythm; don't impose eight comedic beats, 60 seconds, a stock story or a specific narration tag.

Keep a planning record for each shot:
- Exact start/end frames, beat and one dominant subject. Separate continuous background/ambience from cut layers.
- First image, focal subject, last image; state why the camera moves and what visual information it reveals.
- Key poses: anticipation → action/contact → impact → reaction/follow-through. Plan eye direction, head/body lean, arm/leg phase, expressions, prop attachment/release and shadow response.
- Set geometry and depth arrangement (foreground, midground, background); lighting direction, local palette, intended highlights, focal separation; where occluders and other subjects go.
- Continuity: actor model/rig identity, positions, facing, clothing and prop state on each cut; check the 180° axis for conversations and directional motion. Intentional axis changes must re-establish geography.
- Measurable test and expected visible frame(s). Example: contact at frame 75; the landing sole touches its intended surface or the moving prop meets the hand on that frame; the reaction follows causally.

Use an establishing shot to orient, medium acting shots to communicate intent, close-ups to reveal emotion or a causally important detail, and a motivated tracking/orbit/reveal when the story benefits. A new camera angle in a continuous set is often stronger than moving to an unrelated location every few seconds. Avoid a single front-on pose repeated on different backgrounds, identical drifting camera motion, unnecessary zoom shakes, wordy titles, and cuts with no new information. Keep human-readable framing and platform safe margins at phone size. If the user asked for a silent film, the visible actions must make sense without captions or narration.

If approved story, cast or exact references are already supplied, don't stop to ask questions already answered. Show a short plan and quickly test the highest-risk shot. Ask for creative choices only when consequential and unresolvable; spend credits only with authorization.

## 3. Use the requested sound clock (or none)

Silence means **no voice stream, no captions, no music or SFX unless the user specifically permits them**. Don't spend credits for a silent test. For wanted narration, use the existing authorized recording and its timing first. If the user authorizes new ElevenLabs dialogue, follow skill elevenlabs, use the user's locally saved MCP-enabled profile, verify quota and model/language, then request the specific dialogue at the target project frame. Never pass or request raw API keys. Don't rotate keys, repeat a failed generation blindly or fabricate timestamps. Group returned character timings into words only when valid, validate intervals against the actual clip, offset by insertion frame, and retain the actual audio asset receipt. Character timings are not phoneme alignment. Treat any lip poses derived from them as approximate.

Lock the sound clock to the accepted audio, or lock exact frame beats for silent work. Use native timeline audio layers for authorized speech and effects. Never change the approved take because the picture timing is wrong. Keep captions as separate editable text layers where requested, readable and synchronized; don't cover the action or render them for an explicitly caption-free project. Native Studio media videos are silent internally. Verify playback of the decoded exported MP4 against the intended mix.

## 4. Make the hardest shot first using actual native scene geometry and rigs

Pick the shot most likely to fail (fast physical action, close-up character acting, touch/landing, a dynamic multi-subject camera move, complicated perspective, 3D and 2D overlap). Build just enough of that shot to judge quality, not nine untested shots. Render the neutral pose and animation extrema, the contact and reaction frames, and in-between motion. A still sheet is useful but cannot certify fluid motion. For an isolated short motion test, create a separate temporary project only when the user permits a new QA project; otherwise preview frames in the existing shot and review a small whole-project MP4. Do not shorten the live project to test an export.

### 3D scenes and lighting

Use real native model geometry (scene3d_build/create/edit, model_import with preflight). Native starter geometry is only a foundation. Build a distinct environment: bevel/profile the major shapes by mesh/extrusion where supported, model doors, roof, trim, usable surface, props and layered foliage appropriate to the story. Use repeated modules sparingly and vary their scales and orientation. Split individual materials and moving parts into named editable objects. Do not import a still as the whole scene, turn a completed movie into a media layer, or fake depth with image-plane-only models.

Use grouped native meshes/parented rigid body parts for dimensional actors; actual geometry is essential for an orbit or side view. For perspective correctness, keep subjects and set in a coherent coordinate system; check geometry bounds, actual pivots, relative scaling and collision at contact. Different scenes on the timeline are separate layer cameras; don't assume one camera automatically moves all 2D layers and every 3D layer. Use a single Studio scene when the same camera, shared occlusion and parallax are required; otherwise author separate native 2D overlays with explicit alignment and masks, or use real dimensional actors where an orbit would expose cardboard. Never claim a 2D cutout is a volumetric model.

For native solid mesh scenes, enable the new `look` and `material` actions after checking the live catalog. State the intended light direction and source; inspect near/far object contrast, skin readability, warm/cool separation, grounded shadows. Add a contact shadow separately editable if true scene shadows aren't supported, and key it consistently with the ground plane and actor's movement. Check whether a shadow actually follows the foot contact (not just the center of a moving sprite). Shape a model with sufficient curvature, appropriate RGB values and restrained line work. Avoid flat neon slabs, outline soup, uniformly high brightness or black crushed faces. Use the actual light action, camera parameters, known preview-supported effects, and selective layering. A global blur is not depth-aware DOF; a painted edge is not a physically calculated rim light, and a shadow sprite is not a real 3D cast shadow. When the user needs the missing capability, report and follow section 7 rather than mislabeling an approximation.

### 2D character acting

Design a clean neutral character in at least one front and one suitable 3/4 design view. Preserve a recognizable silhouette, pose reference and separate art for head/torso/pelvis, upper/lower limbs, hands and feet. For a mascot/anime-inspired look, rounded forms, expressive brows/eyes/mouth, a coherent outline, restrained shading and purposeful accents often work better than a flat circular face. Use approved distinct transparent artwork or native vector/drawing shapes per articulating part, not an assembled sprite posing as a rig. Face/eye/mouth variations may be separate, timed layers. For motion, bind real parts with rig2d_create or a validated .exojoint package and calibrate neutral joints; overlapping seams conceal rotation cracks. A single portrait does not provide joints. Preview the neutral and extreme pose before animating everything.

Animate the root, body and local joints with intent. Establish neutral keys at the first visible frame. Offset motion among head, torso, limbs, hands and accessories; eyes anticipate a turn, head follows, torso/arm action finishes, hair or clothes settle. Avoid having every channel hit the same turnaround frame. For a walk/run, sketch contact/down/passing/up poses and compare root distance to step length and cadence; plant one foot during stance, swing and lift the other, alternate arms, lean according to acceleration. For a jump, crouch before launch, use a clear apex, check ground contact on landing and add compression then settle. Don't slide a whole assembled character across a street or rotate only its root as a substitute for gait. For eligible native 3D rigid chains, use the scene3d_edit planar_ik action to key reachable planar stance and swing targets after the root travel is authored (read scene3d). It is a two-joint solver, not weighted bones or an automatic gait tool. For other rigs, solve and key poses manually. In both cases compare actual sampled mesh contact, not just pivots. The native `rig2d_pose_sequence` action can batch named poses with independent easing and bake one chosen contact over consecutive integer frames by moving the root; it reports the pre-camera pixel residual. This is not leg IK, weighted skinning or a 3D world-space constraint. Inspect both foot and head position through every contact transition.

Inspect actual scene3d_get and rig2d_get values/keyframe counts, and refresh the scene revision and part indices before editing. Run validate_only where supported; commit after reviewing the prepared transaction. Native 3D and rig pose frames are absolute project frames. Main 2D transform keyframes use project seconds; effect keys use layer-relative frames. For scene3d, limit each batch to 128 actions and 128 KiB of action JSON; do not guess part indices. Record exact layer/asset IDs. Save and reuse approved native rigs/scene assets for a subsequent episode.

Schema examples (scene creation requires a new native layer within the existing active project, not a new project; validate examples only until real IDs/bounds are known):

```json
{"name":"scene3d_list","arguments":{"project_id":"$PROJECT"}}
{"name":"scene3d_build","arguments":{"project_id":"$PROJECT","revision":"$REV","preset":"courtyard","name":"Market approach","asset_name":"Market courtyard","palette":{"primary":[211,194,161],"accent":[117,91,71]},"start_frame":0,"end_frame":90,"validate_only":true}}
{"name":"scene3d_get","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","frame":30}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","revision":"$REV","actions":[{"op":"camera","frame":0,"rotation":[0,0,0],"curve":{"Cubic":[0.33,0,0.67,1]}},{"op":"camera","frame":75,"rotation":[0,12,0]}],"validate_only":true}}
{"name":"rig2d_list","arguments":{"project_id":"$PROJECT"}}
{"name":"rig2d_get","arguments":{"project_id":"$PROJECT","rig_id":"$RIG","frame":30}}
{"name":"rig2d_pose","arguments":{"project_id":"$PROJECT","rig_id":"$RIG","frame":30,"easing":"ease-in-out","joints":[{"joint":"head","rotation":-8},{"joint":"forearm_l","rotation":-35}],"validate_only":true}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":30,"max_size":960}}
{"name":"project_contact_sheet","arguments":{"project_id":"$PROJECT","frames":[0,15,30,45,60,75,89],"tile_size":384}}
```

## 5. Shoot for continuity and test the real motion

Plan frame intervals as half-open [start,end). A hard cut is intentional; a meaningful continuous move stays smooth from authored poses and camera keys within that shot. Choose a subject anchor; when a moving native 3D part is the subject, use the `scene3d_edit` camera_track action to bake a native target-aware eye path after its animation is complete. Read the exact part index and scene frame bounds first, regenerate after target changes, and inspect every important sample. Use multiple nearby key poses or well-controlled native easing; avoid ease-out/ease-in stops at every intermediate camera key. A pursuit/reveal should change distance, height or framing for a dramatic reason, not merely pan every shot. Confirm every important target remains readable, avoid clipping through geometry, accidental tilt and edge-cropping. Camera cuts are not camera jerk. Render frames before and after each cut and through its motion.

Use layer timing and scene_cut (transition: clean unless a purposeful effect is desired) or separate native ranges. Don't wrap unrelated layers into one giant group. When adding new media or characters, inspect before/after on the same frame and read actual effect eligibility; native media layers must keep original sources, timing and effect stacks. A moving blur or highlight must be verified in real renders on the appropriate target, not by its parameter/name alone. Keep motion blur selective and subtle enough to preserve the visible action. Don't substitute whole-screen blur for shutter-integrated motion if the engine doesn't support that technique.

## 6. Pass a practical quality gate, then repair visible failures

Review contact sheets **at least once per second** (project_contact_sheet allows 12 frames per call, so page through the entire film), plus extrema, contact, face close-ups and cut-adjacent frames. Download a draft MP4 via project_export(format:mp4,width appropriate to device), verify actual frame count, dimensions, duration and stream presence, and watch every shot at normal speed. The real motion is the deliverable; an attractive single frame is not proof. Retain a before-frame and create an after-frame at the same camera, time and preview resolution for each repair. Record the evidence and what must stay unchanged. On a major failed reference comparison, change the underlying posing/framing/lighting instead of repeating the same design with another effect.

Use these checks when relevant:

| Check | Evidence and target |
| --- | --- |
| Form and identity | Compare neutral front views, same camera and resolution. Measure bare skull width divided by crown-to-chin height (exclude hats, hair and outline). Compare to the approved reference/design band, not a universal ratio. Every recurring actor retains silhouette, face features, complexion, proportions and costume. |
| Ground/prop contact | Sample plant intervals over several consecutive frames. Compare the same heel/toe or prop attachment against a fixed surface/contact point, projected through the same current camera, or use same-view surface landmarks when only image evidence exists. At 1080×1920 target <2 px residual drift for deliberate holds, and verify lift/landing/handoff frames. Camera motion must not falsely count as slip. If no visible plant or no projection evidence exists, report unmeasured/manual review, not PASS. |
| Light and separation | Compare neighboring edge/cheek luminance in the same frame under the same grade when a distinct rim is intended. Aim for about 20% brighter than adjacent cheek as a useful initial stylized rim target, not a mandatory effect or guaranteed renderer reading. Keep face itself readable; an outline or brighter background doesn't count. Check cast/contact shadow alignment and key direction. |
| Camera and pace | Examine every within-shot move, subject size/position, projection, cuts, clipping and rotation changes. If exact native transforms can be sampled, compute per-frame derivatives, compare isolated jerk above adjacent samples to peak jerk (<5% suggested) and isolated angular-step jumps (<0.1° suggested). Separate cut boundaries and intentional impacts. Use the same coordinate convention, actual sampled poses and correct frame interval; absent a native metric or real data, report visual inspection only, not measured PASS. |
| Performance | Work at Quarter/low native still resolution, only one ongoing export; check full-quality close-ups and final encoded result. Report actual device/test environment, not a promised FPS or RAM result. |
| Narrative / readability | Each shot adds a visible event or reaction. Compare action timestamps with the approved beat or word clock. No unexplained teleporting, broken joints, swapped hands, flickering props, unreadable intent, repetitive sliding actors, blank frames, accidental overlapping scene layers or unwanted audio/text. |

Aesthetic quality is a human judgement as well as a measurable test. Don't loosen targets or remove the inspected object to turn a failure into a pass. If a render misses its target, state the time/frame, expected change, observed gap and repair; inspect the same frames/motion again. Repeat the hard-shot stage before scaling up. Once the hard shot works, build the rest in chronological order. A temporary draft export can be recomputed after fixes; do not overwrite a user's approved final.

```json
{"name":"timeline_review","arguments":{"project_id":"$PROJECT"}}
{"name":"project_preview","arguments":{"project_id":"$PROJECT","frame":75,"compare_layer_id":"$EFFECT_LAYER","max_size":960}}
{"name":"project_export","arguments":{"project_id":"$PROJECT","format":"mp4","width":540,"chroma":"420"}}
{"name":"export_status","arguments":{"id":"$JOB"}}
{"name":"export_download","arguments":{"id":"$JOB","offset":0,"length":393216}}
{"name":"project_export","arguments":{"project_id":"$PROJECT","format":"zip"}}
```

Poll the actual export job before downloading. Read chunks sequentially, decode each independently, use returned next_offset and validate total bytes and EOF. Keep the draft outside the current export slot before starting a new render. Verify no unexpected audio stream for a silent film and no missing/dead frames. Deliver the actual project archive as well as the MP4 and reviewed frames. Test reopen from an authorized copy; compare selected exact native frames with the original. Never publish externally by default.

## 7. Close the capability gap instead of faking it

If a required operation is absent or disappoints in actual rendering, distinguish an artistic choice from a genuine editor limitation. Discover current behavior through tools/list, skill_read, live schema/preview, and actual read-only scene state. Record a minimal reproducible case and expected outcome with frames. Do not invent MCP functions or unsupported arguments, use filesystem/backdoor access to a remote editor, or replace editable native production with a flattened external render. Continue the parts that genuinely work. A runtime without source access should report the exact incompatible operation and actionable gap.

For an authorized ExoMotion source-development request, implement the missing capability **in the same Rust native project**: one shared native operation/model and serialization path for editor UI and MCP. Add ergonomic visible manual controls, real editable timing/keyframes, schema validation/guarded project writes, undo/redo and archive compatibility where appropriate, device-bounded allocations, CPU/GPU preview and export parity. No mandatory Python renderer, external toolchain or service for ordinary animation editing. Add to the catalog and help only after the function works; include actual editor/core tests, MCP schema and lifecycle tests, sample preview frames, save/reopen and export checks. In the next session re-list the tools and use the verified capability, not a hypothetical name. A source patch or unit test alone is not a completed end-to-end visual result.

Credit: This original ExoMotion-native workflow was informed by the high-risk-shot-first and measured visual review methodology in NoCodeHack Animation Engine (https://github.com/nocodehack/animation-engine, commit 6f317821e63c1afcaac873d3973aebe5cab3b87d; Apache License 2.0, upstream NOTICE). No upstream Python, shaders, bundled fonts, scenes, voices, models, or media are incorporated here. ExoMotion-specific content was written independently for native editing; it is not the original engine or skin.


## Native cinematic upgrades in this ExoMotion version

Read `scene3d` first. For actual native editable solid geometry, use `scene3d_edit` `look` and `material` actions to create coherent world-anchored directional shadows, contact/occlusion shading, depth haze, and object-local surface detail (wood/fabric/plaster/stone/grass/water). These are real native render controls; the texture pattern is procedural albedo, not arbitrary imported UV/PBR or physically simulated water. For a warm interior, compose the desk, chair, book spines, light/lamp, window and trim as separate native solid parts, assign appropriate materials and inspect close-ups. Use licensed individual image planes only for details like labels or window scenery, and verify their depth overlap. Do not tell a user that a future material feature already exists. Keep stylized characters legible and grade their individual elements separately if they live outside the scene.

Example actions to include in a real edit: `{"op":"look","settings":{"shadow":0.8,"occlusion":0.6,"haze":0.08,"warmth":0.4,"vignette":0.2}}`, `{"op":"material","part":0,"settings":{"kind":"wood","scale":8,"amount":0.75}}`. Reset either with `settings:null`; read the look and material fields back using scene3d_get.


### Coordinated native pose and camera schema examples

Use exact discovered IDs and joints. A planted point is the specified offset from a rig joint pivot in unscaled art pixels, not necessarily the midpoint of a foot. Adjust for the actual ground in the current composition. Bake camera targets after object animation, with a target-relative eye path to keep the subject readable. Use a later shot interval for cuts rather than jumping through the middle of a tracked path.

```json
{"name":"rig2d_pose_sequence","arguments":{"project_id":"$PROJECT","rig_id":"$RIG","poses":[{"frame":0,"joints":[{"joint":"forearm_l","rotation":0,"easing":"ease-in"}]},{"frame":12,"joints":[{"joint":"forearm_l","rotation":-30,"easing":"ease-out"}]}],"validate_only":true}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","actions":[{"op":"camera_track","track":{"start_frame":0,"end_frame":24,"target_part":0,"relative_eye":true,"eye_start":[0,-0.1,1.8],"eye_end":[0.35,-0.1,1.4],"lens_start":0,"lens_end":12,"step":1,"easing":"ease-in-out"}}],"validate_only":true}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","actions":[{"op":"look","settings":{"shadow":0.8,"occlusion":0.6,"haze":0.08,"warmth":0.4,"vignette":0.2}},{"op":"material","part":0,"settings":{"kind":"wood","scale":8,"amount":0.75}}],"validate_only":true}}
```

For round faces, eyes, cloth bodies and curved props, a native material can set `"smooth":true` to blend actual shared vertex lighting normals on parts up to 65,536 triangles. Set `amount:0` for pure smooth shading without a surface pattern. Manual Color → Surface pattern → Smooth mesh lighting uses the same control. Do not enable it indiscriminately on crisp furniture edges. Larger models still support ordinary flat/patterned materials; imported artistic UV/PBR and weighted skinning remain separate unsupported features.

### Keyed practical lights in editable 3D scenes

For a lantern, sign, monitor glow, sunlight cue, or other scene-local light event, set `scene3d_edit` action `practical_light` with settings: world position (XYZ −5…5 in scene units), RGB color bytes, radius 0.02…5, base power 0…2. It applies a real attenuated color fill using the native rendered camera depth and estimated facing on visible solid/image surfaces. It is not an emissive PBR material, does not cast local point-light shadows, and does not light unrelated separate timeline layers. The directional cinematic shadow map remains independent. Create a power key with another practical_light action using frame and power (absolute project frame). At most 600 editable power keys, interpolated with smooth cue transitions. Use neighboring keys for fast on/off. Set settings:null without frame or power to clear the light. The native Light panel exposes Practical color light, XYZ, color, radius, and key power at playhead.

Example actions for a lantern ignition (replace frame/position with actual shot values):
- `{"op":"practical_light","settings":{"position":[0.105,0.028,0.215],"color":[255,178,70],"radius":0.6,"power":0}}`
- `{"op":"practical_light","frame":100,"power":0}`
- `{"op":"practical_light","frame":108,"power":1.6}`

Inspect before/after at the same shot exposure and camera; ensure eyes/face remain readable and surfaces near the prop actually respond. Make a character recoil, anticipation, and reaction key timed to the light event, not merely a color change. Respect the user's requested audio policy.

For high-quality cinematic shading, first read `advanced_shaders` and call scene_shader_capabilities. Use the actual procedural material fields, true mirrored-geometry planar reflection only on a coplanar part, and optional native WGSL finish. Explicitly verify availability and actual rendered pixels. Do not mistake imported texture maps or physically shadowed volumes for the documented procedural/volume approximations.
