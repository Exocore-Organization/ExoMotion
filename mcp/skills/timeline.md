# Trim on a beat without slipping the source

Read layer_locate first. This example assumes $A runs from frame 0 through at least frame 89. It marks a beat, trims the far edge to frame 60 and splits at 30. Work on a copy for practice.

```jsonl
{"name":"layer_locate","arguments":{"layer_id":"$A"}}
{"name":"marker_add","arguments":{"frame":30}}
{"name":"layer_trim","arguments":{"layer_id":"$A","action":"trim_end","frame":60}}
{"name":"layer_split","arguments":{"layer_id":"$A","frame":30}}
{"name":"timeline_review","arguments":{}}
{"name":"project_preview","arguments":{"frame":29,"max_size":480}}
{"name":"project_preview","arguments":{"frame":30,"max_size":480}}
```

Check both resulting IDs and verify intervals [0,30) and [30,60). Use trim_start to change the first visible frame, move_start or move_end to retain duration. To move multiple siblings as a unit use layer_cut with the earliest target frame. marker_remove removes one beat. timeline_markers replaces the entire set, so preserve unrelated beats.
