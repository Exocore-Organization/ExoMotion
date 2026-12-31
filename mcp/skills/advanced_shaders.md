# Advanced native shader direction and verification

Read alongside animation_director and scene3d when the user wants a more cinematic toon/anime or polished 3D effect. Shader quality comes from the authored geometry, materials, coherent light, camera, character performance and actual pixels together. Do not put a dozen filters on every layer.

## Discover first and be exact about what works

Read live MCP tools/list, native scene look/material documentation and tool schemas. Use the already supported native operations for the selected platform and project; a label in an effect browser or a feature from a different renderer does not prove a real effect. Check actual CPU/GPU preview and export availability, including project format and device limitations. Never send invented shader operations, untrusted executable source, arbitrary remote URLs, or shader code outside an explicitly implemented/validated SDK.

The original animation-engine reference methodology includes real procedural noise, depth-related ambient occlusion, filtered directional shadow maps, view-angle stylized rim, HDR emissive bloom, camera-aware bokeh and sampled shutter motion blur. It does **not** provide full UV normal/roughness maps, physical subsurface, planar reflection, water caustics, volumetric fog integration or ACES pipeline. If ExoMotion has new, independently implemented features for these, use the actual verified names and documented scope. A code adaptation should keep Apache attribution and license/notice; avoid claiming nonexistent upstream functionality.

## Choose material and light purpose before turning on effects

- Plan one clear key direction, broad shadow contrast, distinct foreground/midground/background and selective highlights. For an expressive face, choose enough soft fill to see eyes and mouth. A warm rim on the sunward edge should separate the subject, not encircle it in glowing neon.
- Give geometry the correct shape and scale; use named real native material/mesh parts for wood, painted walls, round skin, clothes, metal, ground, foliage and glowing fixtures. Procedural surface noise should be subtle, tied to world/local material coordinates and stable as the camera moves. Use original or source-licensed image materials, with documented texture/import capability; media planes are flat and cannot become arbitrary UV-textured geometry.
- Use AO to support actual contact creases; use filtered cast shadows to show geometry blocking light. Keep them separately controllable. A painted oval can be an intentional contact approximation, not a real 3D shadow.
- Use local emission and selective bloom for one purposeful luminous source. If the renderer has only screen threshold glow, say so; it is not automatically HDR emission. Use haze to establish depth (foreground stays clearer than distant geometry). Distance haze is not volumetric integration. Tone curve must be readable, skin colors not orange-clipped, highlights not crushed, and no artificial whole-frame saturation.
- If a native procedural bump or roughness field is implemented, use it with actual material slots and inspect the different response under moving light/camera; it is not an imported texture map. If true texture maps are available, use authorized embedded UV0 maps and check source bounds/orientation and import notes. A softness or gloss toggle by itself is not a map. For skin, a documented backlight/wrap approximation can soften thin forms but must not be described as physically simulated subsurface.
- If real planar reflection is implemented, identify the finite receiver plane and actual reflected animated geometry; inspect from a changing angle. A reflective-looking gradient is not a reflection. If stylized water caustics are supported, limit the moving footprint to appropriate receivers below/near the water, not to the entire screen. Physically modeled light focusing is a separate claim. If native volumetric fog is implemented, use explicit bounded region/density and verify near/far/occluder behavior; screen-space haze/shafts remain a useful distinct look.
- If depth-aware DOF is available, focus on the story subject and verify near/far separation without hiding the subject. If only whole-layer blur is available, keep it selective and do not claim geometric bokeh. True sub-frame motion blur and ordinary 2D blur filters are different techniques.

## Verify the exact rendered changes before building the full animation

Make the hardest shot first with native editable geometry and rigged actors. For a silent cinematic technical test, create an original small market courtyard with an expressive moving character, directional sun, a near occluder, actual light/ground contact, wood or stone surface, a shallow reflecting pool **only if reflection is supported**, and a lantern/bright sign. Use a motivated camera move with foreground parallax and genuine articulated action. The user chooses story length and style; do not import the original reference video/audio or make unrelated sample styles mandatory. For each enabled feature preview before/after at an identical camera pose, frame, resolution, scene revision and background, changing only that feature.

| Feature | Evidence required before saying it works |
| --- | --- |
| Noise | Stable seeded surface change while camera moves, no random per-frame crawling; repeated same-time render matches. |
| Normal/bump | Highlight responds to changing perturbed normal as light/view moves; perturbed normal does not fabricate a raised silhouette. |
| Roughness | Same base color, wider/softer highlight on rough area versus smooth; real stored/sampled scalar or explicitly procedural field. |
| AO | Local contact/crease enhancement without dark halos over distant silhouettes or transparent background. |
| Shadow | Actual moving caster changes lit receiver in the correct direction; softness changes edge penumbra. A separate contact shadow sprite is marked as such. |
| Subsurface | Thin backlit form shows bounded softness/transmission distinct from opaque control; label approximation unless actual thickness/scattering model exists. |
| Reflection | Moving object visibly changes mirrored image within finite plane; parallax follows reflected view. |
| Caustics | Moving illumination confined to receiver beneath/near water; label procedural pattern unless using a physical model. |
| Rim | Grazing angle brighter than neighboring surface and front-on remains readable; target around +20% neighboring edge/cheek when that rim is desired. |
| Fog | Distance/depth or native integrated density changes foreground/far planes as stated; label screen-space shafts/distance haze accurately. |
| Bloom | Local emissive bright value or declared threshold glow produces a contained halo; unrelated colors not blown out. |
| Color curve | Smooth highlight rolloff on grayscale/hot-color ramps; label ACES-inspired fit separately from calibrated ACES pipeline. |

