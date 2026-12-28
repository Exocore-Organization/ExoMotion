# Reuse a layer style or an effect preset

Style presets live in the project. First inspect editor_get presets. This exercise assumes an empty list, so the first saved preset has index 0. Apply the style from $A to $B and check the result. Effect presets instead use their own codes.

```jsonl
{"name":"layer_preset_save","arguments":{"layer_ids":["$A"]}}
{"name":"editor_get","arguments":{}}
{"name":"layer_preset_apply","arguments":{"index":0,"layer_ids":["$B"]}}
{"name":"effect_get","arguments":{"effect_type":"flip","layer_id":"$B"}}
{"name":"effect_favorite","arguments":{"effect_type":"flip","preset":"FH","favorite":true}}
{"name":"layer_get","arguments":{"layer_id":"$B"}}
```

Read the current index before applying in a populated project. Marking a favorite only changes discovery. To apply it use layer_effect_add with the effect_type and preset code. Use template_download for a whole editable example. template_open creates and activates a separate project.
