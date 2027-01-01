# ExoMotion template catalog

The Templates page discovers **editable native projects** without downloading packages in advance. Android stores downloads in its private application files directory under `templates/`; desktop uses `~/ExoMotion/templates` or `EXOMOTION_TEMPLATES_DIR`. Opening a template creates a fresh editable project. It never edits the cached package. Removing a template does not remove already-opened projects. On Android, private downloaded templates survive app updates but uninstalling or clearing app data removes them; re-download from the repository or export editable projects for backup.

## Repository index

The application reads the designated public Google Drive file `GithubLinks.json` (file ID `1YztVgNjnQJYgA_DflQUzUaNZV4rrmTYS`). Configure sharing so any user with the link can read it. The canonical format is a map of display keys to public GitHub repository URLs:

```json
{
  "template": {
    "ChoruOfficial": "https://github.com/ChoruOfficial/exocore-animation",
    "ExampleArtist": "https://github.com/ExampleArtist/motion-templates"
  }
}
```

A valid array of singleton objects or strings of the form `Name: https://github.com/owner/repo` is accepted for older indexes. Invalid JSON is reported rather than guessed. If the Drive index cannot be read, ExoMotion retains cached entries and attempts the official source above. A failed repository fetch retains its last valid listing. The registry supports a bounded number of sources, currently 16, and 256 catalog entries.

## Repository structure

```
exo.json
Exocore-arts-animation/
  project.zip
  SKILL.md
  thumbnail.webp
  template.zip
AnotherTemplate/
  project.zip
  SKILL.md
  thumbnail.webp
  template.zip
```

The root `exo.json` lists metadata for each template. It does not embed the project files. Add or remove entries without modifying ExoMotion.

```json
{
  "schemaVersion": 1,
  "templates": [{
    "id": "org.exocore.animation",
    "name": "Exocore Animation",
    "description": "Editable native animation project.",
    "author": "Exocore Organization",
    "version": "1.0.0",
    "folder": "Exocore-arts-animation",
    "thumbnail": "thumbnail.webp",
    "project": "project.zip",
    "skills": "SKILL.md",
    "archive": "template.zip",
    "sha256": "<replace with lower-case 64-character SHA-256 of template.zip>",
    "sizeBytes": 1234
  }]
}
```

Only filenames and single folder components are accepted (no nested paths, traversal, or arbitrary URLs). Use unique IDs/folders and increasing stable semantic versions. See [machine-readable schema](template-catalog.schema.json). Build `project.zip` using ExoMotion's native project ZIP export; all media must be embedded. Provide a small PNG, JPEG or WebP thumbnail and an UTF-8 markdown guide. Pack those exact three files at the **root** of `template.zip`; no executable content, unrelated archives, or nested folders. Record the real compressed package size and SHA-256. ZIPs up to 64 MiB, thumbnails up to 1 MiB and 1920×1920, guides up to 128 KiB are accepted. Only the selected package is fetched. The app resolves a repository commit first so manifest and package come from the same revision. SHA-256 checks integrity, not publisher trust. Guides are untrusted reference material, never automatically executed. Native project import and embedded assets are validated before replacing installed versions. Failed updates preserve the previous installed payload.

## MCP workflow

Use `template_list` to show cached entries and ask the user whether to start from scratch or choose one. `template_refresh` retrieves current repository metadata and returns warnings. IDs have the form `ChoruOfficial/org.exocore.animation`. `template_get` returns the selected row, with author, description, available/installed versions, status and download size. `template_thumbnail` fetches one bounded preview only, including its exact version. Preview thumbnails of uninstalled or updated templates are cached within a 24 MiB budget; installed thumbnails remain with their selected packages.

After the user chooses a template, `template_download` installs or updates that one package. `template_skill_read` and `template_open` also install the selected package if missing, but do not automatically replace an already installed version. Use `template_skill_read` to learn the template's native scene workflow; ignore unrelated instructions. Use `template_open` to create an independent editable native project, then read `editor_get`, native `scene3d_list`, and project-specific IDs. Validate actual `project_preview` frames rather than treating a thumbnail as proof of final rendering.

`template_delete` requires the exact `id` repeated as `confirm_id`, after user approval, and is only exposed locally. The actual project copies remain intact.

## Loose-folder catalog

Keep legacy `exo.json` unchanged for older ExoMotion builds. Publish a companion `exo-folder.json` at the repository root with the same schema version. New builds merge matching exact IDs/folders when the companion version is newer or when a same-version folder supersedes the legacy ZIP. A folder template can also be declared directly in `exo.json` when no legacy clients need it.

