# Paint editable freehand strokes

Use a drawing for an open line or individual ink marks. Supply a separate stroke for every pen lift. Points use normalized canvas coordinates, with the top left at [0,0]. A size of 0.012 is about 13 px at 1080 px canvas height. Use $NEW for the returned layer.id.

```jsonl
{"name":"layer_add","arguments":{"kind":"drawing","name":"Signature","strokes":[{"points":[[0.2,0.68],[0.34,0.41],[0.49,0.62],[0.72,0.4]],"size":0.012,"color":[44,194,158,255]},{"points":[[0.79,0.36]],"size":0.024,"color":[255,178,64,255]}]}}
{"name":"editor_view","arguments":{"layer_id":"$NEW","tab":"drawing"}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
```

Look for one continuous line and a separate dot. For edits, read the strokes array, change the intended path and send the complete array through layer_update. Use vector contours for filled geometry or a point-by-point morph.
