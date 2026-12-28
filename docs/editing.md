# Editing in ExoMotion

## Home and project library

On the **Projects** page, swipe the Templates row above **Your projects** or choose **View all** to browse the presets. The row hides during search and selection.

To manage projects, choose **Select**, hold a project on touchscreens, or Ctrl/Cmd-click a card on desktop. Pick individual projects or use **Select all** to select the current results. Changing the search removes hidden projects from the selection. Choose **Delete** (or **Delete all** for the full list), review the count and project names, then choose **Move to Trash**. Use **Projects → Trash → Select → Restore** to recover projects. To permanently delete a project, select one item in **Projects → Trash**, choose **Delete forever**, review the name and confirm. This also erases its bundled assets. A project menu also offers **Rename** and **Duplicate**.

Home has a guided eight-step lesson and an editable sample. Opening a preset in **Templates** creates a project copy. Use **Upload ZIP** to import an ExoMotion project archive. Open saved projects directly from the library. The library cards use simplified vector sketches, so open the editor to check media, typography and effects.

The phone layout uses the bottom tabs and a central create button. Wider screens use a sidebar and the N shortcut for creation. Use **Settings → Reduce Home motion** to stop the animated artwork.

ExoMotion remembers your theme, Home motion, preview quality, default layer
duration and audio resampling choices across restarts. These preferences
live in `settings.json` in the project library. They apply across projects
and stay on the device when you share a project ZIP.

## Start a project from a file

1. Choose **New Project → Auto from photo or video** and pick a file.
   ExoMotion reads the pixel dimensions. Keep **Add as the first layer**
   checked to include the file in the timeline. Clear it to use the size alone.
2. Tap the title in the editor to rename it. Use the gear to change the
   resolution, aspect ratio, frame rate and background.
3. Use **Add → Media → Files** or **Add → Audio → Files** for the system
   picker. **View All** browses the media available to this editor session.
   The app does not scan your device. Choose H.264 MP4 for video and AAC in
   M4A or MP3 for music. Keep imports under 20 MiB per selection.
4. Select a video with an AAC track and choose **⋯ → Extract Audio**.
   This places the audio on a separate row at the same time and mutes the
   video's sound. Use the speaker button on the new row to adjust volume.
5. Select a text layer and open the font list. **Import font** accepts
   TTF or OTF up to 12 MiB. Check redistribution rights before sharing.

## Preview on a slower device

On desktop, use the left toolbar. On a phone, tap the preview tools icon at
the right end of the playback controls to open the right toolbar. Tap the
quality label below **Null ▶**. **Auto** adjusts detail
during playback. Choose **Full**, **½** or **¼** to set the target manually.
For a 1920 × 1080 project, **¼** targets 480 × 270 for video decoding and
raster effects. Text and controls in the editor stay readable. The selection
is saved on this device and does not change the exported resolution.

Tap an object on the canvas to select it. Spread two fingers to enlarge
the selected layer or pinch to shrink it. Use **+** and **−** on the toolbar
to zoom the canvas.

## Animate 3D type

Select text, a shape, an image, or a video. Open **Move & Transform → Rotation → 3D Rotation**. Try **Angle**, then move **Tilt X** up or **Turn Y** sideways. **Roll Z** turns the artwork in its own plane. For a full turn, set **Turn Y** to 0° on the first key and 360° on the last key. **Lens** increases perspective. Choose **Front** to face the viewer again. At exactly 90° a flat title can become invisible.

To animate a turn, choose **Angle** and tap the keyframe diamond. Move the playhead forward, tap the diamond again and choose **Front**. Open the graph to change the easing. The channel strip appears in the graph and keyframe editor. The main panel keeps the four transform tools at the right edge. Older projects can still render their 3D effects.

To stagger the letters, put each on its own text layer and offset the rotation
keys by three frames per letter. Select the letters together and choose
**+ New Null parent** in the linked circles menu. Animate the Null for the
whole word's movement. Tap **Null ▶** to check the result without guides.

## Import a 3D model

Open a project and choose **+ Add → 3D**. On a phone, the plus button is at the bottom of the timeline. On desktop, the 3D tab is in the right rail.

