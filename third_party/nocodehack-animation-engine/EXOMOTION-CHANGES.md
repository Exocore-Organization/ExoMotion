# NoCodeHack Animation Engine attribution
Upstream: https://github.com/nocodehack/animation-engine
Source revision: 6f317821e63c1afcaac873d3973aebe5cab3b87d
License: Apache-2.0 (LICENSE and NOTICE retained here).

ExoMotion's native advanced rendering implementations adapt techniques and shader expressions
from engine/renderer/shaders/model.frag.glsl, common.glsl, costume.glsl and finish.frag.glsl.
They have been modified for Rust/WGSL and ExoMotion's native editable scene, premultiplied
coverage, normalized model coordinates, bounded textures and GPU device capability constraints.
The new planar geometry reflection, ACES-fit filmic transform, procedural material controls
and local illumination are independent ExoMotion functionality, not claims that upstream
implements each of these techniques. No upstream scene, font, voice, character or soundtrack
asset is incorporated. See the source headers for adapted shader portions.
