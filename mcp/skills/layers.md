# Find and duplicate a pair of layers

Read layer_list in display order. $A and $B must be distinct siblings. Index zero is the top row in their group. The example aligns the two centers horizontally and copies their timing with the earliest start at frame 90.

```jsonl
{"name":"layer_list","arguments":{}}
{"name":"layer_select","arguments":{"layer_ids":["$A","$B"]}}
{"name":"layer_align","arguments":{"layer_ids":["$A","$B"],"alignment":"center_h"}}
{"name":"layer_copy","arguments":{"layer_ids":["$A","$B"],"frame":90}}
{"name":"layer_locate","arguments":{"layer_id":"$A"}}
{"name":"timeline_review","arguments":{}}
```

Check the new layer_ids and timing. For a single duplicate use layer_duplicate and read id directly. Use layer_move for a row change and layer_trim move_start for a time change. Deletion of a group includes its children. Recheck the exact IDs before any user-requested deletion.
