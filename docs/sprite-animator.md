# Sprite Animator (2D)

ExoMotion now includes a native sprite-sheet frame selector inside the selected still layer's Image Studio. It uses native Rust processing and the existing embedded GIF path, not a video render or a separate browser editor.

On phones Sprite Picker is a full-screen native workspace, replacing the ordinary canvas and timeline only while selecting. Its default Poses page contains large touch cards and pagination; Sheet provides original-image selection, and Options contains detection, key and output settings. The sequence and Add pose/Create GIF controls remain fixed at the bottom. Back returns to Image Studio; desktop retains its inspector.

- Auto-detect selectable sprite rectangles; known transparent grids are suggested only when interior gutters are clear and most cells hold sprites. Keep full cell bounds to retain animation origins. Tap candidates directly on the image or in a paginated pose browser; no layers are created during detection.
- Irregular alpha/keyed sheets use connected pixel components with adjustable join gap, minimum pixels and minimum side. Solid-background key inference is approximate, can increase its reported tolerance for alternating shades, and cannot distinguish every label or decorative border. Refine boxes allows merge, split, remove, and exact replacement; grid/manual rectangles and zoom/pan remain available.
- Ordered, repeatable frames with editable order and source-loop preview.
- Configurable 1–60 FPS, 1–8× nearest-neighbor scale and optional color key.
- Bottom-center anchoring for unequal crop sizes. Uniform origin-aligned cells are best for pixel characters.
- Add pose inserts one real lossless PNG still and keeps the sprite selector open by default, with the same source, candidates, page and sequence. Open pose jumps to the most recently added still, or turn off Keep selecting to exit automatically. Create GIF inserts a real looping GIF layer with native transform, duration and speed. The original sheet is preserved and hidden by default.
- MCP sprite_sheet_inspect / sprite_sheet_detect / sprite_pose_add / sprite_animation_create (guarded by exact project IDs, validation-only option).
- Detection supports 8 megapixels and 2048 candidates, with pre-decode dimension checks. The detector never auto-generates hundreds of timeline layers.
- 256 frames, 1024 px max output side, 16 megapixels cumulative frame pixels, 20 MiB media limit. GIF supports binary transparency; color keying is explicit, not a neural background remover.
- Sprite sheet crop/order drafts are local UI state, not a live procedural character format. The committed GIF is embedded with the original project media; unhide the preserved sheet to create another selection.

See [the MCP sprite guide](../mcp/skills/sprites.md).

The live loop preview and Speed control use 1× = 12 fps (0.5× = 6 fps, 2× = 24 fps). Exact FPS remains available in Advanced. World Scroll speed is independent, measured in source tile cycles per second, so a stationary running character can loop against independently moving scenery.
