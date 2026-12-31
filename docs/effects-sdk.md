# Open Effects SDK v1 (development)
Create a folder at `ExoMotion/effects/<folder>` with effect.json and WGSL files.
On desktop set EXOMOTION_EFFECTS_DIR to the user-selected authoritative directory, or use ~/ExoMotion/effects. Android stores custom effects in the application-owned Context.getFilesDir()/effects directory (normally /data/user/0/org.exocore.exomotion/files/effects). Both the editor and MCP service use this directory, not shared gallery storage. It is created automatically, requires no broad storage permission, and survives ordinary app updates. The companion template directory is Context.getFilesDir()/templates (desktop: ~/ExoMotion/templates or EXOMOTION_TEMPLATES_DIR).

When upgrading from a previous Android version, the existing SAF grant to /storage/emulated/0/exocore/ExoMotion/effects allows the app to copy validated legacy effects into its private library. If a grant is absent or invalid, choose **Copy legacy effects from shared storage** in the Effect Browser and select the dedicated old exocore tree. Each source is validated, staged, read back, and committed without overwriting a different private source. Original files are retained as a user-managed backup; the private directory is the sole authoritative active source. Conflicting/invalid sources remain in the legacy tree. Device runtime verification is pending. Export important effects to .exoplugins before uninstalling or clearing app data, which removes app-private files. The same applies to downloaded templates.
Use the public example effects in ExoMotion/effects. No recompilation is required for new effect code.
MCP: effect_sdk_get → effect_schema_get → effect_shader_api_get → effect_capabilities_get → effect_templates_list.
Send manifest and a map of WGSL filenames to shader text to effect_validate, then effect_preview and effect_benchmark.
Refine and re-run; use effect_create only once ready. It validates AND renders before installing source. effect_reload discovers external source changes.
Apply effect_apply using project/layer IDs; effect_parameter_set and effect_keyframe_set update real editable instances.
effect_export returns an editable .exoplugins package. effect_import accepts complete base64 ZIP data.
Updates are local-only, require the same permanent ID/folder and higher versionCode, and reject incompatible parameter changes. Source may be edited outside the editor on desktop. Android uses the built-in Effect Studio or explicit package export/import. No arbitrary path is accepted over MCP.
Direct Google Drive OAuth is not implemented. Android uses the system Open Document and Create Document pickers (which may include Google Drive); export under My Drive/ExoMotion/effects and share manually. No verified Drive API URL is returned.

Thumbnails: automatically rendered 160×100 lossless WebP; user-provided WebP/JPEG and legacy PNG accepted. Actual MCP preview images remain lossless PNG for pixel verification.
