# Set a gradient without flattening a shape

Read the existing style on $A. Preserve alpha in each RGBA array. Gradient stops are percentages from 0 to 100 and the editor stores two stops. The angle is in degrees.

```jsonl
{"name":"editor_view","arguments":{"layer_id":"$A","tab":"color_fill"}}
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"fill_mode":"gradient","gradient_type":"linear","gradient_angle":38,"gradient_stops":[{"position":0,"color":[19,37,88,255]},{"position":100,"color":[56,217,192,255]}]}}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
```

Check which corner catches the light. Use radial for a centered falloff or sweep for rotation around the center. For flat color send fill_mode solid and color. To show only an outline use none with stroke_enabled. A media fill accepts fill_media_source such as builtin:Cyber Grid or an embedded image data URL. Set fill_media_fit to cover, contain or stretch and inspect the crop.
