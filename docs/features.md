# ExoMotion feature guide

Use this guide while editing on Android, Linux or Windows. **Tap** also means click. On a phone, look below the timeline for the selected layer's controls. On a wide screen, look to the right. **Add** is the plus button.

[Projects](#projects) · [Media](#media) · [Layers](#layers) · [Timeline](#timeline) · [Sound](#sound) · [Animation](#animation) · [Controllers](#controllers) · [Effects](#effects) · [Playback](#playback) · [Export](#export) · [AI editing](#ai-editing) · [Shortcuts](editing.md#keyboard-shortcuts)

## Make a first title

1. Press **+**, choose **16:9**, **1080p**, **30 fps** and a dark background. Create the project and tap its title to rename it.
2. At the start, use **Add → Text**. Type a short word, pick a light color and confirm. Select the word and open **Move & Transform**.
3. Move the word left of center. Choose **X** and set a diamond. Advance 15 frames, move the word to the center and check that the second diamond is present. Add it if needed.
4. Scrub between the keys. Open the curve control and bend the curve so the word arrives gently. Press Play from the beginning. At 30 fps the move lasts half a second.
5. Open **Export & Share → Video**. Review the result and press **Save**. Export a **Project ZIP** too if someone else will change the title.

## Projects

- **Home** has a guided lesson and sample project. Open **Tutorials** for help. **Templates** has a clean empty catalog, preserves saved copies, and supports Project ZIP upload. **Home** links to the official Exocore website and social channels.
- For a custom composition, choose the pencil in the size row. For a clip-sized canvas use **Auto from photo or video**. Turn off **Add as the first layer** to copy only its dimensions. In the editor the gear changes project settings, including background and frame rate.
- In **Projects**, search by title. Open the card menu to rename or duplicate. Duplicate before trying a different cut. The library thumbnail is simplified. Open the project to judge the finished frame.
- To clean up, hold a project, check the names and choose **Delete → Move to Trash**. In **Projects → Trash**, select the project and choose **Restore**. **Delete forever** permanently removes the selected project and its bundled assets.
- In Home settings choose **Light**, **Dark** or **System**, reduce Home motion, set the default layer duration and choose audio resampling quality. Use **Check for updates** to check GitHub. The preferences stay on this device.

## Media

| Goal | How to do it |
| --- | --- |
| Add photos or footage | Move to the desired start, open **Add → Media → Files** and use the system picker. **View All** shows files available in the current session. Try H.264 MP4 for video. |
| Loop a GIF | Import the animated GIF as media. Drag its right trim handle past one cycle and preview across the join. |
| Add music | Choose **Add → Audio → Files**, pick an MP3 or AAC in M4A, then move its clip to the cue. |
| Separate a soundtrack | Select a video containing AAC and use **⋯ → Extract Audio**. This creates a synchronized audio row and mutes the original video sound. A silent file needs a separate recording. |
| Bring a font | Select text, open its font picker and choose **Import font**. Pick a TTF or OTF up to 12 MiB. Check font sharing rights before exporting a ZIP. |
| Resume another device's work | Choose **Upload ZIP** and select a project archive. The editor creates a new copy. Keep the XML and asset folders together. |

If a file fails to open, try one file at a time, below 20 MiB per selection. Shorten a long recording if the editor reports a decoded audio memory limit. See [import and file settings](editing.md#start-a-project-from-a-file).

## Layers

Tap the artwork or its timeline row. Use the eye to hide or show it. Drag the canvas handles to change the artwork. The chevrons on the timeline change its duration. To zoom the workspace, use **+** and **−** on the preview toolbar. Pinching with a layer selected resizes that layer.

### Draw and style

- **Shape** adds a geometric layer. In **Edit Shape**, lock the aspect ratio to resize proportionally or unlock it to adjust width and height separately.
- **Vector Drawing** places editable points. Tap the canvas or position the next point with the pad. Select a numbered point to move it, edit X and Y, smooth the contour or remove a point. Use **Add Contour** for a second outline. Use the point diamond to animate the path.
- **Freehand Drawing** records strokes on the canvas. Pick a stroke size and color, draw, then undo any unwanted stroke before leaving drawing mode.
- **Text** keeps words editable. Set the font, size and alignment in the text editor. For animated tracking or word gaps apply **Text Spacing**. For a hinged entrance or solid letters see [Animate 3D type](editing.md#animate-3d-type).
- **Color & Fill** changes the interior. Try a solid color first, then choose **Gradient** and adjust its colors and direction. Use an image fill to put a picture inside a shape.
- **Border & Shadow** adds an outline and depth. Switch **Stroke** on, choose width and color, then change **Start** and **End** to trim the visible outline. Adjust the shadow offset and softness against a contrasting background.
- **Blending & Opacity** combines the layer with what is below it. Place two overlapping layers, select the upper one, lower opacity and try a blend mode. Return to Normal and full opacity to remove the mix.
- To reuse a style choose **Layer Options → Save Preset**, select a destination layer, then open **Presets** and apply the saved preset.

### Organize a stack

Hold a thumbnail or eye for about 0.4 seconds, then swipe through rows. While selecting, the eye column changes membership. **Shift + M** also toggles multi-select. Use **Alignment & Distribution** to line up artwork or space it evenly. Drag a row's grip vertically to change which layer covers the other.

Use the layer menu to copy, paste or duplicate. Split a clip to edit its halves separately. **Undo** reverses the last committed edit. **Redo** reapplies it.

| When you want to… | Choose… |
| --- | --- |
| Move several layers as one | **Group**, then transform the group. Choose **Edit Group** to work inside it. Back returns to the outer timeline. Use **Ungroup** to separate the contents. |
| Build a nested scene | **Add → Object → Empty Group**. Enter the group and add its layers there. |
| Reveal part of a picture | Put a shape above the picture, select both and choose **Group & Mask**. Move the shape inside the group to change the visible area. |
| Cut a hole | Use the same selection with **Group & Exclude**. Check the result against a colored background. |
| Keep separate timeline rows with shared movement | Link the layers to a [Null](#controllers). |

## Timeline

Swipe horizontally on the ruler or empty rows. On mobile, swiping over a clip also scrubs. The playhead stays centered. Swipe vertically to find a row. Tap the timecode to mark a beat. Tap it again at the same frame to remove the flag. Use **Ctrl + Left / Right** to visit adjacent markers. Right-click or hold the ruler away from the timestamp for frame steps and snapping. Set the snap distance in pixels, then approach a marker, layer edge or playhead. Hold **Alt** to bypass snapping for a precise drag.

| Gesture or command | What changes |
| --- | --- |
| On mobile, hold the clip for **0.5 seconds** until **Drag to move** appears, then drag horizontally. With a desktop mouse, drag directly. | Both boundaries and the keys move together. |
| Drag a left or right chevron | Only that edge moves. Video and audio respect available source material. |
| Trim start or end to playhead | The opposite edge stays in place. |
| Move start or end to playhead | The duration stays the same. |
| Split at playhead, **Ctrl + B** | A cut inside the layer creates two editable portions. |

Watch **Start**, **End**, **Duration**, source **In** and **Out**, and **Change** during a drag. End is exclusive. A clip starting at frame 10 and ending at 40 appears on frames 10 through 39. A selected clip can be outside the current frame. Scrub back inside it to see its handles. [More timing gestures](editing.md#edit-layer-timing)

## Sound

Play the soundtrack and tap the timestamp on beats. Scrub to a waveform peak and step one frame at a time to refine the cue. Align each visual cut with a marker. Play across the join before the next trim.

Open the speaker control for **Audio Volume** or mute. To fade in, set a volume key at zero at the start and a second at the desired level a few frames later. Reverse the values for a fade out. For several tracks, lower music under speech and listen to the combined result. Select the speed control for **Time Remapping**. Try 0.5× or 2×, then check the last visible frame and sync. **Reset 1.00x** restores normal speed.

## Animation

**Move & Transform** has position, rotation, size and skew. Use the pad to move, tap a number for precision and use the aspect lock to keep proportions. Choose a channel to key one property independently. Use **Reset** for the current transform or all transforms.

1. Set a first diamond at the starting value. Move the playhead inside the same layer and set a second value and key.
2. Scrub between them. Open the easing control and adjust the handles between adjacent keys. Use a straight line for constant motion, a flatter ending to slow down, or Hold where offered for a sudden change.
3. Use **Copy Curve** and **Paste Curve** to match another segment. **Paste to all segments** repeats that timing across the track.
4. To retime several keys, open **More → Edit Keyframes**, choose the channel or **All**, tap the desired frame numbers and use **Drag to shift** or **±1f**. For a second occurrence, scrub to a free span and choose **Duplicate here**. Leave room for every key inside the layer. Finish with **Done**.

## Controllers

**Nulls** move linked layers without adding visible artwork. **Cameras** change the viewpoint of the scene. A group keeps its contents together in a nested timeline.

1. Select two visible layers and choose the linked circles → **+ New Null parent**. Alternatively select an existing Null and choose **Link layers**. Check the children that should follow it. Use **Parent layer** to give the controller its own parent.
2. Select the Null. Set two different position keys. To move in depth tap **Z** on the pad, swipe up to move away or down to approach. X and Y return to panning.
3. Press **Null ▶** with the controller or its child selected. **Solo** hides unrelated artwork. Hold **Before** to compare the same frame without this controller's motion, then release. **Replay** starts at its first transform key when it has two distinct key times. Otherwise the linked artwork sets the range.
4. To inspect a different rig, select its Null. Choose **Select linked layers** to find its children. Exit with **Null ▶**, Escape or Android Back. Solo has no effect on the export.
5. For a camera shot, add a camera from **Object**, key its transform and switch on **Active Camera View**. Link the camera to a Null for a separate tracking move. Check the active camera before export.

Try the [three-card depth exercise](editing.md#try-a-linked-animation) to combine two controllers.

## Effects

Select a layer and choose **Effects → Add Effect**. Search by name or open a category. Look at the moving tile, read the description and choose a compatible preset. The star saves favorites. Test on a frame where the layer is visible.

Choose **Try on layer** in an effect's details to render the current composition with the selected effect. For a specific preset, tap the eye on its thumbnail. Use **Before** and **After** to compare the same playhead frame. **Cancel** leaves your project unchanged. **Apply** commits the setting. This comparison uses a smaller frame for speed. If it shows no change, check the layer's timing, the source, and the preset values. An audio-only effect has no visual comparison.

Starting with the 0.8.0 public installers, WebP previews appear automatically when you open the browser. Animated previews play while visible when memory permits. Single-frame images stay still. With the pack active, effects without a matching WebP appear by name in the ExoMotion list below the grid. Open a compatible effect and choose **Try on layer** to check it on your artwork.

- For soft focus on a photo, add **Box Blur**. Compare Strength 0 with 0.15. Key it back to zero to bring the image into focus.
- For exposure correction, select an image or video, apply **Exposure / Gamma** and adjust one control at a time. Check shadows and highlights separately.
- For a moving title, animate position first, then try **Motion Blur**. Compare a frame during motion with a stationary frame.
- Expand a parameter to edit its value. For animatable controls use the diamond and the previous and next key arrows. Reorder with **Move Up** or **Move Down** and toggle an effect to check what it contributes.
- Use **Copy settings & keys** and **Paste settings & keys** on matching effects. **Duplicate effect**, **Reset effect**, **Reset parameter** and the trash icon let you try variants and remove unwanted changes.

The [effect directory](effects.md) lists the required input and controls for each entry. For experimental effects, check a short export with your own footage before committing to a long render.

## Playback

Press Play or **Space** to play and pause. Playback stops on the last frame. Press **L** for looping. Use Home and End to jump to the first and last frames. On a phone, open preview tools at the right of the playback controls. On desktop use the left rail. Toggle the grid for alignment and use the zoom buttons to inspect edges.

Tap the quality label below **Null ▶**. **Auto** adapts during playback. For a 1920 × 1080 project, **Full** targets 1920 × 1080, **½** targets 960 × 540 and **¼** targets 480 × 270. Use quarter for heavy edits, then inspect details at full. The editor remembers your selection. The **Low Quality Preview** switch in Home settings selects **¼** when enabled and returns to **Auto** when turned off.

Quarter uses one sixteenth of the original canvas pixels at 1080p. Play a section with effects and check the resolution on the performance overlay. The interface and simple shapes may still look sharp. Canvas zoom changes the viewing size independently. Export uses its own resolution.

The green ruler segments indicate frames held in the preview cache. Blue shows the uncached span. Editing or changing the view can clear cached frames. In Home settings leave **Preview RAM budget** on Auto or select a size and adjust **Custom** in MiB. This controls preview storage. The app also needs memory for media, rendering and the interface.

## Custom sprite GIFs from template resources

Open an installed 2D pack in **Add → Template resources**. PNG, JPEG, WebP and BMP cards show **Add media** and **Select** in both Grid and List. Select an image to start a GIF sequence with that frame, or use **Select frames · Make GIF** to start empty. Tap additional still frames in playback order, adjust Speed, review the name and frame order, and choose **Create GIF** to insert the resulting animation as a media layer. Cancel returns to normal browsing without inserting the selected stills. Existing GIFs, video and audio retain their normal Add action.

## Export

Open **Export & Share** or press **Ctrl + E**. Choose MP4 for video with sound, GIF for silent animation or Project ZIP for editing later. Choose the available output settings and export. Use **Cancel** to stop a render. Scrub or play the result, then press **Save** for MP4 or GIF. An unchanged completed preview can be reused. Layer and output changes require a new render.

ZIP saves directly. On Android grant folder access to **DCIM/ExoMotion** when prompted. Desktop exports go to **exocore/ExoMotion/Exports** in your home folder. Back up a ZIP before changing Android builds or uninstalling. Debug and Release keep separate project libraries. See [storage, sharing and cache behavior](editing.md#export-a-video-gif-or-project-zip).

## AI editing

1. Open **MCP** on Home or in the editor. WS / WSS is selected by default for compatible clients. Choose HTTP for standard MCP connectors. Choose **Test MCP**, then **Copy URL** for a client on this device. **Copy docs** provides instructions for the running version.
2. For a trusted remote client start a temporary tunnel and copy the full private URL. Anyone with the link can access projects and assets. Keep it private and press **Stop tunnel** when done.
3. Ask the client to duplicate the intended project, inspect media and layers, then edit the copy. For example, ask it to add an editable title, animate it over 15 frames and return still previews at the start, middle and end.
4. Finish local drags or text entry to see incoming edits. If changes conflict choose **Open my edits as a copy** to preserve your work. **Discard and reload** replaces the draft.
5. Ask for a temporary MP4 to review motion or a ZIP to transfer the edit. Save your final render from the editor. Use the [tool directory](mcp-tools.md) or [worked MCP examples](../mcp/docs/guide.md) for more control.


## Working with 3D

Choose [Add → 3D](editing.md#import-a-3d-model) to import a model, edit a scene or extrude text. Import [Roblox places and models](editing.md#import-a-roblox-scene) as static, editable geometry. Use [Move & Transform](editing.md#animate-3d-type) to animate its rotation.

To change the preview memory budget, open Settings and tap **Custom limit** to enter MiB or drag the value. Select **Auto** to restore device-based budgeting. This soft threshold controls cache pressure. It cannot reserve RAM or change the hardware clock speed.


### ElevenLabs voice-over

Use saved, explicitly authorized local voice profiles to generate editable dialogue on the timeline and through MCP. [Setup, key storage, quota checks and supported tools](elevenlabs.md).


### Cinematic native 3D appearance

For editable native solid mesh scenes, Studio Light includes optional world-anchored directional cast shadows, screen-space contact shading, depth haze, warmth and vignette. Studio Color includes six per-part source-local procedural albedo patterns (wood, fabric, plaster, stone, grass, water). They are editable, deterministic, save with the scene, require no image payload, and use the same software scene renderer in preview and export. Older scenes default to the legacy look. The shadow map is bounded to at most 1 MiB and adaptively downsampled for large meshes; the existing 3D geometry limits remain unchanged. Picture planes still participate in native depth compositing, but do not cast shadows. Imported UV/PBR, weighted rigs, real liquid reflections, and full physical material shading are not implemented by these controls.

For round faces, eyes, cloth bodies and curved props, a native material can set `"smooth":true` to blend actual shared vertex lighting normals on parts up to 65,536 triangles. Set `amount:0` for pure smooth shading without a surface pattern. Manual Color → Surface pattern → Smooth mesh lighting uses the same control. Do not enable it indiscriminately on crisp furniture edges. Larger models still support ordinary flat/patterned materials; imported artistic UV/PBR and weighted skinning remain separate unsupported features.

### Keyed practical lights in editable 3D scenes

For a lantern, sign, monitor glow, sunlight cue, or other scene-local light event, set `scene3d_edit` action `practical_light` with settings: world position (XYZ −5…5 in scene units), RGB color bytes, radius 0.02…5, base power 0…2. It applies a real attenuated color fill using the native rendered camera depth and estimated facing on visible solid/image surfaces. It is not an emissive PBR material, does not cast local point-light shadows, and does not light unrelated separate timeline layers. The directional cinematic shadow map remains independent. Create a power key with another practical_light action using frame and power (absolute project frame). At most 600 editable power keys, interpolated with smooth cue transitions. Use neighboring keys for fast on/off. Set settings:null without frame or power to clear the light. The native Light panel exposes Practical color light, XYZ, color, radius, and key power at playhead.

Example actions for a lantern ignition (replace frame/position with actual shot values):
- `{"op":"practical_light","settings":{"position":[0.105,0.028,0.215],"color":[255,178,70],"radius":0.6,"power":0}}`
- `{"op":"practical_light","frame":100,"power":0}`
- `{"op":"practical_light","frame":108,"power":1.6}`

Inspect before/after at the same shot exposure and camera; ensure eyes/face remain readable and surfaces near the prop actually respond. Make a character recoil, anticipation, and reaction key timed to the light event, not merely a color change. Respect the user's requested audio policy.

### Advanced native shader finish

Optional native WGPU finishing uses real scene depth and explicitly marked HDR emitters, with depth-limited ambient occlusion, depth-aware focus blur, three-pass bloom, depth fog, bounded eight-step view-local unshadowed volume, ACES-inspired filmic mapping and vignette. The material stage provides object-local procedural normal/roughness fields, specular, Fresnel rim, artist scatter approximation, animated procedural caustics and emission. Two true planar receivers can mirror actual clipped solid geometry. Directional shadows include an optional nine-tap PCF spread. All controls persist in native editable meshes/scenes and are available from Studio Color/Light and the MCP tool catalog. GPU finish is opt-in and bounded at 1024×1024 native scene pixels, with an explicit failure report and native base fallback. Imported UV/PBR textures, physically simulated subsurface transport, multiple full-volume shadowed light bounces, and media-plane reflections are not provided by these approximations. See [Advanced shader direction](../mcp/skills/advanced_shaders.md). Upstream shader expressions are adapted from NoCodeHack Animation Engine under Apache-2.0; see third_party/nocodehack-animation-engine.