Use the existing documented preview/contact sheet and export calls; discover any new native material/look, quality or frame-range tools first. Save and reopen a permitted working copy; compare native frames before/after reopen; watch MP4 at normal speed. Verify exact requested duration/FPS and audio presence/absence, not just a contact sheet. Report what was actually enabled on that device, actual time/RAM measurements where measured, and which features were unsupported or only approximated. Use bounded preview sizes and single export workers; do not run simultaneous heavy or high sample-count jobs on a low-end device.

## Source development only when the user authorized it

For a missing requested feature, don't fake its visual evidence or use an external renderer instead of native ExoMotion. Record which native behavior is missing and expected image/metric. In an authorized source checkout, add a safe Rust data/model operation shared by Studio UI and MCP and a real raster/GPU path with preview/export parity, bounded allocation and persistence. Material textures need actual bounded image/UV input and validated renderer binding; reflection needs a bounded mirrored-scene sample; volumetric shading needs depth/region integration; high-range bloom should run before tone mapping. Keep prior projects valid with opt-in defaults. Add tests for neutral bypass, nonzero effect, undo/save/reopen, device limits and exported images. Update capability discovery/SDK/skill **after** the feature works. Until then, make only supported claims.

Acknowledgment: inspired by NoCodeHack Animation Engine, commit 6f317821e63c1afcaac873d3973aebe5cab3b87d (Apache-2.0). The wording and ExoMotion workflow here are original. No reference scene, costume, media, font, Python code or shader text is copied in this guide.

## Current native ExoMotion advanced shader workflow

Use the actual `scene_shader_capabilities` discovery tool. Inspect the reported GPU adapter and last finish result before claiming GPU-rendered effects. ExoMotion has native object-local procedural albedo and normal perturbation, procedural roughness variation, specular and Fresnel rim, **artist-controlled skin scatter approximation**, animated water caustic highlights (not light-path-traced caustics), explicit HDR emitter source masks, and real mirrored solid geometry on up to two actual coplanar mesh receivers. Imported UV normal/roughness maps and physically accurate PBR/SSS are still separate capabilities. The native directional soft-shadow PCF map is geometrical, and the optional WGPU finishing pass uses positive camera depth, depth-limited AO, bokeh-style focus blur, HDR bloom, ACES-inspired filmic mapping, distance fog, optional eight-step **view-local unshadowed heterogeneous volume** integration, and vignette. No physical volumetric shadow raymarch is claimed.

Manual users choose the mesh part → Color → Surface pattern / Advanced surface lighting, or a genuinely flat mesh → Planar reflection. Scene Light → Cinematic lighting enables world-anchored shadows; Light → Advanced WGSL shader finish enables the optional bounded finishing pass. These are the same persisted native model and command paths, not imported flattened video. CPU fallback retains the editable geometry and base shading, including direct LDR emission, if the WGPU finish is unavailable; inspect actual status rather than calling fallback GPU output. GPU finish renders at a bounded native square resolution up to 1024, then normal scene composition continues.

Examples (replace the IDs and part indexes with discovered ones, and apply only after validate-only review):

```json
{"name":"scene_shader_capabilities","arguments":{}}
{"name":"scene3d_get","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE"}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","actions":[{"op":"material","part":0,"settings":{"kind":"wood","scale":8,"amount":0.65,"normal":0.35,"roughness":0.45,"roughness_noise":0.2,"specular":0.5,"rim":0.12,"rim_color":[255,190,120],"smooth":false}}],"validate_only":true}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","actions":[{"op":"material","part":1,"settings":{"kind":"fabric","amount":0.4,"smooth":true,"normal":0.08,"roughness":0.75,"scatter":0.2,"scatter_color":[255,150,105],"rim":0.3,"rim_color":[190,220,255]}}],"validate_only":true}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","actions":[{"op":"material","part":2,"settings":{"kind":"water","amount":0.16,"normal":0.14,"roughness":0.18,"specular":0.8,"caustics":0.2}},{"op":"planar_reflection","part":2,"settings":{"strength":0.72,"roughness":0.09}}],"validate_only":true}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","actions":[{"op":"material","part":3,"settings":{"kind":"plaster","amount":0,"emission":2.5,"emission_color":[255,175,64]}}],"validate_only":true}}
{"name":"scene3d_edit","arguments":{"project_id":"$PROJECT","layer_id":"$SCENE","actions":[{"op":"look","settings":{"shadow":0.7,"softness":0.55,"occlusion":0.24,"haze":0.0,"warmth":0.22,"vignette":0.0}},{"op":"finish","settings":{"ao":0.36,"ao_radius":0.18,"dof":0.15,"focus_distance":2.9,"fog_density":0.16,"fog_start":0.7,"fog_color":[116,153,190],"bloom":0.75,"exposure":0.0,"aces":true,"vignette":0.12,"volume":0.22}}],"validate_only":true}}
```

Settings:null disables each optional look/material/reflection/finish without replacing geometry. There are no new shader downloads or arbitrary executable shader code in these scene actions; custom effect shaders remain governed by the separate SDK validation. Inspect exact same-camera frames and actual exported motion, not just an enable flag, before claiming improvement. Do not layer all effects at maximum.

### Human / AI preset parity
Open a native mesh part's Color panel and select Surface material → Apply surface preset (varnished wood, matte plaster, woven fabric, soft toon skin, brushed metal, water surface or warm glowing lamp). Light → Cinematic lighting includes luminous classroom. The MCP `scene_shader_presets` tool returns the exact same IDs and settings used by human controls. Pass the returned object to `scene3d_edit` with `op:"material", part, settings` or `op:"look", settings`. All values remain editable; select the preset by story purpose and preview before applying another. These are procedural approximations, not an assertion of physically accurate materials, and do not replace imported geometry or texture validation.
