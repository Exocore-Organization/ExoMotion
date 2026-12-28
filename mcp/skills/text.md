# Make an editable title

Add real text at the intended start and save layer.id as $NEW. text_style needs face, italic and alignment together. Set the layer box before keying movement.

```jsonl
{"name":"layer_add","arguments":{"kind":"text","text":"ORBIT","name":"Hero word","color":[246,249,255,255],"start_frame":0,"end_frame":90}}
{"name":"layer_update","arguments":{"layer_id":"$NEW","properties":{"text_style":{"face":"bold","italic":false,"alignment":"center"},"position":[0.5,0.43],"scale":[0.64,0.22]}}}
{"name":"layer_get","arguments":{"layer_id":"$NEW"}}
{"name":"project_preview","arguments":{"frame":15,"max_size":480}}
```

Check letter spacing, margins and descenders on a long replacement word. Faces include regular, medium, semi_bold, bold, extra_bold, mono, mono_semi_bold and lora. For an authorized TTF or OTF use font_upload on the text layer as shown in media, then verify editor_get fonts. Clear custom_font with JSON null. Keep captions independent of background artwork.