1. Choose **Import model** and select one file. The picker also accepts the companion files listed below. Choose **3D Scene** for a starter cube or **3D Text** for raised letters.
2. Drag the background to orbit. Pinch or use **− / +** to zoom. Pan with two fingers or the middle mouse button. Tap **Perspective** to inspect the front, back, sides, top or bottom. **Grid** and **X-ray** are workspace guides.
3. Tap a visible part or pick it in **Objects**. On a wide screen, **Scene collection** lists the parts and their visibility. Choose **Move**, **Rotate** or **Scale** and drag a colored axis handle. Tap a number for a precise value. **Color** changes just that part. **Light** controls the whole scene. Use **Show** in the object list to recover a hidden part.
4. Use **+ Add** to bring in another model, cube or title. For a title, choose **Text**, enter up to 32 characters and adjust **Depth**. Each new object starts at the scene origin. Move it to separate overlapping objects. Tap **Fit scene** to resize and reposition the visible parts together inside the square frame.
5. Choose **Use view** to transfer the current angle to the timeline. Zoom, pan, orthographic inspection and guides stay in the workspace. **Reset** returns to the last chosen angle. Tap **Done** to keep the scene as one editable layer or **Cancel** to discard the draft.
6. Select the layer and choose **Edit 3D scene** to change its parts. For animation, open **Move & Transform → Rotation** and keyframe the whole layer. For independent animation, import objects as separate timeline layers.

**3D preview quality** is saved on this device. Tap **3D · Auto** in the scene header or open **Move & Transform → Rotation → 3D Rotation**. Both controls share one setting. Global Preview Quality still controls the overall composition.

- **Auto** reduces scene detail during interaction and on constrained devices.
- **Full**, **½** and **¼** set the size of the 3D preview buffer relative to its full target. For example, a 720 × 720 scene uses 360 × 360 at ½ or 180 × 180 at ¼. Try ¼ when orbiting a complex model on a phone.
- The full scene target is capped at 720 pixels per side in Studio and 768 for timeline models. Memory pressure can lower these limits. For flat image layers in perspective, lower settings reduce mesh subdivisions. Text and vector paths keep their existing detail.
- Switching modes leaves the project, undo history and export settings unchanged.

| File | What to select |
| --- | --- |
| GLB | A self-contained triangle mesh with non-sparse vertices |
| glTF | Select the JSON and local .bin together on Android |
| OBJ | The model and an optional .mtl with the same base name |
| FBX | A file containing mesh geometry |
| BLEND | A trusted Blender file containing static meshes. See the limits below. |
| RBXL or RBXLX | A Roblox place. The importer uses visible parts in Workspace. |
| RBXM or RBXMX | A saved Roblox model, optionally accompanied by local OBJ or GLB meshes. |

Desktop uses Blender 4.3+ on PATH when available. Android and desktops without Blender use the native static mesh reader. It reads a subset of little-endian Blender layouts including 32-bit and 64-bit files, gzip and Zstandard compression. Save a copy with modifiers applied, parents cleared while preserving transforms, XYZ rotation and triangulated faces. For unsupported layouts, export a GLB from Blender.

Source files can be up to 16 MiB. The native Blender reader allows 32 MiB unpacked. A scene holds up to 256 objects and 20,000 triangles. ExoMotion stores normalized geometry and base colors in the project. Depth testing works within a scene. Separate model layers follow timeline order. Imported textures, material node graphs, rigs, source cameras and animation clips are outside this workflow.

### Import a Roblox scene

