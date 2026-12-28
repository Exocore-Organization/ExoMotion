# Position a layer in project space

Inspect $A first. The position is the normalized center. Scale is relative to project width and height. A positive rotation is measured in degrees. Move the layer without changing the timeline.

```jsonl
{"name":"layer_get","arguments":{"layer_id":"$A"}}
{"name":"editor_view","arguments":{"layer_id":"$A","tab":"transform"}}
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"position":[0.6,0.42],"scale":[0.24,0.38],"rotation":12,"z":0,"skew_x":0,"skew_y":0}}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
```

If the layer snaps back when seeking, update its animated channel. Keep existing pivot anchor and correction together. A custom pivot changes the orbit under rotation and scale. For a shared external pivot, place a Null at the hinge and parent the pieces before animating it.
