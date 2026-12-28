# Check depth through a camera

Use a camera when the whole shot should respond to the lens. Check editor_get for an existing active camera before creating one. For this 30 fps exercise $A and $B are two visuals. Save the camera layer.id as $NEW.

```jsonl
{"name":"editor_get","arguments":{}}
{"name":"layer_add","arguments":{"kind":"camera","name":"Main lens","start_frame":0,"end_frame":90}}
{"name":"camera_settings","arguments":{"fov":60,"camera_distance":1000,"focus_blur":false}}
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"position":[0.35,0.5],"z":90}}}
{"name":"layer_update","arguments":{"layer_id":"$B","properties":{"position":[0.65,0.5],"z":-100}}}
{"name":"editor_view","arguments":{"layer_id":"$NEW","tab":"camera","camera_view":true}}
{"name":"project_preview","arguments":{"frame":15,"max_size":480}}
```

Compare relative sizes and edge clearance through the lens. Toggle camera_view for the editing viewport. project_preview uses the composition camera. Add focus blur only after verifying the subject distance. To move one set of objects together read the null guide.