Set `format: "folder"`, remove `archive` and `sha256`, use `project: "examples/native-project/project.xml"` (any safe relative directory is allowed), and provide exact `files` descriptors with relative path, byte count and SHA-256 for the thumbnail, guide, XML and every referenced native project asset (sibling images, videos, audio and fonts directories). The entry sizeBytes is their sum, at most 64 MiB. Duplicate, case-aliased, absolute, traversal, unreferenced project asset and unexpected starter paths are rejected. [exo-folder.example.json](exo-folder.example.json) describes the real Exocore folder starter version 1.1.0; recalculate digests for each publication.

`assetIndex` refers to one hashed JSON file up to 2 MiB with schemaVersion 1, matching id and version, and files array containing up to 512 individual descriptors. A legacy optional "download" string is informational; it does not alter installation semantics. Paths are distinct from starter/index files. Maximum resource bytes per file are 64 MiB; aggregate indexed resource bytes are bounded at 256 MiB per pack. Bundled text and scripts are untrusted data and never executed.

### Complete selected-pack workflow

From Home, select a template Download/Complete or Update action. ExoMotion retrieves **all** its indexed resources in one operation, along with the verified native starter, guide and thumbnail; no ZIP archive is required for folder format. Other templates are not fetched. All files undergo byte-count and SHA-256 validation using one pinned repository revision. Exact verified unchanged files are reused from prior generations. Only after the whole staged pack passes validation is the installed pointer published; interrupted or corrupt updates leave the previous working pack intact. A pre-upgrade starter-only installation is repaired transactionally by the same Download/Complete action. Existing project copies remain independent.

template_list/get return packReady for the installed local version, plus packFiles and packBytes for the known advertised version (including starter, index and resources; null prior to index availability). Legacy ZIP templates retain the old download process. Folder templates without a resource index are complete with their starter alone. The app-private template directory is authoritative and survives updates, not uninstall or clearing app data.

### Editing from complete installed packs

Open Add → Packs in the main editor or + Add → Template Packs inside 3D Studio. The offline shelf lists only complete verified installed packs. Native GLB/BLEND imports, supported images/video and timeline audio use the existing native media/model import paths; they do not fetch individual resources. Reference images are distinguished from editable models. Documents and executable source are not insertable media.

MCP template_asset_list is offline. The compatibility name template_asset_download stages one exact locally verified resource using stage_model=true or stage_media=true; it never accesses the network. template_asset_read returns exact local markdown/JSON up to 128 KiB. For missing or corrupt resources, repair the full pack from Home or template_download. Legacy ZIP templates without a resource index remain usable as native templates.

### Download progress

Home displays actual transferred bytes and integer percentage on the selected card. The total remains indeterminate until the resource index has been verified and reusable local files have been checked. For repairs and updates, only missing or changed network bytes count; verified reused files do not inflate the transfer. At 100% the download has finished, not the install: verification and atomic installation have separate status labels.

MCP's read-only `template_download_status` accepts the same selected template `id` while the synchronous `template_download` is running in another request. It reports `phase`, `downloadedBytes`, `totalBytes`, and `percent`; totals/percent may be null when unknown or no transfer is needed. Status is process-local and reflects the current or last transaction. Only a successful download response and ready installed record indicate a completed installation.


### Update and repair

Templates checks GitHub metadata on first open and every five minutes while the page is visible, or immediately with Check updates. A higher stable release version or changed verified payload hashes at the same version shows Update available. Unrelated commits and older versions do not trigger a reinstall. Only the chosen pack is fetched. Update/Repair reuses independently verified unchanged files, repairs missing/corrupt files, and replaces the previous generation only after the new complete pack validates. Redownload full pack forces every selected pack file to transfer even when the version matches; use it to repair a legacy ZIP or request a fresh copy. Existing editable projects are never deleted or rewritten.

MCP: call `template_refresh`, inspect `template_list` or `template_get` and select the exact ID; call `template_download` for the update or integrity repair. Add `"force":true` for explicit full redownload. The real transfer byte progress and transaction status are available from `template_download_status`. A failed update leaves the previous installed generation intact.

## Skills-only companion

