# Lookout

These original test scenes depict a small building with a beacon. They contain 11 visible parts and one fully transparent part. The roof uses free rotations and the flagpole uses a right-angle rotation. No Roblox assets, scripts or online downloads are required.

I generated the binary and XML fixtures with the Rust serializers from [rbx-dom](https://github.com/rojo-rbx/rbx-dom) 3.1.0. The place wraps the model in a Workspace. The model files have the model at their root. Lookout.rbxl uses LZ4, Lookout.rbxm uses Zstandard and Lookout-raw.rbxm uses uncompressed chunks.

Run `cargo test -p exomotion-app --lib spatial::import::roblox` to compare the imported geometry and render the archive round trip. Set `EXO_LOOKOUT_OUTPUT` to a new directory to also write a sample ZIP, PNG and MP4 with a recolored door and animated orbit.
