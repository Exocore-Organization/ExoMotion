# Resize geometry while keeping timing

Inspect layer_locate and layer_get for $A. Choose a built-in primitive on an ordinary shape. For a round disc at 16:9 use width 0.18 and height 0.32 since both correspond to 345.6 px at 1920 × 1080.

```jsonl
{"name":"layer_locate","arguments":{"layer_id":"$A"}}
{"name":"editor_view","arguments":{"layer_id":"$A","tab":"edit_shape"}}
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"shape":"Circle","position":[0.37,0.5],"scale":[0.18,0.32],"aspect_lock":false}}}
{"name":"layer_locate","arguments":{"layer_id":"$A"}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
```

Compare start_frame and end_frame before and after. Adjust scale in the project coordinate system. A vector contour or existing transform keys can control the visible shape, so inspect those before changing the primitive.