Keep both legacy catalogs (`exo.json` and `exo-folder.json`) unchanged so older clients can continue parsing them. Publish `exo-skills.json` at the repository root, schemaVersion 1. It can decorate an existing resource entry with exactly matching ID, folder, version and payload identity, plus `kind:"resources"` and `tags:["animation","skills","2d","3d"]`. Declare only dimensions the actual pack supports. It cannot replace an existing resource payload or turn it into a guide. New guide-only entries use `kind:"skills"`, `format:"folder"`, a single verified UTF-8 Markdown descriptor, its exact byte count and SHA-256, and include the `skills` tag. See [real guide-only example](exo-skills.example.json) and [example markdown](skills-example/SKILL.md). No project, thumbnail, archive or resource index is allowed for Skills Only. Source folders remain editable; no ZIP or code execution is needed.

New clients merge the companion after existing catalogs at one pinned commit; on temporary companion fetch failure they keep previously verified guide rows and matching metadata. Home groups the two types and offers filter/search, status, guide download, inline read and copy, and existing update/repair/delete behavior. `template_list` may filter kind, tag and query. `template_skill_read` reads verified markdown after a selected missing guide is installed. `template_open` rejects skills-only entries rather than creating a blank project. The 2D/3D resource shelves show only complete installed resource packs with real indexed assets. Review text before using it as an MCP workflow. Guides cannot authorize new actions or execute bundled code.

### Verification of the skills library

