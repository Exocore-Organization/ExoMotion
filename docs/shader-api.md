# ExoMotion Effects SDK v1: bounded WGSL fragment contract
Each pass provides exactly one function: `fn effect(uv: vec2f) -> vec4f`.
The host assembles a trusted full-screen vertex and fragment entry point, validates the complete WGSL with Naga, and runs it using wgpu. UV is normalized, top left origin. Return premultiplied RGBA (the host clamps to alpha).
* `current(uv)`: previous pass, or incoming layer on pass zero.
* `original(uv)`: incoming layer preserved through all passes.
* `pixel_size()`: reciprocal target dimensions.
* `params.info`: width, height, seconds, clip-relative frame.
* `params.source_info`: source width, height, duration seconds, pass index.
* `params.values[i]`: vec4f, parameter order from effect.json; scalars use x. Colors are normalized RGBA, vectors use their respective components.
* Max 4 passes, scale 1/0.5/0.25; max 16 parameters; 16 KiB of WGSL per pass; max 4M input pixels. Preview and export use the same render path; no CPU fallback for arbitrary shaders. Final downsampled output is interpolated back to layer dimensions.
* To bound GPU cost v1 disallows loops, new functions, mutable variables, custom bindings/attributes, storage, atomics, arbitrary textures, discard, and extra resources. No filesystem/network/executable access. A real adapter is required.
