# Draw and morph an editable kite

Use a shape with vector contours for a closed silhouette. Coordinates run from 0 to 1 inside the layer box. Keep the starting vertex, winding, contour order and vertex counts stable across keys. This outline expands at its shoulders. Save layer.id as $NEW.

```jsonl
{"name":"layer_add","arguments":{"kind":"shape","name":"Kite","color":[80,208,188,255],"vector":{"contours":[{"points":[[0.5,0],[0.78,0.33],[0.5,1],[0.22,0.33]]}],"keys":[{"time_sec":0,"contours":[{"points":[[0.5,0],[0.78,0.33],[0.5,1],[0.22,0.33]],"smooth":false}]},{"time_sec":1,"contours":[{"points":[[0.5,0],[1,0.33],[0.5,1],[0,0.33]],"smooth":false}]}]}}}
{"name":"editor_view","arguments":{"layer_id":"$NEW","tab":"edit_shape"}}
{"name":"project_preview","arguments":{"frame":15,"max_size":480}}
```

At 30 fps frame 15 should be halfway between the outlines. Use smooth=true on a contour for a rounded silhouette. Topology changes hold the earlier geometry. Fetch the full vector with layer_get and preserve existing keys when replacing contours.
