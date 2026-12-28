# Animate a focus pull and prove the effect is visible

Pick a visible, high-contrast layer $A starting at frame 0. Read its existing effects first. Choose a compatible key from effect_list and inspect params and preset codes. Here the blur resolves over twelve layer-local frames. Save the effect id from layer_effect_add as $FX.

```jsonl
{"name":"layer_get","arguments":{"layer_id":"$A"}}
{"name":"effect_list","arguments":{"layer_id":"$A","query":"blur","preview_supported":true,"limit":10}}
{"name":"effect_get","arguments":{"layer_id":"$A","effect_type":"boxblur"}}
{"name":"layer_effect_add","arguments":{"layer_id":"$A","effect_type":"boxblur","parameters":{"strength":0.15}}}
{"name":"layer_effect_update","arguments":{"layer_id":"$A","effect_id":"$FX","enabled":true,"index":0,"keyframes":{"strength":[{"frame":0,"value":0.24,"interpolation":"linear"},{"frame":12,"value":0}]}}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480,"compare_layer_id":"$A"}}
{"name":"project_preview","arguments":{"frame":6,"max_size":480,"compare_layer_id":"$A"}}
{"name":"project_preview","arguments":{"frame":12,"max_size":480,"compare_layer_id":"$A"}}
```

Inspect edges and effect_check.changed_pixels. With this effect alone the first frame should soften and the final frame should be sharp. The check bypasses the entire stack on that layer. Isolate a suspect instance with enabled=false and restore it afterward. Top-level strength mixes the effect, parameters.strength controls this blur. Re-adding the same type reuses an instance. Use duplicate=true for a second pass, index for order and layer_effect_remove only for a requested removal. For directional movement choose a matching directional or motion blur from the catalog. A stationary object can legitimately have no shutter trail.
