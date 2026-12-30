# Open Effects SDK v1 (development)
Create a folder at `ExoMotion/effects/<folder>` with effect.json and WGSL files.
On desktop set EXOMOTION_EFFECTS_DIR to the user-selected authoritative directory, or use ~/ExoMotion/effects. Android selects exactly Internal storage/exocore/ExoMotion/effects using ACTION_OPEN_DOCUMENT_TREE and a persisted read/write grant. Both the editor and MCP service use that grant. Java source compiled; device runtime verification is pending.
Use the public example effects in ExoMotion/effects. No recompilation is required for new effect code.
MCP: effect_sdk_get → effect_schema_get → effect_shader_api_get → effect_capabilities_get → effect_templates_list.
Send manifest and a map of WGSL filenames to shader text to effect_validate, then effect_preview and effect_benchmark.
Refine and re-run; use effect_create only once ready. It validates AND renders before installing source. effect_reload discovers external source changes.
Apply effect_apply using project/layer IDs; effect_parameter_set and effect_keyframe_set update real editable instances.
effect_export returns an editable .exoplugins package. effect_import accepts complete base64 ZIP data.
Updates are local-only, require the same permanent ID/folder and higher versionCode, and reject incompatible parameter changes. Source may be edited outside the editor; no arbitrary path is accepted over MCP.
Direct Google Drive OAuth is not implemented. Android uses the system Open Document and Create Document pickers (which may include Google Drive); export under My Drive/ExoMotion/effects and share manually. No verified Drive API URL is returned.

Thumbnails: automatically rendered 160×100 lossless WebP; user-provided WebP/JPEG and legacy PNG accepted. Actual MCP preview images remain lossless PNG for pixel verification.
