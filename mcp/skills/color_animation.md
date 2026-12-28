# Animate a palette on a native shape

Start with an unkeyed solid shape $A. Protect any existing color_keyframes array by merging the new values. This changes from deep blue to coral across one second at full alpha.

```jsonl
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"fill_mode":"solid","color_keyframes":[{"time_sec":0,"color":[18,42,155,255]},{"time_sec":1,"color":[255,119,78,255]}]}}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
{"name":"project_preview","arguments":{"frame":15,"max_size":480}}
{"name":"project_preview","arguments":{"frame":30,"max_size":480}}
```

At 30 fps the middle frame should show an intermediate color. Inspect legibility against nearby text. The field time_sec is composition time. For a gradient change gradient_stops instead. Read effects to animate an effect parameter on a photo.
