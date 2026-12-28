# Check low-resolution playback and final framing

Read the active project and current display mode first. On a connected editor choose Quarter for lighter work. The modes are Auto, Full, Half and Quarter. A 1920 × 1080 project targets 480 × 270 at Quarter. Check editor_get again after the client reports its new UI state.

```jsonl
{"name":"editor_view","arguments":{"preview_mode":"Quarter","stage_tools":true}}
{"name":"editor_get","arguments":{}}
{"name":"timeline_set_playhead","arguments":{"frame":15}}
{"name":"project_preview","arguments":{"frame":15,"max_size":480}}
{"name":"timeline_review","arguments":{}}
```

For 3D scenes, `editor_view` also accepts `preview_3d_mode` with `Auto`, `Full`, `Half` or `Quarter`. Preserve this device preference unless the user requests a change.

Preview resolution controls the editor. The max_size of an MCP still is independent. Keep project_settings width and height unchanged. Compare the same frame at a larger max_size for fine text. Confirm motion and audio through a temporary MP4. Restore the user's previous preview_mode after diagnostics.
