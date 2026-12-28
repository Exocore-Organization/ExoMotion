# Keep a safe working copy

Check the active project and inspect the library before editing. Confirm its title, ID, duration and existing media. Compare the active ID again after a UI change. These discovery calls are read-only.

```jsonl
{"name":"home_get","arguments":{"sort":"date"}}
{"name":"project_list","arguments":{}}
{"name":"editor_get","arguments":{}}
{"name":"media_list","arguments":{}}
```

Use project_open with the chosen id. For revisions use project_duplicate with a new title when authorized. This activates the copy. Use project_create for a new composition with title, width, height and integer fps, then project_settings duration_frames. Trash and restore use project_manage with ids and action trash or restore. Never empty Trash automatically. Permanent removal requires explicit confirmation of the exact trashed ID.
