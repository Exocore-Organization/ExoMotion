# Keep a safe working copy

Check the active project and inspect the library before editing. Confirm its title, ID, duration and existing media. Compare the active ID again after a UI change. These discovery calls are read-only.

```jsonl
{"name":"home_get","arguments":{"sort":"date"}}
{"name":"project_list","arguments":{"compact":true,"query":"Blue Current","limit":100}}
{"name":"project_resume","arguments":{"project_id":"$PROJECT","limit":32}}
{"name":"project_inspect","arguments":{"project_id":"$PROJECT","offset":32,"limit":32}}
{"name":"editor_get","arguments":{}}
{"name":"media_list","arguments":{}}
```

For a request to continue, resume, finish, fix, or improve an existing edit, NEVER use project_create, template_open, project_duplicate or project_import unless the user explicitly asks for a new project/copy. List exact IDs and titles, ask the user if there are multiple or no matches, and use project_resume with the chosen ID. This never makes a new project. Read all project_inspect pages until next_offset is null; review actual layers, groups, transform/keyframe and effect counts, media, 3D stats and markers, then inspect the exact keyframes/scene data and render previews before editing. Use project_open only with the chosen existing id. For revisions use project_duplicate with a new title when authorized. This activates the copy. Use project_create for a new composition with title, width, height and integer fps, then project_settings duration_frames. Trash and restore use project_manage with ids and action trash or restore. Never empty Trash automatically. Permanent removal requires explicit confirmation of the exact trashed ID.
