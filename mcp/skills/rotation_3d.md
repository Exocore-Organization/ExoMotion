# Rotate a word in perspective

Use a fresh text layer $A. Read its current transform first. The orbit array holds Tilt X and Turn Y in degrees (−360 to 360) followed by Lens in percent (negative pulls back, positive zooms in). Roll Z uses rotation. Choose a rotation track for independent timing. Preserve existing keys when merging onto an animated layer. Key times are project seconds.

```jsonl
{"name":"layer_get","arguments":{"layer_id":"$A"}}
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"transform_keyframes":[{"time_sec":0,"position":[0.5,0.5],"scale":[0.4,0.2],"rotation":0,"orbit":[-12,60,50],"shape":"Text","z":0,"skew_x":0,"skew_y":0,"aspect_lock":true,"channel":"rotation","curve":{"Cubic":[0.22,0.75,0.32,1]}},{"time_sec":0.6,"position":[0.5,0.5],"scale":[0.4,0.2],"rotation":0,"orbit":[0,0,50],"shape":"Text","z":0,"skew_x":0,"skew_y":0,"aspect_lock":true,"channel":"rotation"}]}}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
{"name":"project_preview","arguments":{"frame":12,"max_size":480}}
{"name":"project_preview","arguments":{"frame":18,"max_size":480}}
```

At 30 fps the word settles at frame 18. Verify the whole word is readable. A flat title disappears when viewed directly edge-on. Use separate text layers and stagger the keys for individual letters. Avoid adding Flip on top of this transform.
