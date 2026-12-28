# Review a temporary movie and return editable work

Read editor_get and timeline_review. Confirm the project ID and check a PNG before rendering. Use the project ID as project_id in project_export to guard against switching. This example requests a small MP4 for review. One export replaces the previous MCP result.

```jsonl
{"name":"editor_get","arguments":{}}
{"name":"timeline_review","arguments":{}}
{"name":"project_preview","arguments":{"frame":0,"max_size":480}}
{"name":"project_export","arguments":{"project_id":"$PROJECT","format":"mp4","width":640,"chroma":"420"}}
```

Save the returned id, poll export_status until ready, then call export_download with that id and offset 0. Decode each data_base64 chunk independently and advance to next_offset until eof. Verify total bytes and listen for sync before export_discard. Request format zip separately for project.xml, fonts and media. ZIP releases after the final chunk. Follow the media skill for exact transfer calls and limits. Final saves belong to the user.
