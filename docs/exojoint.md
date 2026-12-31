# ExoJoint portable 2D character assembly (.exojoint)

An ExoJoint file is a declarative ZIP container that describes a **rigid editable native 2D cutout assembly**. It is not an executable plugin, arbitrary script, mesh skinning, inverse kinematics or automatic character segmentation. Original art stays in separate still WebP/PNG files. A portrait or unsegmented full-body reference may be stored honestly as `reference-only`, but it cannot compile as an articulated rig.

## File structure

```
lolo-isidro.exojoint
  manifest.json
  parts/torso.webp
  parts/head.webp
  parts/left-upper-arm.webp
  ...
  thumbnail.webp                 optional
```

Use regular sequential ZIP entries without explicit directory entries, symlinks, extra files, nested archives, ZIP64, encryption or multiple disks. Use ordinary stored/deflated compression. All declared image filenames must exactly match their stable part IDs. For deterministic packages, write `manifest.json` first, images in stable z-order, optional thumbnail last; use fixed ZIP timestamps and stable JSON formatting.

Example (hashes must be replaced with the real lowercase SHA-256 of each image):

```json
{
  "schemaVersion": 1,
  "kind": "rig2d",
  "id": "character/lolo-isidro",
  "name": "Lolo Isidro",
  "sourceSize": [1024, 1536],
  "parts": [
    {"id":"torso","parent":null,"zOrder":0,"file":"parts/torso.webp","sourceRect":[309,245,708,802],"pivot":[510,775],"sha256":"<64 lowercase hex>"},
    {"id":"head","parent":"torso","zOrder":1,"file":"parts/head.webp","sourceRect":[374,13,605,338],"pivot":[509,264],"sha256":"<64 lowercase hex>"}
  ],
  "poseFps": 24,
  "poses": [
    {"frame":0,"easing":"ease-in-out","joints":[{"id":"head","rotation":0}]},
    {"frame":24,"easing":"ease-in-out","joints":[{"id":"head","rotation":8}]}
  ]
}
```

- `sourceSize` is the original source canvas in pixels.
- `sourceRect` is `[left, top, right, bottom]`, half-open crop bounds in original source pixels; the embedded image dimensions must equal `[right-left, bottom-top]`.
- `pivot` is the hinge in original source pixel coordinates, within its crop (including edge). Right/down are positive.
- `zOrder` is contiguous, unique bottom-to-top order, 0 through part count minus one. Every part has its own stable, lowercase ID. Exactly one root has `parent:null`; all other parts name an existing parent in an acyclic connected tree.
- Optional thumbnail uses `{"file":"thumbnail.webp","size":[width,height],"sha256":"..."}`. Static WebP/PNG only.
- Optional poses use a declared integer `poseFps`. Frame numbers are strictly increasing and relative to the assembly start. Each animated joint/channel has a frame-zero key. `rotation` is degrees relative to neutral rest; `offsetPx` is an absolute offset relative to the rest position in original source units, and `scale` is the two-axis multiplier relative to the original cutout size. Omitted channels retain their own native animation. Keys are converted to the target timeline's frame rate; collapsed frames and keys outside the requested span are rejected, not rounded over each other.
- For `reference-only`, store exactly one root part ID `reference` with `parent:null`, `zOrder:0`, full-canvas crop, and a pivot inside the art; no poseFps or poses. An approved original portrait remains stored and viewable. Do not fabricate limbs or pretend it is articulated. A genuinely segmented, connected 2D cutout is a new `rig2d` package.

See [machine-readable manifest schema](exojoint.schema.json). Actual runtime validation additionally enforces ID/name/path correspondence, pixel and byte limits, dimensions, SHA-256, cycle checks and timing. V1 accepts packages up to 32 MiB compressed and expanded, up to 64 joints, parts up to 8 MiB each/4096px per side/16 megapixels, total part pixels up to 32 megapixels, manifest up to 256 KiB, thumbnail up to 2 MiB/2048px per side, and up to 128 pose frames/4096 joint changes. Invalid data never edits the active project.

## Native MCP workflow

1. `exojoint_schema_get` returns the public manifest schema and limits. `exojoint_list` lists saved private packages by stable ID; it does not decode every image.
2. Upload only the selected package with `media_upload` chunks of at most 384 KiB, initial filename ending in `.exojoint`, MIME `application/vnd.exomotion.exojoint+zip` (also supports `application/zip` or `application/octet-stream`). Use final upload ID. For a small package, `data_base64` is an alternative raw base64 input. A private saved package uses `saved_id`.
3. `exojoint_validate` accepts exactly one of upload_id, data_base64 or saved_id. Read `compileSupported`, exact manifest ID, source size and joint count. It fully decodes real static image pixels and checks all hashes, but does not edit the project.
4. `exojoint_save` takes expected_id matching the validated manifest and upload_id or data_base64. Saves selected exact bytes immutably to `new/characters/<slug>/<slug>.exojoint`; Android path is underneath `org.exocore.exomotion/files/exocore/ExoMotion/Exocore-arts-animation/`, desktop under existing ExoMotion project storage. Same exact bytes are idempotent. To explicitly upgrade an existing reference-only character to a real segmented rig while retaining its stable ID, first validate the current saved package and provide its exact SHA-256 as replace_reference_sha256 together with the validated new upload. Only reference-only → rig2d is accepted, and the original exact reference ZIP is retained as a non-authoritative .reference-<sha256>.exojoint backup in the same private folder. Never overwrite a saved articulated rig; choose a new versioned ID for a new rig variation. Existing native story asset files and original art stay intact; no public Gallery indexing or forced downloads. App updates preserve private data; uninstall/clear data removes it.
5. `exojoint_compile` takes exact current project_id, selected source, optional revision, start_frame and exclusive end_frame, center in normalized composition coordinates, and uniform scale multiplier (default fits source canvas inside project, centered). It creates real native image layers with the correctly preserved original source proportions, applies native pivots/parent hierarchy, and writes optional native transform keys. `validate_only:true` assembles and validates the full temporary native project without saving any layers. An actual compile commits once after exact project/revision check. No false success for reference-only or partial assembly.
6. Read `rig2d_get` and `project_preview` at meaningful frames to inspect results. Change actual named joints using `rig2d_pose`; use `rig2d_save` and `rig2d_add` for native saved elements in compatible projects, or recompile a private saved .exojoint in another canvas. The portable original remains unchanged.

Keep the established character face and authored appearance. Before a new story read the private character and series libraries; save every newly approved creation. Never publish unapproved art.

### Native motion presets
In the editor, expand the Insert Tools Rig header, select a part of an existing rigid character, and open **2D character animation → Motion presets**. Choose the target joint, frame span and strength. The preset authors real local transform keys. The matching MCP endpoint is `rig2d_motion` (see `mcp/skills/rig2d.md`). It rejects conflicting existing keys and intervals bracketed by authored keys on the affected channel. The human panel uses frame-rate-scaled auto durations (0.2 seconds for blink; one second for other presets) or a custom frame span. It does not automatically segment a portrait or infer facial anatomy. Use separately authored eye/lid and mouth artwork for expressive face animation.
