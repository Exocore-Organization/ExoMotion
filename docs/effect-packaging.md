# Packages
`.exoplugins` is a ZIP containing manifest.json with format exoplugins and version 1, and effects/<folder>/effect.json with its declared sources.
Import also accepts a root-level effect, a single effect folder, multiple root folders, effects/ and ExoMotion/effects/ wrappers.
No nested paths except the supported wrappers, symlinks, unknown files, duplicate names/IDs, absolute paths, or archive traversal.
Max expanded package 16 MiB, individual files 2 MiB, 64 effects, 4 passes; actual GPU test before installation.
Existing effect conflicts fail without mutating installed files. Local explicit update requires matching folder and higher versionCode.
Transaction staging uses a hidden same-volume temporary folder; errors roll back renames in process. Crash recovery and stronger
external concurrent-writer handling are pending. Preserve copies of important unfinished source outside the authoritative directory.
