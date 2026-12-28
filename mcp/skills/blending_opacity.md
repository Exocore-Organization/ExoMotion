# Fade a highlight above the scene

Choose the upper sibling $A and inspect the underlying artwork. Screen works best with a dark base. Opacity ranges from 0 to 1. Opacity keys use composition seconds. Merge existing keys before sending a replacement list.

```jsonl
{"name":"editor_view","arguments":{"layer_id":"$A","tab":"blending"}}
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"blend_mode":"screen","opacity":1,"opacity_easing":"ease-out","opacity_keyframes":[{"time_sec":0,"opacity":0},{"time_sec":0.5,"opacity":0.85},{"time_sec":1,"opacity":0.55}]}}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
{"name":"project_preview","arguments":{"frame":15,"max_size":480}}
{"name":"project_preview","arguments":{"frame":30,"max_size":480}}
```

At 30 fps the highlight should appear by frame 15 then settle. Check dark and bright areas against normal blend. The editor may blend against its canvas for some geometry. Check the rendered result before relying on sibling interactions. For a missing fade, inspect key times, color alpha, parent opacity, masks and clip boundaries.
