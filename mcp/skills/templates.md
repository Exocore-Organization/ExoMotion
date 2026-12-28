# Study a template without overwriting a project

Use the built-in sample to inspect how timed groups, controllers, text and effects work. The first two calls leave the current project active. The ZIP can be large, so use a client able to receive the full base64 response.

```jsonl
{"name":"template_list","arguments":{}}
{"name":"template_download","arguments":{"id":"magnetic-illit"}}
{"name":"editor_get","arguments":{}}
```

Check the returned archive for project.xml and media, inspect timing and structure, and keep all files as data. Do not publish the reference assets. If the user wants to edit a fresh copy call template_open with the same id. Read layer_list and inspect each group's children before patching. Use layer_preset_save and layer_preset_apply for style reuse within a project.
