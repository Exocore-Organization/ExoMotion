# Reusable private story assets

ExoMotion's native story library retains explicitly saved characters and locations outside the public template gallery. Android uses the app-private directory:

```
org.exocore.exomotion/files/exocore/ExoMotion/Exocore-arts-animation/new/
  characters/
    lia/
      asset.json
      asset.exomodel
      thumbnail.webp
      sources/
        <original SHA-256>.webp
      authored/
        source-01
  locations/
    riverside-park/
      asset.json
      asset.exomodel
      ...
```

Desktop uses the identical relative structure beneath the native ExoMotion projects data root (typically `~/exocore/ExoMotion/`). This path is not exposed through arbitrary filesystem APIs. The app creates the directories itself. Private assets survive normal app updates; clearing app data or uninstalling Android removes them. Export/back up your editable story projects as needed.

Stable IDs are `character/<slug>` or `location/<slug>` with lowercase ASCII letters/digits, internal hyphens/underscores, and at most 80 slug characters. Neither downloaded public templates nor another user's files are enumerated. Existing IDs never overwrite; use a new ID for the next authored variation. The catalog supports up to 512 assets per kind and pages in a stable sorted order. Each package is limited to 128 MiB, including the native model (up to 64 MiB), original media, original model uploads and optional preview. Original image/video receipts use existing SHA-256 MIME-based IDs. The saved native model keeps embedded media and geometry, object tracks and hierarchy. Optional pure 3D thumbnails require a selected image receipt. Authored upload source filenames, hashes and sizes are recorded. Audio, main timeline effects and markers remain in project ZIPs; a visual plane is not a rigged 3D mesh.

MCP:
- `story_asset_list` lists/searches metadata by kind, optional query, offset and limit.
- `story_asset_get` returns one manifest by ID.
- `story_asset_import` takes an existing `asset_id` (still image, GIF or MP4) or completed model `upload_ids`, preserving source bytes and making an editable native model. Optional `source_asset_ids` and `thumbnail_asset_id` refer only to saved media receipts.
- `story_asset_save` captures a native 3D layer or its selected part and descendants from the requested project and revision.
- `story_asset_open` creates a separate native model copy in the current project, optionally appending to a native layer. The saved source stays unchanged.
- `story_asset_restore_sources` restores the archive's exact original media IDs into the existing native media library for use with `media_layer_add` or `media3d_import`.
- `story_asset_thumbnail` returns a bounded WebP data URL when supplied/derived from a real source.

All input is validated before publishing to private storage. The importer uses the existing native model parser rather than a custom executable format. Package files, IDs, sizes, SHA-256 checks and embedded media are validated. No network or arbitrary external path is accessed. A failed save never replaces an existing asset. The underlying public template catalog continues to use its existing three-file package format.

## Series continuity

Under the same private `new/series/<safe-slug>/series.json` directory, the story editor can save append-only series continuity with `story_series_save`. The first completed part has `part:1` and omits revision. Later parts are appended in order using the exact numeric revision from `story_series_get`; each references its own existing project ID, a summary, ending scene, saved character/location IDs and next hook. Earlier episode records are immutable. Use `story_series_list` and `story_series_get` to discover previous parts, and `project_resume` with the exact prior project ID to reopen the desired project without creating another. All records are private and capped at 128 episodes/1 MiB per series.
