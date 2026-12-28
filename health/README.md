# ExoMotion playback health

Enable **Home → Settings → Playback stats** for a preview-only readout. FPS counts editor updates while playing. RAM is the current editor process resident set. Peak is its lifetime high water mark. Both are in MiB. FFmpeg subprocesses and dedicated GPU memory are outside those counters.

## Reading the preview bar

Play or scrub a composition. The thin strip along the top of the timeline ruler moves with the clips on desktop and mobile.

- **Green** means the editor can replay the frame from prepared drawing commands and textures in memory. Playback can skip decoding that frame and rebuilding its effects. The GPU still draws the frame. Pausing can replace a lower-detail preview with a sharper one.
- **Blue** means the frame still needs rendering. Skipped frames and pending video seeks stay blue. There is no disk cache.

Changing a layer, undoing an edit, receiving an MCP layer edit or changing the viewport clears outdated frames. The editor draws the selection, guides and controls separately. Export always renders from the project.

The cache holds up to 720 frames and uses at most one twelfth of the preview budget. Additional ceilings are 24 MiB on Economy devices, 64 MiB on other phones and tablets running Android, and 160 MiB on other desktops. The editor counts shared textures once, evicts the least recently used frames first and limits the cache to 8 MiB under elevated pressure or severe Android heat. High memory pressure releases the cache and hides the bar until preview caching can resume.

Run `cargo test --locked -p exomotion-app --lib frame_cache` to check the bar, reverse MP4 seeks, shared images, eviction and local and remote edits. Set `EXOMOTION_CACHE_CAPTURE` to an existing directory to save the phone and desktop layout captures.

## Choosing a budget

Open **Home → Settings → Preview RAM budget**. Choose **Auto** for startup sizing or a preset to reveal the **Custom** MiB field. Tap the number to enter a value. The choice persists in the library's `settings.json`. Older libraries start in Auto. The live readout shows the active profile, logical CPU parallelism, usable RAM and the selected graphics adapter.

The limit is a soft target for the editor's resident memory. At 75% the editor reduces preview work. At 90% it also evicts inactive assets. A large project, an import or export can exceed the target. The app never preallocates this amount or kills an open project to enforce it. A system low-memory warning takes priority over the chosen budget.

Before opening the library, the app checks available CPU parallelism, the graphics adapter selected for the window, its texture limit and the system RAM. The following fractions are starting points, rounded down to multiples of 64 MiB. Frame timing and memory pressure continue to adjust the preview while you work.

| Profile | Desktop | Android |
| --- | --- | --- |
| Economy | 1/16 | 1/16 |
| Balanced | 1/8 | 1/10 |
| Performance | 1/6 | 1/8 |

Auto normally starts at 256 MiB or higher. A manual target ranges from 128 MiB to half the detected RAM, rounded down to 64 MiB steps at the upper end. For example, a 64-bit desktop with 128 GiB **usable** RAM can select up to 64 GiB. A 32-bit process is limited to 1536 MiB. Missing RAM data gives a conservative 2048 MiB upper bound. Moving settings to a smaller device clamps the effective target.

Vulkan on discrete GPUs reports the sum of device-local memory heaps. DirectX 12 uses dedicated video memory. Shared graphics memory is never added to system RAM. The displayed GPU figure is capacity, independent of current free VRAM. Unknown or shared values are omitted. These hardware hints affect the starting quality and cannot predict a project's frame rate.

The editor samples memory during startup and at most once per second thereafter, even when the overlay is hidden. Linux reads process RSS and high water mark, system available RAM and the tightest readable cgroup v2 limits. Android combines accessible procfs counters with the system memory report. Severe thermal conditions on Android 10 and later also reduce preview work. Windows uses process working set counters and available physical RAM. Missing counters are omitted. Frame pacing still works without them.

Platform references include [Rust parallelism](https://doc.rust-lang.org/std/thread/fn.available_parallelism.html), [Android memory](https://developer.android.com/reference/android/app/ActivityManager.MemoryInfo), [thermal status](https://developer.android.com/reference/android/os/PowerManager#getCurrentThermalStatus()), [Vulkan memory heaps](https://docs.vulkan.org/refpages/latest/refpages/source/VkMemoryHeapFlagBits.html) and [DXGI adapter memory](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/ns-dxgi-dxgi_adapter_desc).

## What changes under pressure

* The editor reduces the working resolution of interactive filters and backdrops and uses fewer shutter samples. Pausing restores a larger preview. The export renderer keeps its independent full-quality limits.
* High pressure also limits video preview resolution, loads smaller still previews on project open, and releases decoded audio without active voices. The original assets, timing and active audio remain intact.
* The effect gallery and media posters evict least recently used entries by count and byte size. The gallery budget scales from 12 to 8 to 4 MiB. The poster budget drops from 4 to 2 MiB. The budgets describe texture payloads. Actual driver allocation can differ.
* Lower pressure must persist for five samples before the editor restores its larger budgets. A historical peak cannot hold the editor in reduced quality.
* Filter and backdrop uploads live through the current paint. The compositor frees them after drawing, including during offline rendering.

The typed caches, shared frame-boundary sample and delayed recovery use ideas from the supplied DBSP circuit cache, builder and worker runtime. ExoMotion implements these directly in Rust without embedding Feldera, the DBSP scheduler or its storage system.

## Running the checks

From the workspace root, run

```sh
cargo test --locked -p exomotion-health
cargo run --locked -p exomotion-health --example probe
cargo test --locked -p exomotion-app transient_effect_uploads
```

## Optional MemCordon 0.4.1

MemCordon is a separate command supervisor. Hard limits can terminate a workload. Use it only on isolated tests or builds with disposable output. An editing session never starts under a hard limit automatically.

Use a trusted local source folder or install the command on PATH. The build below uses its own lockfile and places the tool under target/health. The native app has no dependency on Downloads or the MemCordon CLI.

```sh
bash health/memcordon.sh build "$HOME/Downloads/memcordon-0.4.1"
bash health/memcordon.sh doctor
bash health/memcordon.sh plan +1GiB
bash health/check.sh
```

The Linux smoke test uses a small probe under three cgroup v2 limits. These limits apply only to the probe. It checks whether the app can see each limit. The supervisor needs a delegated memory controller. The wrapper returns supervision failures to the caller and never retries a failed workload without its limit.

For another worker, use `bash health/memcordon.sh run +2GiB -- command arguments`. Reports under `target/health/report-*.json` can include command arguments. Keep secrets out of those arguments. A cgroup peak covers the worker and descendants and can include file cache. Compare it only with measurements made the same way.
