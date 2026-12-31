# Expanded native model import compatibility

This change starts from v1.1.0 (`3ffe692`). The ordinary 20,000-triangle
import ceiling no longer applies to standalone GLB, glTF, OBJ, FBX and
supported static BLEND meshes. They use the existing packed scene store.
The native format still has a one-million-triangle scene capacity; model
transfer and source GLB buffers are bounded at 64 MiB. Available-memory
checks are performed before large decode allocations. This is not an
unlimited import guarantee or a guarantee of smooth playback on every phone.
The independent Roblox companion budget remains unchanged.

GLB/glTF recognizes texture-transform and common appearance-only
extensions, triangle strips and fans, mesh quantization, validated sparse
accessors and vertex colors (averaged into each native face). Known visual extensions not implemented by the native renderer are reported in the import note. Required geometry compression (Draco/Meshopt), points/lines,
unknown required extensions, and malformed inputs remain explicit failures.
Core embedded base-color textures (PNG/JPEG/WebP), UV0/UV1, supported texture transforms, authored normals, scalar roughness/metallic approximations, scalar emissive factor/strength (capped at 4), and alpha cutouts are retained. Rigid node origins and mesh parent links are retained; weighted skinning and source animation clips are distinct unsupported capabilities. Native texture axes are capped at 2048, encoded bytes at 16 MiB per texture, and decoded+encoded texture budget at 48 MiB per scene. External image URLs, full PBR/material graphs, normal/metallic/roughness/occlusion/emission maps, IBL, source lights and arbitrary alpha blending remain outside the supported subset.

The Android native BLEND decoder is a bounded static mesh reader, not
Blender itself. It cannot evaluate arbitrary modifiers, scripts, node graphs,
parented or unsupported scene layouts. Its compressed-file unpack limit
remains 32 MiB. The new triangle capacity removes one old reason for
rejection; unsupported .blend files must still be diagnosed separately.
Android picker staging and device memory/performance must be tested on a
matching APK and phone.

## Validation

Run from the workspace root:

```sh
cargo fmt --all -- --check
cargo build --locked
cargo test --locked -p exomotion-app --lib spatial::import
cargo test --locked -p exomotion-app --lib mcp_glb_camera_reopen_export
cargo test --locked -p exomotion-app --test studio_stdio
# Optional: existing sample pack root with the documented BLEND fixtures.
EXO_MODELS=/path/to/ExoMotion-3D-Samples cargo test --locked -p exomotion-app --lib mobile_blend_reader -- --ignored --nocapture
```

Verified on Linux x86_64 with Rust 1.101.0 and FFmpeg:
- 16/16 enabled importer tests passed (two optional fixture tests ignored in
  that run). The BLEND fixture test was run separately and passed on three
  static models.
- Native in-process and binary stdio MCP integration tests passed, including
  the earlier legacy specular-glossiness example and archive persistence.
- All 17 original/Assimp/Khronos sample-pack model imports passed native
  MCP preflight, including split glTF with local BIN companions.
- Synthetic one-million repeated-triangle GLB preflight completed in 2.521
  seconds. One-million-and-one correctly returned the scene-capacity error.
  A 20,972,036-byte GLB passed. These are boundary fixtures, not realistic
  phone performance benchmarks.
- Reported lantern GLB (3,456,280 bytes, requires KHR_texture_transform):
  old loader rejected the extension. Updated native preflight and commit
  preserved all 78,978 triangles and 10 objects, with no simplification.
  Camera animation, save/reopen, editable ZIP import, and 24-frame 480x480
  H.264 MP4 succeeded. Tested process peak RSS 72,642,560 bytes
  (~69.3 MiB). That historical v1.1.5 preview omitted texture appearance; the native texture update has its own regression tests.
  The source asset is not included in this patch.
