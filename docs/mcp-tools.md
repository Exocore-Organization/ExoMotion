# MCP tool directory

[Connect an AI client](features.md#ai-editing) · [Examples and arguments](../mcp/docs/guide.md) · [Transfer files](../mcp/docs/transfer.md)

Use the native app’s **MCP → Test MCP** first. Ask the client to call `tools/list` for the exact tools available on its connection. The local catalog below includes operations restricted on a temporary tunnel. Never share the private link publicly.

Open the [editing skill index](../mcp/skills/SKILL.md) or call `skill_read` with topic `editing`. A client can list the available topics from the `skill_read` schema or through `resources/list`. To read one example, send this JSON-RPC request to the connected app.

```json
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"skill_read","arguments":{"topic":"null"}}}
```

For a title with a moving underline, start with [text](../mcp/skills/text.md) and [vector](../mcp/skills/vector.md). Use [Color & Fill](../mcp/skills/color_fill.md) and [Blending & Opacity](../mcp/skills/blending_opacity.md) for styling. Follow [Null](../mcp/skills/null.md) to animate both together. Inspect [effects](../mcp/skills/effects.md) at the same frame before and after the change, then check the [preview](../mcp/skills/preview.md). Each guide uses example IDs that the client must resolve against the open project.

Read `project_get` and `layer_list` before changing anything. Use the returned IDs. Check `media_list` for existing footage and audio before uploading. Use `project_duplicate` to work on a separate copy. Frame numbers start at zero and end frames are exclusive.

Use `editor_view` with `{"preview_3d_mode":"Quarter"}` for a lighter 3D Studio and 3D Rotation preview. Allowed values are `Auto`, `Full`, `Half` and `Quarter`. This device preference is independent of `preview_mode` and export resolution.

For a linked animation, use `layer_parent` to link artwork to a Null. Select it, then call `editor_view` with `{"null_preview":true,"null_solo":true}` to isolate its children in the editor. Set both flags to false to return. Set `preview_mode` to `Auto`, `Full`, `Half` or `Quarter` to change preview quality. Check the final composition separately with `project_preview`.

For an export, call `project_export`, poll `export_status`, read the chunks in order with `export_download`, then release the temporary file with `export_discard`.

Required inputs come from the local schema. A dash means there is no unconditional required field. Specific actions can still need parameters. Use `tools/list` for choices, optional fields and limits.

## Projects and templates

| Tool | Required inputs | How to use it |
| --- | --- | --- |
| `home_get` | — | List Home pages, project library, active ID and latest UI report. Filter titles and sort results. |
| `home_navigate` | `page` | Show a Home page in connected editors. Optional search, library section, settings, appearance and creation dialog. |
| `project_archive_import` | `data_url` | Open a portable project ZIP or ExoMotion XML as a new project. Use a complete base64 data URL. |
| `project_create` | `title`, `width`, `height`, `fps` | Create and activate a 16-second project. Set draft to true to hide it until its first layer or media is saved. |
| `project_duplicate` | — | Copy the active project to a new library ID and activate the copy. |
| `project_export` | `format` | Render a temporary MP4 with project audio, GIF or editable ZIP containing project.xml, embedded originals and fonts. Optional video width keeps aspect ratio. Desktop defaults to 444 on visible visual effects for color detail, otherwise 420. Request 420 for wider player support. Android uses 420. Poll export_status, then export_download. Replaces the previous MCP preview. |
| `project_get` | — | Read the active ExoMotion project and its editor layers. |
| `project_import` | `project` | Import project_get JSON under a fresh ID and activate it. Embed images, video, audio and fonts using data URLs. External file paths are rejected. |
| `project_list` | — | List projects, the active project ID and recoverable projects in trash. |
| `project_manage` | `action`, `ids` | Rename (requires title), duplicate, delete to Trash (trash), or restore projects by ID. Only after explicit user confirmation, delete_permanently removes one trashed project and its bundled assets. Repeat its exact ID as confirm_id. |
| `project_open` | `id` | Activate the library project by ID from project_list. |
| `project_preview` | — | Inspect the composition PNG without seeking. Optional compare_layer_id measures changed pixels with that layer’s effects bypassed in a second render, leaving the project intact. Read editing_hint when present. Use before and after an edit. Optional project_id guards against a project switch. Defaults to the current frame and a 720px longest side. |
| `project_set_title` | `title` | Set the active project title. |
| `project_settings` | — | Patch the active composition. Changing fps preserves duration in seconds unless duration_frames is given. |
| `skill_read` | — | Open the editing index or choose a topic such as `media`, `null`, `edit_group`, `vector`, `effects` or `preview`. |
| `template_list` | — | List official editable ZIP projects (currently empty). |

## Timeline and view

| Tool | Required inputs | How to use it |
| --- | --- | --- |
| `camera_settings` | — | Patch global camera, depth and fog options. Fog settings require RGB color, near and far distances. |
| `editor_get` | — | Read the active composition, markers in seconds, camera, presets, nested layer summaries and requested/observed UI. |
| `editor_view` | — | Open the active project and control the editor UI. Use one layer_id or a sibling layer_ids selection. For Browser use tab=browser and optional effect_type. |
| `frame_preview` | — | Render one frame as a PNG data URL without moving the playhead. Defaults to current frame, at most 1024px on the longest side. |
| `marker_add` | — | Add a red marker at frame or the playhead without replacing other markers. |
| `marker_remove` | — | Remove one red marker at frame or the playhead. |
| `scene_cut` | `project_id`, `layer_ids`, `start_frame`, `end_frame` | Finish one shot. Trim 1–32 existing sibling visuals to the same [start_frame,end_frame) inside their current spans. Default focus_in adds real animated boxblur to the first ID or effect_layer_id. Choose focus_out or clean for cuts with your own effects. group_name optionally groups contiguous siblings. Set marker to add a red start marker. Check project_preview at check_frame with compare_layer_id. |
| `timeline_markers` | `frames` | Replace all markers with project frame numbers. Use an empty array to clear. |
| `timeline_review` | — | Before delivery inspect visual layer spans, shot boundaries, gaps, markers and enabled preview-supported effects. Resolve unintended full-length stacks and verify FX using project_preview compare_layer_id. |
| `timeline_set_playhead` | `frame` | Set the active project playhead in frames. |

## Effects and assets

| Tool | Required inputs | How to use it |
| --- | --- | --- |
| `assets_list` | `category` | List installed effect and font assets by category. |
| `effect_favorite` | `effect_type`, `favorite` | Set a project favorite. Omit preset for standard settings. |
| `effect_get` | `effect_type` | Read a bundled effect's parameters, bounds, choices and preset codes. Optional layer_id sets preset timing. |
| `effect_inspect` | `path` | Read an installed effect definition by its relative JSON path. |
| `effect_list` | — | Search the bundled editor catalog by name, description or category ID. Returns purpose and preview capability. Filter preview_supported=true to choose visible effects. Page using offset and limit. |
| `layer_effect_add` | `layer_id`, `effect_type` | Apply catalog defaults or preset code. Reuses an existing instance of that effect on this layer. |
| `layer_effect_remove` | `layer_id`, `effect_id` | Remove an effect from a layer. |
| `layer_effect_update` | `layer_id`, `effect_id` | Patch one effect. Merge parameters and replace keyframes per parameter. Move with zero-based index. Use duplicate=true for a separate copy with its own ID. |

## Layers

| Tool | Required inputs | How to use it |
| --- | --- | --- |
| `layer_add` | `kind` | Insert above earlier shots. Defaults from playhead to project end. Supply start_frame and exclusive end_frame or finish each shot with scene_cut. Use shape with vector contours for vector drawing, drawing with strokes for freehand, text for titles, group for an empty group, null for a controller or camera. |
| `layer_align` | `layer_ids`, `alignment` | Align selected siblings or distribute at least three layers. |
| `layer_copy` | `layer_ids` | Copy and paste sibling layers above the stack, optionally placing the earliest start at frame. Returns new IDs. |
| `layer_cut` | `layer_ids`, `frame` | Cut and paste selected siblings at frame, preserving gaps, IDs, keyframes and source offsets. |
| `layer_delete` | `layer_id` | Delete a layer from the active project. |
| `layer_delete_many` | `layer_ids` | Delete sibling layers and descendants together. |
| `layer_duplicate` | `layer_id` | Duplicate a layer with a new ID. |
| `layer_get` | `layer_id` | Read all saved properties and keyframes of one layer, including a group child. |
| `layer_group` | `layer_ids` | Group sibling layers and return the new group. The default mode is normal. |
| `layer_list` | — | Return the nested timeline in display order, with layer IDs and effects. |
| `layer_locate` | `layer_id` | Get group path, zero-based row, frame interval, active status and transform. Use editor_view to focus. |
| `layer_move` | `layer_id`, `index` | Move within the current group to a zero-based final index. Index 0 is the top. |
| `layer_parent` | `layer_id`, `parent_id` | Bind to a controller. Use parent_id=null to detach. Cycles are rejected. |
| `layer_preset_apply` | `index`, `layer_ids` | Apply a layer style preset by zero-based index from editor_get. |
| `layer_preset_save` | `layer_ids` | Save selected layers to the project's layer presets. |
| `layer_select` | `layer_ids` | Select one or multiple sibling IDs in the connected editor. Returns a view revision. |
| `layer_split` | `layer_id` | Split at a project frame or the playhead, preserving media source offsets. |
| `layer_timing` | `layer_ids`, `action` | Apply the editor timing command to sibling layers. |
| `layer_trim` | `layer_id`, `action`, `frame` | Set one edge to a project frame, respecting source limits. Use move_start or move_end to keep duration. |
| `layer_ungroup` | `layer_id` | Dissolve a group and return its children to the parent timeline. |
| `layer_update` | `layer_id`, `properties` | Update persisted editor layer properties. Supports fill_mode gradient/media settings, stroke cap/join/trim, separate border settings, shadow, and opacity keyframes/easing. Allowed keys: z, skew_x, skew_y, aspect_lock, vector, strokes, pivot, text_style, custom_font (null clears an imported face), transform_keyframes, transform_easing, color_keyframes, speed_keyframes, speed_easing, volume_keyframes, volume_easing, name, shape, text, visible, position, scale, rotation, opacity, opacity_keyframes, opacity_easing, color, fill_mode, gradient_type, gradient_angle, gradient_stops, active_gradient_stop, fill_media_source, fill_media_name, fill_media_fit, blend_mode, stroke_enabled, stroke_color, stroke_width, stroke_cap, stroke_join, stroke_start, stroke_end, border_added, border_enabled, border_color, border_width, border_position, border_shadow_keyframes, border_shadow_easing, shadow_enabled, shadow_color, shadow_size, shadow_alpha, start_sec, end_sec, speed, volume, muted_audio. Numeric values and enums are validated. fill media sources must be built-in patterns or image data URLs. |

## Media and sound

| Tool | Required inputs | How to use it |
| --- | --- | --- |
| `audio_add` | `data_url`, `name` | Add an embedded AAC M4A or MP3 soundtrack at frame or the playhead. Send data:audio/mp4;base64,... or data:audio/mpeg;base64,..., up to 20 MiB. Use frame 0 for a whole song. |
| `audio_clip_add` | — | Insert MP3 or M4A, or extract the original AAC directly from a video MP4 without adding its picture. Use asset_id, upload_id or name plus data_url. For video already on the timeline use audio_extract. |
| `audio_extract` | `layer_id` | Extract the selected MP4’s original AAC to a separate synchronized layer and mute the source clip. Check media_list first. For a reference upload without a video layer use audio_track_add. |
| `audio_track_add` | — | Insert MP3 or M4A, or extract the original AAC directly from a video MP4 without adding its picture. Use asset_id, upload_id or name plus data_url. For video already on the timeline use audio_extract. |
| `font_add` | `name`, `layer_id`, `data_url` | Embed a TTF or OTF font up to 12 MiB and apply it to a text layer. Use data:font/ttf;base64,... or data:font/otf;base64,... |
| `font_upload` | `layer_id` | Apply an uploaded TTF or OTF to a text layer. Use upload_id or name plus data_url. |
| `image_add` | `data_url`, `name` | Embed a PNG, JPEG, WebP or BMP as a media layer. For motion design import individual assets only. Build the layout and text with layer_add. Use a base64 image data URL, up to 20 MiB decoded. |
| `media_action` | `layer_id`, `action` | Apply a media layer command. For clipping, place the source above a stencil. save_element keeps the original project active. |
| `media_import` | `name`, `data_url` | Upload a base64 data URL. Completed media are saved in Media and report asset_id and has_audio. Insert separately. Fonts are staged temporarily. Use media_upload for larger files. |
| `media_layer_add` | — | Insert an uploaded image, MP4 or soundtrack into the active project at frame or the playhead. Use asset_id, upload_id or name plus data_url. |
| `media_list` | — | Check before editing. Reports has_audio on originals, clip timing, mute flags, layer sources and fonts. For originals use project_export with format zip and this project_id. |
| `media_upload` | `data_base64`, `offset` | Stage a chunk up to 384 KiB, independently encoded in base64. First chunk requires name, mime and total bytes. Continue with upload_id at next_offset. At complete, check has_audio, keep the permanent media asset_id and insert separately. |
| `video_add` | `data_url`, `name` | Add an embedded MP4 at the playhead, with sound if available. Use data:video/mp4;base64,..., up to 20 MiB. |

## Downloads

| Tool | Required inputs | How to use it |
| --- | --- | --- |
| `export_discard` | `id` | Cancel a running review render or release a completed temporary download. |
| `export_download` | `id` | Read one base64 chunk of a completed render. Start at byte 0. Decode data_base64 and continue at next_offset until eof. ZIP chunks must be read in order and the final chunk releases the ZIP. |
| `export_status` | `id` | Poll a temporary project_export handle until progress reaches 100. |

## Native 3D Studio

Start with the [Studio walkthrough](../mcp/skills/scene3d.md). See [validation results](mcp-studio-validation.md) for tested workflows and device limits. The scene is a real timeline layer. Use the existing layer tools to duplicate, trim or remove it. The camera inside a scene is separate from the composition camera. For the native Add tab use `editor_view` with `add_tab` set to `scene`. To open a saved scene in an idle editor send its layer_id and `open_studio:true`. The editor reports `studio_open` in its observed state.

| Tool | Required inputs | How to use it |
| --- | --- | --- |
| `import_capabilities_get` | — | Read current platform, RAM and disk availability, supported formats, limits and actions. |
| `model_upload_status` | upload_id | Check bytes received or request removal of a temporary upload with cancel. |
| `model_preflight` | upload_ids | Check a staged model and its companion files. The result describes geometry and omitted features. |
| `model_import` | project_id, upload_ids | Create a scene or append to layer_id. Supply optional animation actions in the same write. |
| `model_import_status` | job_id | Check a background job, read its result or request cancellation. |
| `model_export_exomodel` | project_id, layer_id | Read the temporary native model with export_download, optionally selecting a part and descendants. |
| `model_library_list` | — | Find native seeds and saved models. |
| `model_library_save` | project_id, layer_id, model | Save a named copy in My Models. Existing names are protected. |
| `model_library_open` | project_id, model | Insert a saved model as an editable copy or append to layer_id. |
| `scene3d_create` | project_id | Start from a character, cube or your own mesh, outline or text. |
| `scene3d_list` | project_id | Read scene IDs, geometry counts and the active revision. |
| `scene3d_get` | project_id, layer_id | Inspect a frame, object hierarchy, markers and camera. Supply part for its object keys and world bounds. import_normalization identifies the first glTF metric anchor when available. |
| `scene3d_edit` | project_id, layer_id, actions | Apply a single ordered batch. Set validate_only to inspect a proposed change without saving. |
| `scene3d_history` | project_id, revision, action | Undo or redo a recent Studio write in this server session. |
| `media3d_import` | project_id, layer_id, one asset_id or upload_id | Add an image, animated GIF or silent MP4 plane. Add audio separately on the main timeline. |
| `project_contact_sheet` | project_id, frames | Inspect a native PNG of up to twelve frames in row order. |

### Current boundaries

Studio edits commit to the saved project in one batch. A desktop or Android user owns any open local draft. Finish that draft before remote editing. The server cannot take over the local draft, its live orbit, X-ray overlay or undo stack. Use project_preview and project_contact_sheet to see the rendered composition. Use a project ZIP to preserve the composition and layer camera.

The native character uses rigid parts. There is no weighted rig, IK, clip conversion, physics or facial animation import. Use the transform and key actions for poses and letter motion. There is no automatic simplification, texture conversion, PBR lighting, remote model library rename or deletion, cross-tool transaction or general-purpose job queue. Preview controls affect the connected editor. Export uses the requested output size.


### ElevenLabs voice-over

Use saved, explicitly authorized local voice profiles to generate editable dialogue on the timeline and through MCP. [Setup, key storage, quota checks and supported tools](elevenlabs.md).
