# Separate line, border and shadow

Start on a filled shape $A. Stroke trim uses percentages. Border width is 0–30 and stroke width and shadow size are 0–40. A border must be both added and enabled.

```jsonl
{"name":"editor_view","arguments":{"layer_id":"$A","tab":"border_shadow"}}
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"stroke_enabled":true,"stroke_width":3,"stroke_color":[255,255,255,255],"stroke_cap":"round","stroke_join":"round","stroke_start":0,"stroke_end":78,"border_added":true,"border_enabled":true,"border_position":"outside","border_width":5,"border_color":[2,22,35,255],"shadow_enabled":true,"shadow_color":[0,0,0,255],"shadow_size":9,"shadow_alpha":0.42}}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
```

Check the trimmed line at a corner and look for clipping outside the layer. For a thin logo start with one outline. Restore stroke_end to 100 for a closed line. Use inside to keep the border within the silhouette.