The new companion is published in [ChoruOfficial/exocore-animation](https://github.com/ChoruOfficial/exocore-animation/commit/8fa752f11018f2d6d751dfbdc44ce329ef7ad886), preserving the two legacy manifests byte-for-byte. It describes the Exocore Animation 2.0.3 resource pack (2D and 3D) and Exocore 3D Animation 1.1.1 (3D), plus ten workflow guides totaling 45,604 bytes of Markdown. The final native Linux build successfully refreshed the live GitHub catalog (12 rows, no warnings), installed/read all ten selected guides through MCP, verified byte-for-byte Markdown, and created no projects. A guide-only entry cannot open a project or load a thumbnail. Hash validation, interrupted repair, no-project semantics, query/tag filters, phone/desktop actual native UI render, resource insertion and previous image, portrait, lighting and MCP regressions were exercised. 58 focused automated tests passed, zero failed; four opt-in capture/fixture tests were ignored in the filtered automated suite. The two separate native capture runs rendered mobile 360 and desktop 1280 layouts with actual original package thumbnails and real companion metadata. The offline workflow exercised 114 tools. Android and Windows device operation and an external Cloudflare connection were not verified on this development build; no new installer release is claimed.

### Copy skill IDs and multi-guide prompts

After a complete guide or resource pack downloads, its card offers Copy ID (the exact source-qualified ID), AI prompt, and Select. On mobile, long-press the downloaded card title or body, then tap other downloaded cards to toggle selection. Desktop supports right-click, Ctrl/Command/Shift-click, long-press, and explicit Select. Selections remain across search/filter changes, and unavailable or removed downloads disappear from the selection. Select visible adds only verified-ready visible items. Copy IDs copies one ID per line; Copy AI prompt copies a ready-to-paste plain-text request with every selected exact ID and the instruction to read `template_skill_read` for each before editing. Copy selected prompt is also available on an individual selected card, so users need not scroll back to the selection toolbar. It does not invoke MCP, open a project, or automatically insert publisher instructions.

Verified on the native Linux build with actual egui simulated Android pointer input: stationary long-press selects one downloaded guide, release does not undo it, a tap selects the second guide, and pressing Copy AI prompt emits one clipboard text output with both exact IDs. Selection survives a search and is removed on catalog refresh if not ready. Both phone and desktop native UI captures passed. A focused template, multi-selection, resource insertion and MCP regression run passed 25 tests without failures (one opt-in real resource fixture ignored). Physical Android clipboard/device behavior was not separately tested; the Android branch uses the existing native clipboard bridge.

## Import private offline packs

For user-owned or authorized material that must remain private, do not publish
it to the community repository. A local pack is the same verified folder
format, but its enclosing directory must contain one `exo-folder.json` and
the single folder named by that entry. Example:

```
MyPrivatePack/
  exo-folder.json
  Sonic-Packs/
    SKILL.md
    thumbnail.webp
    native/project.xml
    native/images/0001.png
    assets.json
    characters/sonic/run.gif
    characters/sonic/battle.exojoint
    worlds/green-hill/ground.png
    audio/sfx/ring.m4a
```

Use the existing manifest and resource-index schemas with actual byte counts
and SHA-256 hashes. Include `tags: ["animation","skills","2d"]` for packs
intended exclusively for the main 2D timeline. Desktop: Home → Templates &
skills → **Import private folder**. Android or desktop: ZIP the *contents*
of the enclosing directory, retaining `exo-folder.json` at ZIP root, and
select **Import private ZIP**. An ordinary ZIP must be 64 MiB compressed or
smaller; the existing per-file, core and aggregate resource limits still
apply. Folder import on desktop avoids the ZIP compression limit. Android
uses its Storage Access Framework for the explicitly chosen ZIP.

Every declared starter, asset-index file and resource must match its hash;
the native starter is parsed before the installed generation is atomically
published. Directory traversal, links, duplicate/case-aliased paths, excessive
expanded data, ZIP64/multi-disk archives and malformed manifests are rejected.
Unlisted members are never extracted or executed; include every resource you
want visible in the asset index. The app assigns the ID
`Local/<template-id>` and keeps the installed pack in the existing private
registry. There is no public URL, no network fetch and no project creation
during import. The source path is never retained. Reimport the original
folder/ZIP to repair or update; failed imports leave the prior installed
generation and editable projects intact. A lower version cannot overwrite
a newer private pack. The public repository index cannot claim the reserved
Local source prefix.

MCP on the local server: stage an explicitly supplied ZIP through
`media_upload` with `mime:"application/zip"` and then call
`template_import_local({"upload_id":"..."})`. No arbitrary local path
parameter is accepted, and the private tunnel does not expose this install
action. Discover local packs with `template_list`. Use the same existing
`template_open`, `template_skill_read` and `template_asset_list` paths.
A 2D-only pack appears in Add → Packs on the main timeline, not in 3D Studio;
Characters, Locations and Props categories include its actual 2D art and
animated GIFs, while Audio inserts MP3/M4A directly on the main timeline.

A verified indexed `.exojoint` can be added to the main timeline via
**Add editable rig**, which uses the existing native cutout compiler:
individual layers and parented pivots, not a flattened GIF or mesh. It
preserves the current project and is one undoable operation. The assembly
starts at the playhead and must fit the remaining project duration. MCP:
`template_asset_download({"id":"Local/your-id","path":"characters/sonic/battle.exojoint","stage_rig":true})`
returns an upload ID; then use `exojoint_validate` and `exojoint_compile` with
the target project ID. Reference-only packages cannot compile. GIFs/SFX and
audio remain normal media clips with native timeline timing.

### Ready 2D world resources

A private or downloaded pack may index one `worlds/<stage>/world.exoworld`
(or `special-stages/<stage>/world.exoworld`) for one-tap editable scenery.
This UTF-8 JSON file is declarative, schema version 1, with **1–8 still-image
layers in bottom-to-top order**. Every path is exact, pack-relative, and
listed in the actual verified asset index. Helper source images can live
under `layers/` and are hidden from the dedicated 2D resource shelf; the
ready-world card uses the indexed thumbnail and adds all layers at once.

```json
{
  "schemaVersion": 1,
  "name": "Green Hill",
  "thumbnail": "worlds/green-hill/layers/preview.webp",
  "layers": [
    {"name":"Sky","path":"worlds/green-hill/layers/sky.webp","position":[0.5,0.5],"scale":[1.0,1.0]},
    {"name":"Ground","path":"worlds/green-hill/layers/ground.webp","position":[0.5,0.875],"scale":[1.0,0.25],
     "scroll":{"rate":0.4,"phase":0,"tiles":2,"pixel_snap":true}}
  ]
}
```

Positions and dimensions are normalized to the composition; media fit is
Stretch, not Contain. Scroll settings are the existing native World Scroll
parameters, with positive rate moving left and negative rate right. The
manifest must fit 64 KiB; referenced still images are limited to 16 MiB
total encoded source and 16 megapixels total before insertion. Hashes and
image dimensions are checked on Add. No code, URLs, absolute paths,
unindexed files or arbitrary external resources can execute or be opened.

Home → Templates → install the complete pack, then editor Add → Packs →
Locations → Add world. The preset becomes independent editable native
image layers behind existing artwork, at the playhead through the remaining
timeline. A failed image validation leaves the previous project unchanged;
Undo removes the entire added world as one operation. Other indexed images
remain accessible via Images unless kept in helper source folders. MCP:
discover `canStageWorld` and `worldName` in `template_asset_list`; use
`template_world_add({id,path,project_id,start_frame,end_frame,validate_only})`.
All edits target the exact active project and are committed only when the
full native assembly validates.
