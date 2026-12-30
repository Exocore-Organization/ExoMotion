# Compile a real portable 2D cutout into the native editor

Choose only the user's selected existing character. Read the private `exojoint_list` and `story_asset_list` first; if the user says continue an existing episode, read `story_series_get` and use the exact prior project ID with project_resume. Do not create a replacement project. A reference-only portrait is **not** a rig. Do not invent segmentation or claim it is compiled; use it as ordinary still media until real separate body parts are available.

```json
{"name":"exojoint_schema_get","arguments":{}}
{"name":"exojoint_list","arguments":{}}
{"name":"exojoint_validate","arguments":{"upload_id":"UPLOAD-ID"}}
```

For a new approved real cutout, create a declarative .exojoint ZIP with root manifest.json and separate part WebP/PNG files. Use stable part IDs, source crop rectangles, exact source-pixel pivots, parent joints, bottom-to-top draw order, each image's SHA-256 and optional motion keys with frame-zero baselines. The schema and current capability limits explain the exact format. Upload selected package bytes using ordinary media_upload chunks, initial filename ending .exojoint and MIME application/vnd.exomotion.exojoint+zip. Complete the upload before validating. The guide's UPLOAD-ID and PROJECT are placeholders; obtain actual IDs, never send literal examples.

Use the validated manifest ID to save the exact new creation for later stories:

```json
{"name":"exojoint_save","arguments":{"expected_id":"character/lolo-isidro","upload_id":"UPLOAD-ID"}}
```

This is private app storage, not a public Gallery upload. A reference-only save is okay as an original reference, but compilation must return an actionable error unless real connected cutout joints exist. When real segmentation is approved later, validate the saved reference and explicitly use its exact current sha256 as replace_reference_sha256 in exojoint_save with the new same-ID rig package. This safely upgrades only a reference-only file and keeps its exact original reference backup. Existing articulated rigs cannot be overwritten.

After verifying compileSupported=true, use the exact active project ID and the selected saved package:

```json
{"name":"exojoint_compile","arguments":{"project_id":"PROJECT","saved_id":"character/lolo-isidro","start_frame":0,"validate_only":true}}
{"name":"exojoint_compile","arguments":{"project_id":"PROJECT","saved_id":"character/lolo-isidro","start_frame":0}}
```

Only the second call commits the complete native assembly; the first checks full geometry, hierarchy, pixel pivots, pose timing, target project bounds and serialized project limits with no edits. A package may instead be compiled directly from upload_id or data_base64. Use returned rig_id and actual named joints with rig2d_get and rig2d_pose. Render real project_preview images at rest and animated pose frames, and inspect the appearance. Save a native reusable copy with rig2d_save, or reuse the exact private .exojoint in another composition by saved_id. For multi-part storytelling preserve new approved asset IDs and the exact episode project ID in story_series_save; do not invent prior episodes, overwrite them, or lose source art.
