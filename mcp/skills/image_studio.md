# Image Studio

Select an embedded still PNG, JPEG or WebP layer. Always preserve the original and inspect the native preview instead of declaring processing successful by appearance alone.

- `image_remove_background(project_id, layer_id, outline?)`: CPU foreground segmentation; output is a transparent editable subject layer. The optional 3–48 normalized polygon points provide an accurate manual guide; an existing portrait outline is reused when available. Automatic graph cut is best for a distinct central subject with a contrasting background. Inspect hair, eyes and silhouette edges; use a careful outline where auto segmentation fails.
- `image_remove_character(project_id, layer_id, outline?)`: local context inpainting. The hidden scene must be approximated; a large occlusion cannot be recovered exactly. Use `fill_mode:"rebuild"` to generate a new soft source-palette backdrop when the subject obscures most of the scene; it deliberately replaces visible architecture too. Inspect the result, or use a supplied detailed background if needed.
- `image_enhance(project_id, layer_id, scale:1|2, strength:0..1)`: real edge-aware enhancement and optional 2× resampling, not neural super-resolution.
- All tools return a new layer ID and actual dimensions after a successful editable project commit. The old layer remains hidden (undo or toggle to compare). The tools encode lossless WebP and use bounded CPU processing. Maximum output: 12 megapixels, 8192px on either axis, 20 MiB encoded.
- The human editor includes the Image Studio inspector with the same operations. For MCP, request the exact project ID, inspect existing layers and use project_preview after the operation. Use validate_only to exercise the algorithm but do not commit.

- `image_mask_refine(project_id, layer_id, strokes:[{mode:"erase"|"restore", diameter:1..512, hardness:0..1, points:[[u,v],...]}])`: edits the actual cutout alpha on the same layer. The original embedded RGB and alpha are preserved as a restore source. The human editor opens **Refine Mask** from the cutout, provides an on-canvas brush, size/hardness, Undo brush stroke, Apply and Cancel.

Canvas-only zoom and pan do not change layer transforms. The permanent lock button disables view navigation while editing. Use `editor_view` with `zoom_pct` and `canvas_locked` when explicitly requested to change the editor view, never to resize artwork.

## MCP example
Use the selected still layer, with an outline fitted to the actual subject. The polygon below is illustrative. Substitute the returned transparent cutout ID for `$CUTOUT`; inspect the mask before refining.

```json
{"name":"image_remove_background","arguments":{"project_id":"$PROJECT","layer_id":"$A","outline":[[0.25,0.15],[0.75,0.15],[0.75,0.9],[0.25,0.9]]}}
{"name":"image_mask_refine","arguments":{"project_id":"$PROJECT","layer_id":"$CUTOUT","strokes":[{"mode":"erase","diameter":3,"points":[[0.27,0.2]]}],"validate_only":true}}
```
