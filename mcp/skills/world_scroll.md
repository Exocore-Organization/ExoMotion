# Scrolling 2D worlds and parallax

Read project_list / project_resume and all relevant layers if continuing existing work. Confirm the exact project and source layer IDs. Import individual user-provided seamless strips, not a baked full scene; place them in independent layers for far sky, hills, and ground. Keep the animated character in its own layer (use sprite_sheet_inspect, sprite_animation_create or an imported GIF). Do not move the character horizontally for a continuous running-in-place shot, except for intended launch, braking, or interaction.

Use native world_scroll_set, then inspect world_scroll_get and actual preview frames:

- rate: signed source tile cycles per second. Positive = scenery moves left (runner moves right); negative = right; zero = still.
- phase: starting offset as a fraction from 0 to 1.
- tiles: 1–16 across the existing displayed image box; tile height remains unchanged.
- pixel_snap: quantize phase to source texels for pixel-style motion; use integer-scaled art.
- enabled:false: remove the setting without changing the source; omit other settings when disabling.
- validate_only:true: validation without mutation.

Example far layer:

```json
{"name":"world_scroll_set","arguments":{"project_id":"$PROJECT","layer_id":"$A","rate":0.08,"tiles":1,"pixel_snap":true}}
{"name":"world_scroll_get","arguments":{"project_id":"$PROJECT","layer_id":"$A"}}
```

Use 0.35 for mid scenery, 0.6–1.2 for ground, tuned to the specific tile width and gait. Inspect the wrap boundary; ensure sources are truly tileable. A mismatched seam will remain visible, so crop or author compatible edges. Use precise editable transform keys for scene geography or custom staged jumps. World Scroll is only a 2D image/GIF clock, not physics or a game engine. It has no external asset-fetching behavior.
