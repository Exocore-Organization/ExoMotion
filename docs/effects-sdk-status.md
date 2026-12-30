# Open Effects SDK development checkpoint

This is an incremental development branch, not a published release or production-complete SDK.

## Verified on Linux x86_64
* Rust formatting and compilation checks; Clippy completed with warnings (existing code and SDK style suggestions).
* Real wgpu OpenGL llvmpipe (LLVM 19.1.7 software adapter) shader validation, pipeline creation and pixel readback: 15/15 samples produced visible changes and repeated renders matched exactly.
* Final 320×200 warm single-frame timings (software renderer, debug test build): 9.63–54.18 ms; first compile/render 65.83–273.04 ms. Full four-test child process peak RSS 130.90 MiB. These are not measured claims for a mobile device or discrete GPU, and are not release-size or FPS guarantees.
* Four shader/package tests, including root/single/multiple effects, effects/ and ExoMotion/effects/ wrappers, official manifest, malformed WGSL and traversal rejection.
* 29 custom SDK MCP tools exercised over native JSON-RPC/HTTP (creation, validation, real preview, benchmark, source inspection, duplication/fork, update, export/import, registration, dynamic layer controls and keyframes).
* Existing 87-tool MCP HTTP regression, docs example/schema test and remote permission test passed.
* Native RGB Split project comparison: 853 changed pixels; Text Glow clean recipient import/reopen preview matched byte-for-byte. Actual exported MP4 frame 12 had mean RGB absolute error 0.067 / 255 versus matched PNG preview (894 affected pixels).
* Installed all 15 real sample effects and captured native Browser/Studio screenshots at mobile-width 360×780 and desktop 1280×800. Generated 15 WebP thumbnails, one portable 141,560-byte .exoplugins collection. PNG/JPEG imports remain accepted.
* Android Java sources compiled against API 35 (source/target 11); isolated Rust JNI method signatures typechecked with JNI 0.21.1. This is not an Android APK build or a device test.

## Pending before production release
* Physical Android verification of persistent SAF permissions, exact folder selection, MIME providers, scoped storage, service/Activity concurrent writes, process restart, permission revocation, and ARMv7/aarch64 GPU/render behavior. All Android ABI builds and signed update validation remain pending.
* Native Drive picker is manual sharing/import/export. Direct OAuth, Drive folder upload, verified sharing links, link permission management, and external share-to-app intents are not implemented.
* Full feature coverage: optional project archive bundling of custom effect packages, automatic crash recovery, safe mode, per-file draft editing/removal, dependency resolution, conditional visibility/grouping, full visual preset/multipass management, per-parameter animated vector/color UI, timeline live cache coordination after external source edits, optional animated thumbnails, richer browser sorting and recently used effects.
* Runtime is a conservative fragment-only WGSL subset with fixed bindings, bounded pass/texture limits. Arbitrary CPU shaders, audio/texture inputs, native code, PBR/compute, and unrestricted loops are not exposed. Synchronous readback preserves shared preview/export semantics; actual low-end device profiling, async compilation and texture pooling need more work.
* Do not publish as official until all intended platform and security checks pass.

## Responsive Effects UI refresh (development branch)
- Native library now has All / My effects / Built-in filters. All shows an installed custom-effect preview row first, with a one-tap route to the full gallery; My effects includes category filtering. Search and favorites remain functional across the library.
- Compact adaptive custom cards retain real WebP artwork, author/version, Apply, Edit, Share and favorite controls. Built-in cards retain their existing gallery art and truthful compatibility status. Thumbnail updates replace cached texture handles for the same effect ID.
- Studio separates Controls, Shader and Metadata, includes version editing, real before/after preview, compiler messages and save controls. Source edits clear stale preview results.
- Native desktop-width and mobile-width capture passed (1280×800 and 360×780, three views each). Tap tests for library tabs at both sizes, responsive card widths, phone search/back, preset selection, package validation, all 15 GPU effects, SDK MCP workflow and actual Text Glow MP4 preview/export parity passed. Screenshots are Linux-native captures at the specified sizes, not physical Android testing. No new runtime dependencies or official release.

## Full-page Studio and shared-folder setup (development)
- Native full-page Effect Studio replaces the floating window. Create starts in the WGSL tab; syntax highlighting for WGSL and JSON, actual compile/preview, save, and unsaved-draft discard confirmation. Browser and timeline are not rendered behind the Studio.
- Four external community buttons use pinned Simple Icons vector brand marks rendered into small lossless WebP assets; exact URL tap regressions retained.
- Removed Folder button. Android uses a one-time narrow Storage Access Framework grant for primary:exocore, primary:exocore/ExoMotion, or the exact effects directory. Missing nested folders are created automatically under a granted parent, preserving the same authoritative shared path. The root, Download, Android, unrelated folders and secondary volumes are not accepted. A user may need to create the top-level exocore directory in the Android picker once; no broad all-files permission is requested. The storage banner can retry after permission denial or revocation. Physical Itel RS4 verification still pending.
