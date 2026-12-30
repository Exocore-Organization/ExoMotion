# Performance and limits
Custom shaders use the same offscreen GPU path for editor preview and export, including Naga validation and actual readback.
The wgpu device initializes lazily; up to 24 compiled pass pipelines cached. Pass allocations and readback are bounded per frame;
readback is synchronous to preserve effect stack semantics with ExoMotion's CPU compositor. This is not a claim of real-time
performance. Use 1/2 and 1/4 pass scales, fewer passes, and reduced preview quality on low-memory hardware.
The initial pixel limit is 4,194,304; no arbitrary CPU approximation is attempted. GPU absence/errors stop export instead of
pretending the shader worked. GPU pool reuse, device loss recovery and physical 32-bit/64-bit Android benchmarks are pending.
Run cargo test -p exomotion-app --lib custom_effects::tests::render_every_sample -- --ignored --nocapture on an actual wgpu adapter.
