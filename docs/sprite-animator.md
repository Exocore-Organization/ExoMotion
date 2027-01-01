# Sprite Animator (2D)

ExoMotion now includes a native sprite-sheet frame selector inside the selected still layer's Image Studio. It uses native Rust processing and the existing embedded GIF path, not a video render or a separate browser editor.

- Grid mode and arbitrary pixel rectangles, explicit image zoom/pan.
- Ordered, repeatable frames with editable order and source-loop preview.
- Configurable 1–60 FPS, 1–8× nearest-neighbor scale and optional color key.
- Bottom-center anchoring for unequal crop sizes. Uniform origin-aligned cells are best for pixel characters.
- Real looping GIF layer with native transform, duration and speed; source layer remains and is hidden by default.
- MCP sprite_sheet_inspect / sprite_animation_create (guarded by exact project IDs, validation-only option).
- 256 frames, 1024 px max output side, 16 megapixels cumulative frame pixels, 20 MiB media limit. GIF supports binary transparency; color keying is explicit, not a neural background remover.
- Sprite sheet crop/order drafts are local UI state, not a live procedural character format. The committed GIF is embedded with the original project media; unhide the preserved sheet to create another selection.

See [the MCP sprite guide](../mcp/skills/sprites.md).
