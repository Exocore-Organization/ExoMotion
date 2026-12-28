# Ease a translation independently from rotation

On shape $A, build transform keys in project seconds. Preserve the full sampled pose in each key. Dedicated x, y, z, rotation, scale or skew tracks override that part of the combined all track. The outgoing curve belongs to the first key of each segment.

```jsonl
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"transform_keyframes":[{"time_sec":0,"position":[0.28,0.5],"scale":[0.32,0.32],"rotation":0,"shape":"Rectangle","z":0,"skew_x":0,"skew_y":0,"aspect_lock":true,"channel":"x","curve":{"Cubic":[0.22,0.75,0.32,1]}},{"time_sec":1,"position":[0.72,0.5],"scale":[0.32,0.32],"rotation":0,"shape":"Rectangle","z":0,"skew_x":0,"skew_y":0,"aspect_lock":true,"channel":"x"}]}}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
{"name":"project_preview","arguments":{"frame":15,"max_size":480}}
{"name":"project_preview","arguments":{"frame":30,"max_size":480}}
```

At 30 fps the middle frame should be beyond the midpoint. Use the string Hold for stepped motion or the layer transform_easing field for the default curve. Sort keys per track and preserve unrelated tracks. Effect keyframes instead use frames measured from the layer start.