1. Save a [local place file](https://create.roblox.com/docs/projects/place-files) in Roblox Studio or save a selection as a model. To try it without Studio, use [Lookout.rbxl](../app/tests/fixtures/roblox/Lookout.rbxl).
2. In ExoMotion, choose **+ Add → 3D → Import model**. Select one place or model. The picker accepts a file named `.rblx` as an alias when it contains valid Roblox binary or XML data.
3. For a MeshPart called `Roof`, select your own `Roof.obj` or self-contained `Roof.glb` in the same selection. Match the name exactly. ExoMotion fits the mesh to the part size and applies the part color and world transform. Duplicate names share the same geometry. Reimport from the original file with companions if the scene reports missing meshes.
4. Inspect the parts in **Objects**, adjust their transforms or colors, then choose **Done**. Use **Edit 3D scene** to revise them later. Keyframe **Move & Transform → Rotation** to animate the assembled model.

The importer reads static blocks, balls, cylinders, wedges, corner wedges and corresponding basic mesh modifiers. Seats and trusses use block geometry. Fully transparent parts are omitted. Translucent parts are opaque. World transforms are already applied to nested parts. Above 256 visible parts, ExoMotion batches parts by nearest Model, so a batch is selected and edited together.

Keep the scene and companions within 16 MiB combined. The importer limits binary data to 32 MiB unpacked, XML to 200,000 nodes, and the scene to 16,384 instances, 256 editable objects and 20,000 triangles. For large maps, save a smaller selection. Scripts never run and no Roblox asset URLs are fetched. Terrain, textures, rig joints, character clips and Roblox camera tracks are excluded. For unions or external mesh assets, provide matching local geometry.

## Resize and place marks

Drag a middle handle to change only width or height while the opposite edge stays put. Drag a corner to scale both dimensions. Use the chain control under **Scale** to link or unlink the aspect ratio. Swipe the scale and skew rulers for fine changes.

Tap the timecode to add a small red flag. Tap again on the same frame to remove it. Undo restores the previous marker state. A swipe across the timestamp scrubs.

## Keyboard shortcuts

Press **F1** in the editor to see the shortcut list. Text fields keep their normal
typing and selection shortcuts. Finish an active drag or close an open dialog
before using a shortcut.

| Keys | Action |
| --- | --- |
| Space | Play or pause. At the last frame, play starts again from the beginning. |
| L | Toggle looping. Playback stops on the last visible frame by default. |
| Home / End | First / last frame |
| Left / Right | Step one frame, or ten frames with Shift |
| M | Add or remove a marker on the displayed frame |
| Ctrl + Left / Right | Previous / next marker |
| Shift + M | Toggle multi-select |
| Ctrl + Shift + A | Select all layers in the current group |
| Ctrl + Shift + N | Create a Null and parent the selection to it, or add a standalone Null |
| P / K | Position controls / toggle a keyframe |
| Ctrl + B / D | Split at the playhead / duplicate |
| Ctrl + G / Ctrl + Shift + G | Group / ungroup |
| Delete | Remove the selected layers |
| Ctrl + Z / Ctrl + Y | Undo / redo. Ctrl + Shift + Z also redoes. |
| Ctrl + A | MCP connections on Home and in the editor. Projects keeps Select All. |
| Ctrl + E | Export & Share |
| Ctrl + , | Project settings |

## Edit layer timing

Swipe horizontally on the ruler, an empty part of a row or the space below
the layers to scrub under the fixed playhead. The timeline follows your
finger between frames while the preview and timestamp use the nearest
frame. Clip names and effect badges move with the start of each clip.
Ruler ticks run from frame zero to the end of the last clip in the current
group. You can still scrub through any remaining project time.

A quick vertical swipe scrolls the layer list. Tap the timestamp to mark
the displayed frame.
Right-click or long-press the ruler outside the timestamp
for frame steps, snap distance and playhead actions. Left and Right arrow keys
also step one frame. Snapping is optional. Hold Alt to bypass it during a drag.

Hold the eye or thumbnail for 0.4 seconds, then swipe across rows to select
several layers. Start on a checked row to deselect layers. While multi-select
is active, tapping an eye changes selection and keeps visibility unchanged.

On a phone, drag the three-line grip at the right edge of a row up or down
to change the stacking order. If the grip is hidden, hold the clip or the
empty space beside it before dragging. This also works on desktop. Release
over the target row to commit the new order. Press Escape to cancel.

On mobile you can also swipe across a clip to scrub, even when it is selected.
To move the clip, hold its body still for **0.5 seconds**. When the bar fills
and **Drag to move** appears, drag horizontally without lifting your finger.
A swipe that started earlier stays a scrub until you lift your finger.
On desktop with a mouse, drag the clip body directly. Moving a clip moves
its keyframes with it. Drag either outer chevron on a selected clip to trim
or extend it without waiting.
The transport shows the start, exclusive end, duration, source in and out, and signed change during a drag.
A video or audio clip can reveal only available source material. Release to
commit one undo step, or press Escape to cancel. Scrubbing past the end keeps
the layer selected. The action row then offers extension or movement to the
playhead.

## Edit several keyframes

Open **Move & Transform**, choose a channel and tap **More** on the left
of the transform pad. Tap frame numbers or timeline diamonds to select keys.
Drag across the active clip or **Drag to shift** to move the selection. Use
**−1f** and **+1f** for single frames. To copy the selection, scrub the ruler
to the new start and tap **Duplicate here**. The keys keep their spacing
in frames and their outgoing curves. A collision or a destination outside
the clip cancels the whole edit. **Done** restores normal clip dragging.

For animated numeric effects, the arrow buttons beside a parameter jump
to its previous or next key. Their frame numbers start at the clip's beginning.

## Try a linked animation

Select **Add → Object → Null**. Select an artwork layer and open the linked
circles in the header to choose the Null as its parent. Select the Null
again and open **Move & Transform**. Choose X, add a diamond, move the
playhead, change X and add another diamond. Scrub between them or open the
curve button to adjust the timing. Use the three-dot menu on the graph to
copy a curve to a different segment. The Null controls its children and
stays invisible in the exported composition.

For a depth move, select the artwork together and choose **+ New Null parent**
in the same menu. The Null spans the project. On **All**, tap the Z number
to switch the pad to depth without changing keyframe tracks. Swipe up to
move farther away or down to move closer. Tap X or Y to pan again. Choose
the **Z** track instead for a separate depth curve.

Try three cards at Z +1300, +300 and −400. After linking them, key the Null
at −1300 and then at −300. Select that Null and add a second Null parent.
Key the second one from 0 to +700. Each card arrives in turn at Z 0.
Move the cards apart along X and pan the Null to center them. Artwork behind
the camera is hidden until it comes back into view. Use **Edit parent transform**
on a child or **Select linked layers** on the Null to navigate the chain.

You can also start from a Null. Tap the linked circles and use **Link layers**
to check or uncheck individual layers. A checkmark means that layer follows
this Null. Use **Parent layer** to link the Null to another controller.

Select a Null or one of its linked layers and tap **Null ▶**. The canvas
shows the composition with its background, other layers and active camera.
Use **Solo** to isolate just the linked artwork on gray. Hold **Before**
to check the contribution of the selected controller. The playhead stays
on the current frame when it falls within the preview range. To check another Null, select it
while the preview is on. Selecting a child uses its nearest Null.

Use **Play** to continue from the displayed frame or **Replay** to start
at the first transform key of the selected Null. Playback includes its
last key. With fewer than two distinct transform key times, replay covers
the linked layers' span. Both ranges are bounded by the Null and visible
linked layers. Loop repeats only that range.

Hold **Before** to pause and compare the same frame with that Null's
motion removed. Release to see the result. You can also scrub or adjust
X, Y and Z in Move & Transform while paused. The comparison never edits
the layers, bindings or keyframes. A new Null needs linked artwork and a
change in its transform to produce a visible difference.

Tap **Null ▶** again, press Escape, or use Android Back to return to
editing at the displayed frame. The preview hides guides. Export always
uses the active camera and ignores Solo. You can parent a camera to a
Null and animate its depth while keeping camera X and Y keys independent.
For a shared motion effect add Oscillate, Swing, Spin, Pulse Size, Auto
Shake, Random Displacement or Random Jitter to the Null.

## Save and transfer a project

On Android, each app stores projects in its own files directory under
`exocore/ExoMotion`. Transfer work between Debug and Release using a project ZIP.

The desktop app stores projects in `~/exocore/ExoMotion` on Linux or
`%USERPROFILE%\exocore\ExoMotion` on Windows. A new empty project
stays out of the library until it contains work. The first layer saves
the project as XML with embedded assets. If saving fails when you leave,
keep the editor open and retry after resolving the error.

Importing a ZIP creates a separate project with a new ID in a folder
based on the title. Keep its `project.xml` and asset folders together.

## Export a video, GIF or project ZIP

Open **Export & Share** and choose **Video** for MP4, **GIF** for silent
animation or **Project ZIP** for editable layers, keyframes, effects,
source media and fonts. The progress screen shows elapsed time and
estimates time left. **Cancel** stops an in-progress render.

For MP4 and GIF, review the result with **Play** or drag the scrubber.
Choose **Save** to keep a copy or **Close** to return to editing.
Project ZIP saves directly. MCP clients can request temporary renders for download.

- **Android** saves MP4, GIF and ZIP files in the public `DCIM/ExoMotion`
  folder. Android 10 and later ask for folder access on the first ZIP
  export. Android 9 asks on the first save of any format. Select
  `DCIM/ExoMotion` or its parent `DCIM` on primary storage, then choose
  **Use this folder** and allow access.
- **Desktop** saves files under `exocore/ExoMotion/Exports`.

After saving an MP4 or GIF, choose **Share → Show in file manager** to
find the export or **Share → Copy file path** to copy its location.

Reopening an unchanged export reuses its completed preview, including
after restarting the app. Layer edits, media, fonts, output dimensions,
frame rate and format affect reuse. Scrubbing and elapsed edit time do not.
The hidden `.export-preview` directory keeps up to three recent renders
within 512 MiB, retaining the latest alone if it exceeds this limit.
You can clear this folder with the editor closed to reclaim space.

## Live editing

Keep the native app open while an AI edits the active project. Home and the editor
refresh when the project changes. The header briefly shows the latest MCP action.
Rapid writes may appear together. Finishing a drag or text edit allows pending
updates to appear.

If another editor saves first, **Open my edits as a copy** keeps the local work in a separate project. **Discard and reload** drops that draft and loads the shared version. A full shared snapshot clears the previous local undo history. Projects in Trash stay recoverable until permanently deleted.
