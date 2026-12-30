# Keep reusable story characters and locations

Before creating new anime art or a new location, list existing private story assets. Respect the user's choice to reuse an existing asset or author a new one. Do not publish user-created assets to the public template catalog or fetch every repository.

```json
{"name":"story_asset_list","arguments":{"kind":"character"}}
{"name":"story_asset_list","arguments":{"kind":"location"}}
{"name":"story_asset_get","arguments":{"id":"character/lia"}}
```

Use the original persistent media receipt from media_upload/media_import (asset_id). To register an original image or silent MP4 as an editable native 3D plane without changing the active project:

```json
{"name":"story_asset_import","arguments":{"id":"character/lia","name":"Lia","asset_id":"MEDIA-ASSET-ID","description":"Original anime character artwork"}}
```

The same API accepts completed model upload_ids instead of asset_id to retain imported native/3D geometry and original model files. Use an authored thumbnail_asset_id when supplied, and source_asset_ids for extra pose images, mouth/face variants or reference art already saved through media uploads. All IDs are existing media receipts, not filesystem paths. Image-based assets get a small generated WebP thumbnail from their original pixels. Save a new asset with a new stable ID rather than overwriting a previous creation.

To save an already-edited native Studio scene or named group/part, first read scene3d_get for actual IDs and part indexes:

```json
{"name":"story_asset_save","arguments":{"id":"location/park","name":"Riverside Park","project_id":"PROJECT","layer_id":"SCENE"}}
```

This keeps the scene's editable native objects, descendant joints and animation tracks, with original embedded media sources. Optional part saves one native branch. Layer-camera alignment outside the model, main timeline audio/effects and markers belong to the project ZIP and are not included in an independent model asset.

To reuse in another story, confirm the intended project and then open the exact stable asset ID:

```json
{"name":"story_asset_open","arguments":{"id":"character/lia","project_id":"PROJECT","start_frame":0}}
```

Provide an existing native scene's layer_id to append to that scene; omit new-layer timing/name in that case. Re-read scene3d_list and scene3d_get after insertion. Model copies remain independently editable; the permanent saved asset is unchanged. A saved image/video plane is still a flat image/video in 3D space, not an automatic articulated 3D character rig. For rigid native joints and procedural geometry read the scene3d guide.

Use story_asset_restore_sources to restore exact original media IDs from private storage. Reuse those receipts with media3d_import or media_layer_add, including authored face/mouth/pose images; no need to upload duplicate data. Read story_asset_thumbnail if a preview is available, then inspect actual native rendered frames in the project.

```json
{"name":"story_asset_restore_sources","arguments":{"id":"character/lia"}}
{"name":"story_asset_thumbnail","arguments":{"id":"character/lia"}}
```

On Android these assets persist in app-private storage under `files/exocore/ExoMotion/Exocore-arts-animation/new/characters/` or `new/locations/`. They are not indexed by the public gallery. App updates preserve them; uninstall/clear app data removes them. Desktop uses the same relative structure under the local ExoMotion project data directory. Keep a separate backup if desired. Downloaded template packages are managed separately through template_list; their three-file format remains unchanged.

## Multi-part series continuity

Save every newly authorized character, pose collection and location with story_asset_import or story_asset_save before finishing the edit. For a multi-part series, call story_series_list and story_series_get first. Each prior part has an exact project ID, summary, ending scene, character/location IDs and next hook. Use project_resume with the selected prior episode's project ID to continue work; inspect its actual layers and render before editing. Never create a replacement project or overwrite an existing episode just because its name looks similar.

When a new completed episode is saved, record its actual project ID and continuity:

```json
{"name":"story_series_save","arguments":{"id":"lia-stories","title":"Lia Stories","part":1,"project_id":"PROJECT","summary":"Lia visits the park.","last_scene":"Lia reaches the bridge.","asset_ids":["character/lia","location/park"],"next_hook":"A new friend arrives."}}
```

For the next part, read story_series_get and include its exact current revision, with the next consecutive part number and that new part's independently saved project ID. Prior entries are immutable. Persist all newly authored approved assets under their real IDs and include them in asset_ids. If an exact project is missing or in Trash, ask the user which existing project to restore or resume; do not silently recreate it.
