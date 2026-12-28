# Rotate a word in perspective

Select a real text layer $A. Read the Flip descriptor and its preset list. With the TI preset, save the returned effect id as $FX. This is a projected effect on the word. The ordinary rotation field controls flat Z rotation.

```jsonl
{"name":"effect_get","arguments":{"layer_id":"$A","effect_type":"flip"}}
{"name":"layer_effect_add","arguments":{"layer_id":"$A","effect_type":"flip","preset":"TI"}}
{"name":"layer_effect_update","arguments":{"layer_id":"$A","effect_id":"$FX","keyframes":{"rotY":[{"frame":0,"value":64},{"frame":12,"value":-4},{"frame":18,"value":0}]}}}
{"name":"project_preview","arguments":{"frame":0,"compare_layer_id":"$A","max_size":480}}
{"name":"project_preview","arguments":{"frame":12,"max_size":480}}
{"name":"project_preview","arguments":{"frame":18,"max_size":480}}
```

Watch the side edges and verify the settled word is readable. An edge-on plane can disappear at 90 degrees. Inspect the whole preset for other animated properties when tuning one axis. For individual letter timing create separate editable text layers and stagger their starts.
