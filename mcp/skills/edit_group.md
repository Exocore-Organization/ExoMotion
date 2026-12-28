# Edit one child inside a group

Choose two adjacent siblings $A and $B and keep their IDs. Save the returned group id as $GROUP. The group has a separate timeline range and its children remain individually addressable.

```jsonl
{"name":"layer_group","arguments":{"layer_ids":["$A","$B"],"mode":"normal"}}
{"name":"layer_update","arguments":{"layer_id":"$GROUP","properties":{"name":"Title lockup"}}}
{"name":"layer_locate","arguments":{"layer_id":"$B"}}
{"name":"layer_update","arguments":{"layer_id":"$B","properties":{"color":[255,189,71,255]}}}
{"name":"editor_view","arguments":{"layer_id":"$GROUP","tab":"layer_actions"}}
{"name":"layer_list","arguments":{}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
```

Check that the accent changed and the other child stayed intact. Use the group ID for shared edits. To dissolve it call layer_ungroup with layer_id set to the group ID, then re-read layer_list. Use a Null instead when the artwork must stay on separate rows.
