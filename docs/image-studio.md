# Image Studio

For embedded PNG, JPEG and WebP stills, open **Image Studio** in the layer inspector. It supports local CPU background removal, character removal/background completion, and edge-aware image enhancement. Each successful operation creates a new editable lossless WebP layer, hides the source without deleting it, and retains undo history.

- **Remove Background:** Pure-Rust foreground mask, with an automatic central-subject color/spatial graph cut and optional manually drawn 3–48-point outline. Refine complicated silhouettes with a careful outline; automated segmentation does not guarantee accuracy.
- **Remove Character:** Use the same mask to fill the subject region from visible background context. Known background remains unchanged in Fill missing mode. Large hidden areas can only be approximated. Choose Rebuild background to generate a new defocused source-palette plate instead; that mode deliberately replaces the old scene and does not claim semantic AI generation.
- **Enhance Image:** Edge-aware denoising, controlled detail, and 1× or 2× alpha-aware resampling; no AI hallucination of missing source detail.

The worker runs on local CPU, without mandatory Python, external model downloads or a cloud service. Guardrails: 12 million output pixels, 8192px per axis, 20 MiB encoded source/result. Output and original remain in the project. Actual time and memory depend on the input and device. A physical 32-bit Android device is not part of desktop verification.

For MCP call `skill_read(topic:"image_studio")` then `image_remove_background`, `image_remove_character` or `image_enhance` with the active project and source layer IDs. Use an explicit normalized outline for difficult subjects. Read rendered previews before finishing.

## Manual mask refinement

Select the cutout layer and open **Refine Mask**. Paint directly on the source-resolution alpha mask with **Erase** or **Restore**; brush diameter is adjustable from 1–512 source pixels with adjustable hardness. Undo brush strokes, preview transparent pixels, then Apply to create one undoable edit (Cancel discards the draft). Restore uses the original preserved image, not generated pixels. The source media ID is saved in the project for reopening. MCP: `image_mask_refine` accepts the same normalized brush strokes.

## Canvas navigation and native controls

A permanent canvas pill supplies a view lock, zoom out, exact zoom/reset and zoom in. When unlocked, two-finger pinch and pan navigate the canvas (40–800%); desktop trackpad zoom works on the same view. The lock blocks view changes without affecting one-finger editing or changing layer scales, positions, project dimensions or undo history. In Mask Refinement the current draft remains visible during navigation. Brush Size and Hardness, Image Studio Strength and Portrait numerical controls use the editor's native tick ruler and precise editable value box.
