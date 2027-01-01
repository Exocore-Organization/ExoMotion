# Editable 2D world groups

An indexed private template pack can describe a ready-made 2D scene as a native group, instead of a flat composition or a set of independent root timeline layers. The editor uses the existing normal Group type: every background, ground, ring, tree, flower and other prop remains a separately named, editable image layer in composition coordinates.

## Pack manifest

The existing `.exoworld` schema remains version 1. Add the optional top-level Boolean `grouped: true` to use a normal editable group. Omit it (or use false) for the legacy independent-layer behavior.

```json
{
  "schemaVersion": 1,
  "name": "My original hills",
  "thumbnail": "worlds/hills/preview.webp",
  "grouped": true,
  "layers": [
    {
      "name": "Sky and hills",
      "path": "worlds/hills/layers/sky.webp",
      "position": [0.5, 0.5],
      "scale": [1.0, 1.0]
    },
    {
      "name": "Ground",
      "path": "worlds/hills/layers/ground.webp",
      "position": [0.5, 0.875],
      "scale": [1.0, 0.25],
      "scroll": { "rate": 3.5, "phase": 0.0, "tiles": 3, "pixel_snap": true }
    },
    {
      "name": "Ring",
      "path": "props/hills/ring.png",
      "position": [0.65, 0.72],
      "scale": [0.05, 0.09]
    }
  ]
}
```

Layers are listed bottom to top (background first, front props last). Position and scale are normalized to the full project width and height. A square source on a 16:9 project can use a width of 0.05 and a height of about 0.089 for natural proportions. Author the ground over the intended area rather than baking foreground props into the ground artwork and then adding duplicates. The optional scroll settings are the same as normal World Scroll settings.

The manifest must be inside `worlds/` or `special-stages/`; all referenced still images must be exact paths from the verified installed pack index. PNG, JPEG, BMP and WebP are accepted. An ungrouped preset supports 1–8 layers; a grouped preset supports 1–32 layers. The existing limits (64 KiB manifest, 16 MiB aggregate source bytes and 16 Mi total image pixels) also apply. Assets are embedded in the project when inserted, so later pack updates do not overwrite user edits or break an existing saved scene.

## Editor

1. Open a 2D project and its installed template pack, then Locations.
2. Choose the ready world and tap **Add world**. If the preset declares a group, one editable world group appears behind the existing artwork.
3. Select the group and use **Edit group**. Its terrain and props are individual layers, with their own visibility, transforms, effects and World Scroll where declared.
4. Add another media or prop while inside the group. Use the normal group breadcrumb to return to the main timeline.
5. Save, preview, and export normally. No additional network access or composite rendering step is required.

## MCP

`template_world_add` still requires the exact active `project_id`, installed pack `id`, and indexed `path`. The optional Boolean `grouped` overrides the manifest's declared preference. If omitted, legacy manifests remain flat, and new grouped manifests produce groups. A flat override is limited to eight layers. `validate_only: true` checks the full transaction without committing it. The receipt includes `grouped`, `group_id` (null for flat insertion), child IDs and the layer count. The scene insertion is atomic; existing artwork is unchanged.
