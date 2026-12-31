# Portrait Rig

Portrait Rig is an ExoMotion-native non-destructive 2D texture deformation tool for a single still portrait. It is not a Cubism importer, a hidden-part segmentation model, 3D reconstruction, or automatic facial/video motion tracking.

## Workflow

1. Import a still PNG, JPEG or WebP image; select its layer and open **Portrait Rig** (or Insert → Rig → Portrait Rig).
2. Select **Create character**. The app estimates six editable source-image landmark positions using a bounded, lightweight local image heuristic. It duplicates the actual editable media layer and hides, rather than deletes, its source. The portrait is ready with optional automatic blink and breathing.
3. On **Controls**, drag the five labeled canvas nodes or the XY pad. Enable **Adjust points** to drag head, left eye, right eye, mouth, hair and body anchors directly on the source image. Reset and key the current pose at the playhead. Controls are actual local coordinate values, not merely artwork overlays.
4. **Poses** offers ten expressions. **Motion** applies nine timed sequences as editable pose keys on a free interval. A bracketed interval or conflicting authored keys is rejected. Wave/walk require a separate articulated cutout rig. **Video** explicitly reports that video facial transfer is unavailable. **Settings** provides automatic idle motion, refined expressions, reset and landmark guidance. Each tab uses a responsive native control board with meaningful vector icons and live state.
5. Save/export the editable project; a new build containing Portrait Rig is necessary to render its animation. Older versions do not animate the new portrait metadata.

The Mouth page has Open/Close buttons which author a key. Hair has independent follow-through and flex controls: the delayed spring-like response follows keyed head/body movement, then settles, identically on seek and export. The Body only preset changes only authored body position. For character-focused movement choose Settings → Outline character, tap a 3–48 point outline around the subject, and save. The motion fades inside the outline; the unselected source background is pinned. This is a manual region, not automatic segmentation.

The native viewport and native exporter both render the same bounded inverse texture mesh using original source pixels. Neutral deformation is visually identical to source. Refined expressions optionally produce up to three small transparent source-based closed-eye and closed-mouth patches, feathered onto the same mesh. These are persisted with the rig and regenerated after landmark adjustment. If nearby source samples are unsuitable, the original deformation remains available. No mandatory models, external services or downloads. Automatic point suggestions are approximate and may need manual corrections, especially where the face is obscured or the image has multiple subjects. Strong motions can stretch neighboring pixels; this does not create hidden anatomical detail.

## MCP

Read `skill_read(topic: portrait)`. Create, inspect, edit points, set pose keys, generate motions and set idle and refined-expression options using six `portrait_*` tools. Always confirm the exact active project ID and actual media layer ID. The tool returns `tracking_supported:false` until native tracking exists. Check real previews at multiple frames and export/reopen to verify.

## Timing

Saved pose keys are source-local seconds. Splitting and start trims rebase the source-time offset so moving/scrubbing the remaining portion does not reset the portrait animation. The timeline displays editable pose key diamonds. Undo uses the existing native snapshot system.
