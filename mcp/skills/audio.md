# Place and fade original audio

Read the media guide first. Check media_list for existing audio and source has_audio. Use audio_track_add once per desired asset or audio_extract on an existing video with an AAC track. Here $A is an audio layer starting at zero and lasting at least one second.

```jsonl
{"name":"media_list","arguments":{}}
{"name":"layer_get","arguments":{"layer_id":"$A"}}
{"name":"layer_update","arguments":{"layer_id":"$A","properties":{"muted_audio":false,"volume":80,"speed":1,"volume_keyframes":[{"time_sec":0,"value":0},{"time_sec":0.2,"value":80},{"time_sec":1,"value":80}]}}}
{"name":"editor_get","arguments":{}}
```

Volume runs from 0 to 200 and speed from 0.25 to 4. Place fade keys at actual project seconds. Check the source in-point and clip range after speed edits. Listen to a temporary MP4 across the fade and a marked beat. A PNG cannot verify sound. Never promise extraction when the uploaded original has no audio stream.


For user-authorized online speech synthesis, read [ElevenLabs voice-over](elevenlabs.md). Generated speech is placed as a real editable audio track using the native audio system.
