# Move a title and an accent with one Null

Use a Null to move a subset of sibling layers while the background stays fixed. Here $A is the title and $B its accent. Choose a common resting frame before binding. The new Null starts at unit scale. Save its returned layer.id as $N. Bind each child once, then animate the controller. Keep the Null alive for the entire motion.

```jsonl
{"name":"timeline_set_playhead","arguments":{"frame":0}}
{"name":"layer_add","arguments":{"kind":"null","name":"Title rig","start_frame":0,"end_frame":90}}
{"name":"layer_parent","arguments":{"layer_id":"$A","parent_id":"$N"}}
{"name":"layer_parent","arguments":{"layer_id":"$B","parent_id":"$N"}}
{"name":"layer_update","arguments":{"layer_id":"$N","properties":{"transform_keyframes":[{"time_sec":0,"position":[0.5,0.5],"scale":[1,1],"rotation":0,"shape":"Null","z":0,"skew_x":0,"skew_y":0,"aspect_lock":true,"curve":{"Cubic":[0.22,0.76,0.31,1]}},{"time_sec":1,"position":[0.66,0.39],"scale":[1.08,1.08],"rotation":-12,"shape":"Null","z":0,"skew_x":0,"skew_y":0,"aspect_lock":true}]}}}
{"name":"editor_view","arguments":{"layer_id":"$N","tab":"transform","null_preview":true,"null_solo":true}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
{"name":"project_preview","arguments":{"frame":15,"max_size":480}}
{"name":"project_preview","arguments":{"frame":30,"max_size":480}}
```

At 30 fps both children should move up and right by one second while preserving their arrangement. Inspect layer_list parent_id and layer_locate group_path if one stays still. Solo isolates the rig in the editor. The MCP PNG shows the final composition, including unrelated artwork. Toggle Before on the Null rail for a comparison. Turn null_solo and null_preview off to resume normal editing. To detach, pass JSON null as parent_id. Never bind a controller to its descendant.
