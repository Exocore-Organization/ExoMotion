# Native 2D World Scroll

Use World Scroll on an embedded PNG, JPEG, WebP, BMP, or GIF media layer. It is available in Layer Actions on desktop and the Exocore phone workspace and in the Classic mobile **More tools ›** page.

1. Add your own seamless horizontal texture from Media or an installed resource pack.
2. Place it in the timeline for the complete shot. Use Move & Transform and media Fit/Fill/Stretch to size the strip; the scroll uses the actual displayed picture box, not the entire composition.
3. Choose **World Scroll**. Set Left or Right, enter the exact signed speed in tiles per second (there is no arbitrary speed ceiling or slider clamp), choose how many copies across the image, and starting phase. The Speed field also accepts scientific notation. Fast and Very fast presets are calculated from project FPS; use Pixel-step scrolling for pixel art or disable it for smooth subpixel motion.
4. Select **Apply scroll**. Play and scrub the timeline; select **Remove** to restore the unmodified image. Settings save with the project and use a single ordinary undo snapshot.
5. Repeat on separate background, middle-ground and foreground strips with slower far layers and faster near layers. Keep the character on an independent looping GIF layer and leave its world scroll off. Character animation speed can be adjusted independently. Add individual foreground objects, ground and effects as separate layers.

## Native implementation

Clip-local time determines a bounded periodic UV phase. The renderer draws at most 17 textured quads on the original picture; no per-cycle layer duplicates, copied frame buffers or growing keyframes. The visible world strip stays fixed in position and height and can still be resized, moved, rotated, masked, grouped, recolored, or processed by native effects. The same geometry is used by native preview and video/GIF raster export. The rest of the project format is unchanged; older layers default to no scroll. Splitting a layer preserves its elapsed phase in the right-hand copy. Trimming or moving the entire clip uses the new clip-local clock.

A source with mismatched left/right edges will show a visible seam: this feature does not invent adjoining scenery or repair a nonseamless image. One source repeat is the visible crop, not necessarily the entire original picture if Cover cropping is enabled. Pixel-step mode quantizes the phase in source texels; it does not change all existing image sampler filtering, so use appropriately integer-upscaled pixel art for crisp results. Settings accept any finite signed f64 rate; NaN and infinity are invalid. Motion phase uses a bounded 106-bit significand product to discard integer wraps before converting the fractional phase to texture coordinates, so a huge rate cannot overflow or create extra quads. Inputs still have finite f64 rate and existing f32 timeline precision; at extreme rates a small change in the represented time can change the sampled phase considerably. Textures use f32 UV coordinates. High rates can make the image look slower, still, or reversed when repeated patterns alias at the project's FPS; an exact whole-number of tile cycles per frame can result in visibly identical consecutive frames. Increase FPS or choose a non-aliasing speed and inspect real preview/export frames. Animated acceleration is not a separate World Scroll control; users can create a cut or use ordinary editable transforms/effects when changing speed across a sequence. Native MP4/GIF and project archive are supported; SVG is explicitly refused on active World Scroll media to avoid silently exporting an incorrect static picture.

## MCP

Read skill_read topic world_scroll; select the exact active project and existing image IDs. All settings are optional patches, and validate_only:true leaves the project unchanged.

    {"name":"world_scroll_set","arguments":{"project_id":"actual-id","layer_id":"far-hills-id","rate":0.08,"tiles":1,"pixel_snap":true}}
    {"name":"world_scroll_set","arguments":{"project_id":"actual-id","layer_id":"ground-id","rate":1.2,"tiles":2,"phase":0.1,"pixel_snap":true}}
    {"name":"world_scroll_get","arguments":{"project_id":"actual-id","layer_id":"ground-id"}}
    {"name":"world_scroll_set","arguments":{"project_id":"actual-id","layer_id":"ground-id","enabled":false}}

Inspect actual project_preview frames across a loop boundary. With fixed nonzero rate r, the mathematical loop period is 1/|r| seconds. For frame-exact periodicity choose a rate with an integer number of project frames per period, e.g. 0.5 tiles/s at 30 fps repeats every 60 frames.
