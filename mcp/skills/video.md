# Frame an imported clip without stretching it

Check media_list for frame bounds, dimensions, original audio and the layer_id. For a saved but unplaced video, call media_layer_add with its asset_id first. Use $A for the placed video. Fit shows the entire picture and may leave bars. Fill covers the composition and may crop the edges.

```jsonl
{"name":"media_list","arguments":{}}
{"name":"layer_locate","arguments":{"layer_id":"$A"}}
{"name":"media_action","arguments":{"layer_id":"$A","action":"fit"}}
{"name":"layer_get","arguments":{"layer_id":"$A"}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
```

Check all four edges and orientation. Use flip_x or flip_y once when the user wants a mirrored view. For a media clipping pair put the video above a stencil and use the clip action. Set speed on the layer only after reviewing audio sync. Animated GIFs repeat as their layer extends. Do not extend a normal clip beyond the available source.
