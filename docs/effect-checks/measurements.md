# Native effects measurements · 27 December 2026

Linux x86-64 on an Intel Celeron N5100, 7.5 GiB RAM and Intel UHD Graphics (JSL). The local Debian package executable (`d8014a01bcb1`) ran first, then the Linux release build (`7c0f37aafce6`). Other audit work ran concurrently. These are single observations under load, insufficient to infer a speedup or a regression. There are no physical Android or Core i3 results.

## Window startup

Each process opened a private empty library under Wayland with Vulkan. The sampler read 80 samples at roughly 50 ms intervals. First render-node access measures initialization, not time to first presentation. The final sample is a short startup observation. Long-term idle memory and frame pacing remain unmeasured. DRM counters describe shared system memory and can overlap with process RSS.

| Metric | Baseline | 251 operations |
|---|---:|---:|
| Linux executable, bytes | 22,791,928 | 22,590,200 |
| First render node observed, ms | 1,552 | 616 |
| Final RSS, KiB | 95,852 | 96,824 |
| Peak RSS, KiB | 97,436 | 98,272 |
| Peak DRM total, KiB | 215,180 | 227,628 |
| Peak DRM resident, KiB | 214,352 | 214,400 |

The unsigned ARM64 release preview is 18,537,184 bytes. A comparable unsigned baseline was unavailable. Package inspection found the complete descriptor and artwork pack in the Linux executable and the APK native library.

## Preview requests

The stdio client creates one 320×180 chart layer at 24 fps and requests frames 1 through 20 after a frame-zero warm-up. Times include image encoding and transport. Requests per second are derived from the median and do not measure interactive playback FPS. Peak RSS is the server process high-water mark. Baseline Exposure left the entire image unchanged. In the new build its center RGB changed from (64, 100, 144) to (128, 200, 255).

| Build | Effect | Median ms | Requests/s | Peak KiB | PNG changed |
|---|---|---:|---:|---:|---|
| Baseline | boxblur | 175.65 | 5.69 | 20516 | Yes |
| Baseline | exposure | 111.94 | 8.93 | 20468 | No |
| Current | boxblur | 221.2 | 4.52 | 20700 | Yes |
| Current | exposure | 221.2 | 4.52 | 20808 | Yes |
| Current | viewer360 | 153.28 | 6.52 | 20928 | Yes |
| Current | reorient360 | 211.4 | 4.73 | 20548 | Yes |
| Current | vrcombined | 322.99 | 3.1 | 20784 | Yes |
| Current | polar | 345.81 | 2.89 | 20548 | Yes |
| Current | hexagontilerotate | 347.23 | 2.88 | 20572 | Yes |
| Current | hexagontileshift | 251.27 | 3.98 | 20448 | Yes |
| Current | hexagontiling | 463.63 | 2.16 | 20532 | Yes |
| Current | hexgrid | 272.05 | 3.68 | 20724 | Yes |
| Current | cube | 239.1 | 4.18 | 20820 | Yes |
| Current | glow | 273.58 | 3.66 | 21248 | Yes |
| Current | bend | 454.25 | 2.2 | 22108 | Yes |
| Current | fractalwarp | 514.41 | 1.94 | 20656 | Yes |
| Current | volumetricclouds | 1825.85 | 0.55 | 20416 | Yes |
| Current | halftone | 323.95 | 3.09 | 21000 | Yes |

## Reproduce in an active Wayland session

Use an extracted previous package under the baseline directory. The benchmark reads the old Exposure parameter name only for paths containing `baseline`.

```sh
old=target/effect-audit/baseline/usr/bin/exomotion
new=target/release/exomotion
python3 scripts/measure-effect-startup.py "$old" "$new"
python3 scripts/measure-effect-preview.py "$old" "$new"
python3 scripts/measure-effect-preview.py --spatial "$new"
```
