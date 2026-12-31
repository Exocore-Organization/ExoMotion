# Make an editable title

Add real text at the intended start and save layer.id as $NEW. text_style needs face, italic and alignment together. Set the layer box before keying movement.

```jsonl
{"name":"layer_add","arguments":{"kind":"text","text":"ORBIT","name":"Hero word","color":[246,249,255,255],"start_frame":0,"end_frame":90}}
{"name":"layer_update","arguments":{"layer_id":"$NEW","properties":{"text_style":{"face":"bold","italic":false,"alignment":"center"},"position":[0.5,0.43],"scale":[0.64,0.22]}}}
{"name":"layer_get","arguments":{"layer_id":"$NEW"}}
{"name":"project_preview","arguments":{"frame":15,"max_size":480}}
```

Check letter spacing, margins and descenders on a long replacement word. Faces include regular, medium, semi_bold, bold, extra_bold, mono, mono_semi_bold and lora. For an authorized TTF or OTF use font_upload on the text layer as shown in media, then verify editor_get fonts. Clear custom_font with JSON null. Keep captions independent of background artwork.

## Native word-timed captions

Use one editable text layer for a short phrase, not a rectangle footer and
duplicate text layers. The normal font/size/position controls still apply;
caption styling is optional and never changes legacy text automatically.
A new caption defaults to white bold centered text, lower safe-area position,
a black contour and yellow active word. Word times are manually assigned
from actual dialogue timing, relative to the start of this layer, in seconds.
The active interval is inclusive at start and exclusive at end. Every
other word retains the layer color throughout; there is no opaque footer.

```jsonl
{"name":"layer_add","arguments":{"kind":"text","name":"Dialogue 1","text":"Hello world","start_frame":0,"end_frame":48,"caption_style":{"outline_width":3,"outline_color":[0,0,0,255],"active_color":[255,225,0,255],"words":[{"word_index":0,"start_sec":0,"end_sec":0.7},{"word_index":1,"start_sec":0.7,"end_sec":2.0}]}}}
{"name":"layer_update","arguments":{"layer_id":"$NEW","properties":{"position":[0.5,0.8],"scale":[0.9,0.14]}}}
{"name":"project_preview","arguments":{"frame":12,"max_size":720}}
{"name":"project_preview","arguments":{"frame":30,"max_size":720}}
```

Word indices refer to zero-based whitespace-delimited words. Up to 128
ordered, non-overlapping cues are supported per phrase; use another layer for
longer phrases. Use `layer_update.properties.caption_style` to replace the
style or null to disable it. Changing text clears timings by default unless
you supply an updated style in the same operation. Text editing in the native
editor includes Caption styling (desktop) or CC (mobile), outline and active
word colors, draft even timing, and editable cue times. Draft timing is not
speech alignment: adjust it to the real dialogue. Preview several frames
and check outline readability, wrapping, margins, and word transitions.
