# Cut a window through a layer

Use $A as the stencil and $B as the artwork. Both must be visible siblings with overlapping frame ranges. Put the smaller shape above the art and group them. Save the returned id as $GROUP.

```jsonl
{"name":"layer_move","arguments":{"layer_id":"$A","index":0}}
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"shape":"Circle","scale":[0.2,0.35]}}}
{"name":"layer_update","arguments":{"layer_id":"$B","properties":{"scale":[0.7,0.7]}}}
{"name":"layer_group","arguments":{"layer_ids":["$A","$B"],"mode":"mask"}}
{"name":"layer_get","arguments":{"layer_id":"$GROUP"}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
```

Inspect the children array and rendered silhouette. The first child is the stencil. If the result is inverted, check the child order and the mode. Choose exclude at creation to cut away the inside. Animate the stencil independently to create a moving reveal.
