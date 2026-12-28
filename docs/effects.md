# Effect directory

[Back to the feature guide](features.md#effects)

Select the indicated input, open **Effects → Add Effect** and search for the name. Start with the listed controls. Where several effects share a name, check the description and input first. The ID under each name can also be used to look up the effect in MCP.

“Artwork” means a visible layer such as a shape, photo or title. For a guide, place the second layer immediately under the affected one. For text, keep the words editable. A variable font must include a weight axis to change weight.

These groups organize 251 effects by purpose. An asterisk (✱) marks an experimental effect. Test the result on your layer and check the export. The table shows up to three starting controls and available named presets. For the full control list, open the effect or use [effect_get](mcp-tools.md).

[Blur](#blur) · [Color and light](#color-and-light) · [Distortion](#distortion) · [Procedural](#procedural) · [3D](#3d) · [Transform](#transform) · [Movement](#movement) · [Drawing and edge](#drawing-and-edge) · [Matte](#matte) · [Keying](#keying) · [Opacity](#opacity) · [Repeat](#repeat) · [Text](#text) · [Other](#other)

## Blur

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Beat Blur** ✱<br>`beatblur` | artwork | Zooms out from the layer center in a short blur on each beat. Set the tempo in BPM and adjust Offset to line up the first beat. | Strength, Decay, Beats |
| **Blur** ✱<br>`blur` | artwork | A smooth, even blur. Shape Box averages an even square around each point instead. | Strength, Shape, Iterations |
| **Box Blur**<br>`boxblur` | artwork | Average a rectangular neighborhood. Strength sets the reach as a fraction of each composition axis. | Strength<br>Try **Soft focus** |
| **Chromatic Vortex Blur** ✱<br>`chromaticvortexblur` | artwork | Spread the color channels along separate curved paths. | Center, Strength, Radius |
| **Chromatic Zoom Blur** ✱<br>`chromaticzoomblur` | artwork | A zoom blur from a center point that pulls blue inwards and red outwards, so edges spread into rainbow fringes. | Center, Strength, Adaptive |
| **Denoise** ✱<br>`denoise` | artwork | Removes image noise with an edge-preserving bilateral filter that averages nearby pixels only when their colors are similar. | Strength, Radius, Detail |
| **Directional Blur** ✱<br>`directionalblur` | artwork | Motion blur by averaging samples along a directional angle. Spread Both Sides blurs evenly forward and back. | Strength, Angle |
| **Gaussian Blur** ✱<br>`gaussianblur` | artwork | A smooth, soft blur. Strength sets how far the blur reaches. | Strength |
| **Inner Blur** ✱<br>`innerblur` | artwork | Blurs the picture inside the layer while keeping its outline sharp. | Strength, Iterations |
| **Lens Blur** ✱<br>`lensblur` | artwork | Apply an angular blur beyond a protected center radius. | Center, Strength, Radius |
| **Linear Streaks** ✱<br>`linearstreaks` | artwork | Sample along an angled line and combine the samples independently per channel. Bias shifts the line away from its midpoint. | Strength, Angle, Alpha |
| **Mask Blur** ✱<br>`maskblur` | artwork | Blurs the layers behind this one inside its shape. brighter parts of the layer blur more, so a gradient makes a tilt-shift. | Strength, Channel |
| **Mosaic** ✱<br>`mosaic` | artwork | Divides the layer into squares and fills each one with its average color. | Size, Offset |
| **Motion Blur** ✱<br>`motionblur` | artwork | Blurs the layer along the way it moves, turns and grows, from its keyframes and from motion effects such as Auto-Shake and Oscillate. Tune scales the blur. The preview shows a quicker blur unless Full Blur is on. | Tune, Position, Scale |
| **Sharpen** ✱<br>`sharpen` | artwork | Applies an unsharp mask using a 3x3 neighborhood to enhance fine details. | Strength, Radius |
| **Smear** ✱<br>`smear` | artwork | Smears the layer in one direction by a fixed length, as if it moved fast. | Direction, Length |
| **Spin Blur** ✱<br>`spinblur` | artwork | Blurs the layer in circles around a point, as if it were spinning. | Center, Angle |
| **Spin Streaks** ✱<br>`spinstreaks` | artwork | Makes arc-shaped streaks by turning copies of the layer around a point and blending where they overlap. R, G, B and A choose per channel whether the copies keep the lowest, highest or average value, or leave that channel alone. | Center, Sweep, Alpha |
| **Streak Strips** ✱<br>`streakstrips` | image or video | Cuts the layer into parallel strips and stretches one line of the picture across each strip, like a glitchy scan. | Count, Angle, Phase |
| **Swirl Blur** ✱<br>`vortexblur` | artwork | Blurs the layer in a whirl around Center, strongest in the middle and fading out at Radius (a share of the screen). | Center, Strength, Radius |
| **True Motion Blur** ✱<br>`shutterblur` | artwork | Samples the animated position, rotation and scale of the layer across a shutter interval. Wider angles produce longer trails. More samples smooth the trails. | Shutter Angle, Samples |
| **Unsharp Mask** ✱<br>`unsharpmask` | artwork | Sharpens by adding back the difference between the layer and a blurred copy of it. Strength sets how wide the blur is, Amount how much is added back, and Threshold above 50% leaves small differences alone. Mask Color Red shows the mask in red where the brightness differs from the blurred copy by more than Threshold above 50%. | Strength, Amount, Threshold |
| **Warp Blur** ✱<br>`warpblur` | artwork | Smears the layer along smooth fractal noise, so each spot streaks a different length and way. Direction picks the way the streaks run, Single Axis keeps them to that way only, and Bias pushes every streak the same way. | Parallax, Offset, Strength |
| **Zoom Blur** ✱<br>`radialblur` | artwork | Average a trail of samples along rays from a center point. Adaptive scales sample length with distance. | Center, Strength, Adaptive |
| **Zoom Streaks** ✱<br>`zoomstreaks` | artwork | Makes streaks that shoot out from a point by scaling copies of the layer around it and keeping the brightest pixels. Average gives a zoom blur. R, G, B and A choose per channel whether the copies keep the lowest, highest or average value, or leave that channel alone. | Center, Strength, Alpha |

## Color and light

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Beat Flash** ✱<br>`beatflash` | artwork | Flashes a color over the layer on each beat. Set the tempo in BPM and adjust Offset to line up the first beat. | Strength, Color, Decay |
| **Beat Glow** ✱<br>`beatglow` | artwork | Adds a colored halo around bright areas on each beat. Set the tempo in BPM and adjust Offset to line up the first beat. | Strength, Threshold, Radius |
| **Beat Pulse** ✱<br>`beatpulse` | artwork | Changes exposure on each beat. Negative strength darkens the image. Set the tempo in BPM and adjust Offset to line up the first beat. | Strength, Decay, Beats |
| **Beat RGB Split** ✱<br>`beatrgbsplit` | artwork | Pulls red and blue in opposite directions on each beat. Set the tempo in BPM and adjust Offset to line up the first beat. | Strength, Angle, Decay |
| **Brightness / Contrast**<br>`brightnesscontrast` | artwork | Adjusts the brightness and contrast of the image. | Brightness, Contrast, Style<br>Try **Brighten** |
| **Bump Map** ✱<br>`bumpmap` | artwork | Lights the layer as if its brightness were a raised surface, for an embossed, textured look that keeps the colors. | Light Angle, Height, Ambient |
| **Bump Map** ✱<br>`bumpmap2` | artwork | Light a layer with its own brightness, background luminance or one of six procedural surface patterns. Choose point or directional lighting. | Bump map, Fill, Fill Color |
| **Cartoon** ✱<br>`cartoon` | artwork | Flattens the colors into a few bands and draws outlines where the picture changes sharply. Strength sets how many edges get an outline. | Strength, Color |
| **Color Adjust** ✱<br>`coloradjust` | artwork | Adjusts brightness, contrast, saturation and vibrance in one step. vibrance strengthens the duller colors most. | Brightness, Contrast, Saturation |
| **Color Balance** ✱<br>`colorbalance` | artwork | Adjust red, green and blue in shadows, midtones and highlights separately. Preserve luminance to isolate chroma. | C/R, M/G, Y/B |
| **Color Temperature** ✱<br>`temperature` | image or video | Warms or cools the picture like light of a color temperature in kelvin. 6500 K leaves it unchanged. | Temperature, Strength |
| **Color Tune** ✱<br>`colorwheels` | image or video | Grade an image or video with lift, gamma, gain and offset. Each control combines hue, saturation and level. | Lift, Gamma, Gain |
| **Colorize** ✱<br>`colorize` | artwork | Apply a hue and saturation while keeping the original luminance. Level adjusts the tone. | Tint |
| **Dark Glow** ✱<br>`darkglow` | artwork | Spreads the dark parts of the layer out over the bright ones, like a glow made of shadow. | Diffusion, Threshold, Color |
| **Deep Glow** ✱<br>`deepglow` | artwork | A rich, bright glow that spreads far: a hot core near the layer that fades smoothly into a wide, soft haze. | Radius, Exposure, Intensity |
| **Difference** ✱<br>`difference` | artwork | Shows how the layer differs from what is behind it, like the Difference blending mode but at this point in the effect list. | Amount |
| **Drop Shadow** ✱<br>`dropshadow` | artwork | Draws a soft shadow of the layer's shape behind it, moved by Offset X and Offset Y. Spread grows the shadow before it fades out. | Color, Opacity, Softness |
| **Duotone** ✱<br>`duotone` | artwork | Applies a two-color gradient map based on luminance with contrast and amount controls. | Contrast, Amount, Shadow Color |
| **Exposure / Gamma**<br>`exposure` | image or video | Adjust photo or video brightness in stops, bend the midtone curve with Gamma, or shift the black level with Offset. | Exposure, Gamma, Offset<br>Try **One stop brighter** |
| **Four-color Gradient** ✱<br>`fourcolor` | artwork | Blends four colors placed at four points (in pixels from the layer's center) over the layer. | Color 1, Position 1, Color 2 |
| **Gradient Map** ✱<br>`gradientmap` | artwork | Maps dark and bright pixels to the two chosen colors, interpolating between them by luminance. | Color 1, Color 2 |
| **Gradient Overlay** ✱<br>`gradientoverlay` | artwork | Lays a two-color gradient over the layer with a choice of shapes and blend modes. | Color 1, Color 2, Angle |
| **HSL** ✱<br>`hsl` | artwork | Changes the hue, saturation and lightness of one color range at a time (reds, oranges, greens and so on) and leaves the other colors alone. | Color, Hue, Saturation |
| **Highlights and Shadows** ✱<br>`highlightshadow` | artwork | Recovers or boosts bright highlights and lifts or deepens dark shadows, going by the brightness of each pixel. | Highlights, Shadows |
| **Hot Color** ✱<br>`splittone` | artwork | Use two hue controls to map the shadows and highlights onto a bright color ramp. | Color, Tint |
| **Hue & Saturation** ✱<br>`huesaturation` | artwork | Turns colors around the color wheel and makes them stronger or weaker. vibrance strengthens the duller colors most. | Hue, Saturation, Vibrance |
| **Hue Shift** ✱<br>`hueshift` | artwork | Turns every color around the color wheel by the same angle and keeps the brightness. | Hue Shift |
| **Invert**<br>`invert` | artwork | Inverts the color channels of the image with a blend amount and optional alpha inversion. | Amount, Invert Alpha, Red |
| **Levels** ✱<br>`levels` | artwork | Adjusts the levels of the image with input black/white points, gamma, and output black/white points. | Input Black, Input White, Gamma |
| **Light Glow** ✱<br>`lightglow` | artwork | Adds a colored glow around the parts of the picture brighter than a threshold. | Diffusion, Threshold, Intensity |
| **Long Shadow** ✱<br>`longshadow` | artwork | Casts long, parallel shadows from the opaque parts of the layer. | Size, Angle, Color |
| **Palette Map** ✱<br>`palettemap` | artwork | Select the nearest RGB match in a retro palette or up to eight custom colors. Include Shades adds darker variations. | Palette, Alpha, Color 1 |
| **Posterize** ✱<br>`posterize` | artwork | Cuts each color channel into a number of flat Steps, so smooth gradients turn into bands. Offset moves where the band edges fall. | Steps, Offset, Style |
| **RGB Gamma** ✱<br>`rgbgamma` | artwork | Shape the red, green and blue curves independently. | Red Gamma, Green Gamma, Blue Gamma |
| **RGB Mixer** ✱<br>`channelmixer` | artwork | Rebuilds the picture from its red, green and blue channels: each channel adds its own Color, then Gamma bends each channel and Offset lifts or lowers all of them. | Red, Green, Blue |
| **RGB Split** ✱<br>`rgbsplit` | artwork | Offset two channels along an axis and keep the selected channel fixed. Mode controls how the fringes affect alpha. | Strength, Angle, Center |
| **Radial Shadow** ✱<br>`radialshadow` | artwork | Casts long shadows from the opaque parts of the layer, spreading out away from a light point. | Light, Size, Color |
| **Rays** ✱<br>`rays` | artwork | Shines rays of light out from the bright parts of the layer, away from a center point. | Center, Length, Intensity |
| **Replace Color** ✱<br>`replacecolor` | artwork | Replaces one color with another. Alpha controls the replacement strength. Lock Luminance keeps the light and shade of the original. | Replace Color, New Color, Threshold |
| **Retro Dither** ✱<br>`retrodither` | artwork | Maps blocks of pixels to the closest palette colors. Choose a dither pattern to simulate intermediate shades or enter a custom palette of six-digit hex colors. | Palette, Dither, Strength |
| **Saturation / Vibrance** ✱<br>`saturationvibrance` | artwork | Makes colors stronger or weaker. Vibrance is a milder boost for the duller colors that leaves strong colors alone. | Saturation, Vibrance |
| **Sepia** ✱<br>`sepia` | artwork | Warm brown tones, like an old photograph. | Amount |
| **Soft Glow** ✱<br>`softglow` | artwork | Screens a soft, blurred copy of the picture over it for a dreamy glow, mostly from the highlights. | Diffusion, Brightness, Contrast |
| **Solid Color** ✱<br>`solid` | artwork | Lays one color over the layer, keeping its shape, with a choice of blend modes. | Color, Alpha, Blending Mode |
| **Spectral Map** ✱<br>`spectralmap` | artwork | Recolors the picture by brightness through a spectrum of three colors. Repeat runs through it more times, Phase shifts it and Squeeze widens each band. | Phase, Repeat, Alpha |
| **Spot Color** ✱<br>`spotcolor` | artwork | Keeps one color and takes the saturation out of every other color in the layer. | Color, Threshold, Feather |
| **Threshold** ✱<br>`threshold` | artwork | Pure black and white, split at a brightness. | Threshold, Feather, Invert |
| **Tint** ✱<br>`tint` | artwork | Maps the picture's luminance between a shadow color and a highlight color with a blend amount. | Amount, Shadow Color, Highlight Color |
| **Warm Glow** ✱<br>`warmglow` | artwork | Blurs the layer and keeps the darker of the blur and the picture in each color, so shadows spread softly into the bright parts. Mask limits the effect to a rectangle, an ellipse or a polygon. | Level, Mask, Mask Position |

## Distortion

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **360º Reorient Sphere** ✱<br>`reorient360` | image or video | Turns a 360° panorama layer around inside its sphere, to level the horizon or change where the front is. | Orientation, Rotation, Yaw |
| **360º Viewer** ✱<br>`viewer360` | image or video | Shows a 360° panorama layer through a virtual camera that you can turn and zoom. | Orientation, Rotation, Distance |
| **Beat Glitch** ✱<br>`beatglitch` | artwork | Breaks the layer into shifted slices with split colors on every beat. Select your music clip, open its menu and tap Mark Beats first. without beat marks it follows the BPM setting. | Strength, Slices, Decay |
| **Bend** ✱<br>`bend` | artwork | Bends the layer along a circular arc. the Origin side stays put and the far side turns to the angle you set, a positive angle to the left. Best on long, thin layers. | Origin, Angle, Start |
| **Broken Glass** ✱<br>`brokenglass` | artwork | Shatters the picture like a pane of glass hit at the impact point: cracks run out from it, then the shards break loose and fly apart, turning in 3D and falling. Animate Progress from 0 to 100% to go from whole glass to flying pieces. Saved projects keep the Classic look. | Debris, Progress, Impact Point |
| **Circular Ripple** ✱<br>`circularripple` | artwork | Makes circular ripples spread out from a point, like a drop falling into water. Measure On Screen measures Frequency, Strength and Radius on the screen instead of the layer. | Center, Frequency, Strength |
| **Curl** ✱<br>`curl` | artwork | Rolls one end of the layer around a circle while the other end stays flat. animate Offset to roll or unroll it. Best on wide, thin layers. | Offset, Radius, Curl From |
| **Datamosh** ✱<br>`datamosh` | artwork | Simulates corrupted motion by dragging blocks of the current frame between Start and End, measured in seconds from the start of the layer. Decay slows the drift and restores the original image. | Start, End, Intensity |
| **Displacement Map** ✱<br>`displacementmap` | artwork | Uses the layer's colors to push the layers behind it around, then hides itself. or, with Map set to Layer Below, pushes this layer by the layer beneath. | Offset, X, Y |
| **Fractal Warp** ✱<br>`fractalwarp` | artwork | Warps the layer with folded fractal noise, for fire, water and heat shimmer. | Magnitude, Intensity, Scale |
| **Glass** ✱<br>`glass` | artwork | Turns the layer's shape into beveled glass that bends the layers behind it, with a highlight along the rim. Light Soft shows the layer at Fill and lights the glass with Color, brightest along the inner edge of the bevel that faces the light. | Bevel, Refraction, Light Angle |
| **Glitch** ✱<br>`glitch` | artwork | Random horizontal block displacement and color channel offsets, changing a few times per second. | Intensity, Block Height, Seed |
| **Gradient Displacement** ✱<br>`gradientdisplace` | artwork | Offset samples using the local brightness gradient. | Strength, Smoothing |
| **Hexagon Tile Rotate** ✱<br>`hexagontilerotate` | artwork | Divides the layer into hexagonal tiles and turns the picture inside every tile on its own. | Rotation, Swirl, Offset |
| **Hexagon Tile Shift** ✱<br>`hexagontileshift` | artwork | Divides the layer into hexagonal tiles and slides the picture inside every tile in a random direction. | Strength, Offset, Size |
| **Hexagon Tiling** ✱<br>`hexagontiling` | artwork | Repeats the middle of the layer in hexagonal tiles that fill the screen. | Offset, Size, Stretch |
| **Inner Pinch/Bulge** ✱<br>`innerbulge` | artwork | Bulges the layer out or pinches it in inside a circle of Radius around Center, while the edges of the layer stay where they are. Feather is how far in from the edges the layer starts to move. Gaussian keeps the middle evenly magnified with a shorter falloff. | Center, Strength, Radius |
| **Kaleidoscope** ✱<br>`kaleidoscope` | artwork | Mirrored slices around a point. | Reflections, Center, Angle |
| **Liquid Glass** ✱<br>`liquidglass` | artwork | Turns the layer's shape into clear, rounded glass like a phone button: the layers behind bend most near the rim, with a bright edge on the lit side and a softer one opposite. Frost blurs what is behind it and Rainbow Edge splits the colors at the rim. | Edge, Bend, Frost |
| **Mirror** ✱<br>`mirror` | artwork | Reflects one half of the image across a mirror line defined by an angle and a center point. | type, Blending Mode, Alpha |
| **Noise Displace** ✱<br>`noisedisplace` | artwork | Displaces pixels using smooth value noise that animates over time. | Amount, Noise Scale, Animation Speed |
| **Omino Glass** ✱<br>`ominoglass` | artwork | Glass made from the layer's brightness: refracts what is behind it with rainbow fringes and lights the surface like a lens. | Bevel, Refraction, Chromatic Aberration |
| **Pinch/Bulge** ✱<br>`bulge` | artwork | Bulges the layer out like a lens (positive Strength) or pinches it in toward Center (negative) inside a circle of Radius, a share of the layer size. Measure On Screen takes Radius as a share of the screen. Falloff Smooth blends the lens more gently into the rest of the layer. | Center, Strength, Radius |
| **Pixelate** ✱<br>`pixelate` | artwork | Sample the center of each cell on a rotated grid and adjust the edge shading and color. | Size, Stretch, Offset |
| **Polar Coordinates** ✱<br>`polar` | artwork | Warps a layer by mapping cartesian coordinates to polar coordinates. Angle is sampled around the horizontal axis and radius along the vertical axis. | Angle, Crop, Feather |
| **Polar Displacement Map** ✱<br>`polardisplacement` | artwork | Turns and pulls the layers behind this one around a center point by the layer's colors, then hides the layer. | Angle, Inset/Outset, φ |
| **Puppet Pin** ✱<br>`puppet` | artwork | Bends the layer like a puppet: put pins on it, then drag or animate the pins and the picture follows them smoothly. | Pin 1, Pin 1 Offset, Pin 2 |
| **Ripple** ✱<br>`ripple` | artwork | Concentric ripples radiating from a center point with configurable amplitude, wavelength, and speed. | Center, Amplitude, Wavelength |
| **Squeeze** ✱<br>`squeeze` | artwork | Pinches the middle of the layer inward with positive Strength and bulges it outward with negative Strength. Legacy preserves the shape of older projects. Hourglass also pushes the top and bottom edges out in the middle. | Strength |
| **Stretch Segment** ✱<br>`stretch` | artwork | Cuts the layer along a line and pulls the two halves apart, stretching the pixels on the line into the gap. | Angle, Stretch, Offset |
| **Swirl** ✱<br>`twirl` | artwork | Rotate pixels around a point with the strongest twist near the center. Negative strengths reverse the direction. | Center, Strength, Radius |
| **Tile Rotate** ✱<br>`tilerotate` | artwork | Divides the layer into a grid of tiles and turns the picture inside every tile on its own. | Rotation, Offset, Count |
| **Tile Shift** ✱<br>`tileshift` | artwork | Divides the layer into a grid of tiles and slides the picture inside every tile in a random direction. | Strength, Offset, Count |
| **Tiles** ✱<br>`tiles` | artwork | Repeats the layer to fill the screen. Raise Crop to make smaller tiles, with optional mirroring, row offset and rotation. Legacy Scale preserves older projects. Inside Tiles keeps every tile the size of the layer and zooms and turns the picture inside it. | Crop, Offset, Mirror |
| **Turbulent Displace** ✱<br>`turbulentdisplace` | artwork | Pushes the layer around with smooth fractal noise, for fire, water, heat haze or rough natural edges. | Parallax, Offset, Strength |
| **VHS** ✱<br>`vhs` | artwork | Looks like an old video tape: color bleed, smeared lines, scanlines, tape noise and rolling tracking bands. | Color Bleed, Smear, Scanlines |
| **VR Combined** ✱<br>`vrcombined` | image or video | Rotate an equirectangular panorama or turn on Flatten to look through a perspective camera with a custom frame ratio. | Orientation, Rotation, Flatten |
| **Wave Warp** ✱<br>`wavewarp` | artwork | Sample parallel waves. Adjust their spacing, displacement, phase and direction, then vary spacing or amplitude along the wave axis. | Phase, Angle, Spacing |

## Procedural

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Block Noise** ✱<br>`blocknoise` | artwork | Flickers random blocks of noise over the layer. Multiply modulates the existing colors. Add adds noise to them. Freeze holds the pattern still. | Size, Stretch, Strength |
| **Checker** ✱<br>`checker` | artwork | Draws a checkerboard over the opaque parts of the layer, or punches the checkers out of it. | Offset, Count, Stretch |
| **Clouds** ✱<br>`clouds` | artwork | Covers the opaque parts of the layer with a soft cloud pattern, also handy as a noise source. | Parallax, Offset, Scale |
| **Contour Strips** ✱<br>`contourstrips` | artwork | Draws stacked paper strips whose height follows the layer's brightness or opacity, like a ridge-line landscape. | Count, Height, Angle |
| **Dots** ✱<br>`dots` | artwork | Draws a random but even pattern of soft dots over the layer, or uses the layer only as a mask for the dots. | Scale, Phase, Radius |
| **Energy Beam** ✱<br>`energybeam` | artwork | Draws a glowing beam of light with a bright core and a soft halo between two points, and can wiggle and grow along its length. | Start, End, Glow color |
| **Film Grain** ✱<br>`filmgrain` | artwork | Animated monochrome film grain with adjustable amount, grain size, and animation speed. | Amount, Grain Size, Speed |
| **Fractal Ridges** ✱<br>`fractalridges` | artwork | Fills the opaque parts of the layer with sharp, turbulent ridges of fractal noise. | Offset, Parallax, Evolution |
| **Grid** ✱<br>`grid` | artwork | Overlay a regular line grid or cut clear slots into the layer. | Offset, Spacing, Width |
| **Grunge** ✱<br>`grunge` | artwork | Distresses the layer with grain, dirt blotches, burnt edges and a dusty color tint. | Strength, Grain, Dirt |
| **Hexagon Array** ✱<br>`hexgrid` | artwork | Covers the layer with a lattice of hexagons filled with one to three colors, with soft edges and gaps between them. | Offset, Size, Stretch |
| **Iridescence** ✱<br>`iridescence` | artwork | Covers the opaque parts of the layer with a flowing rainbow sheen, like oil on water or a soap bubble. | Scale, Evolution, Hue Shift |
| **Lens Flare** ✱<br>`lensflare` | artwork | A bright light with a star, a halo and rings of reflections, laid over the picture. | Center, Radius, Brightness |
| **Lightning** ✱<br>`lightning` | artwork | Draws a forked bolt of lightning between two points on the layer. | Start, End, Width |
| **Noise** ✱<br>`noise` | artwork | Covers the layer with fine grain, one grain per pixel, that changes every frame. Monochrome makes the grain grey, Extremes makes every grain fully light or dark, and Freeze holds the pattern still. | Strength, Monochrome, Freeze |
| **Omino Diffusion+** ✱<br>`ominodiffusion` | artwork | Redraws the layer in a small palette and drags the rounding error along a direction, for a glitchy dithered look that comes alive in motion. | Angle, Strength, Steps |
| **Particles** ✱<br>`particles` | shape | Sends particles flying out of the layer: snow, sparks, confetti, bubbles, dust, hearts, stars, petals or small copies of the layer itself, moved by gravity, wind and swirl. Start from a preset, then change the emitter, the amount and the forces. On Beats sends bursts at the selected tempo and beat interval. | Particle, Emitter, Emission<br>Try **Snow** |
| **Radial Rays** ✱<br>`radialrays` | artwork | Paints solid sunburst rays from a point over the opaque parts of the layer. | Position, Count, Width |
| **Ribbon** ✱<br>`ribbon` | artwork | Draws a twisting ribbon of changing width across the opaque parts of the layer. animate Phase to make it flow, or punch it out of the layer. | Magnitude, Frequency, Width |
| **Scanlines** ✱<br>`scanlines` | artwork | Adds horizontal scanlines for a CRT monitor effect with optional vertical rolling. | Line Spacing, Darkness, Roll Speed |
| **Simple Starfield** ✱<br>`simplestarfield` | artwork | Scatters small stars in layers of depth over the opaque parts of the layer. Position moves the field with parallax, Depth flies through it, Scale zooms it, Size and Feather shape each star and Amount sets how many there are. | Position, Depth, Scale |
| **Star** ✱<br>`star` | artwork | Draws one glowing star on the layer. | Position, Radius, Brightness |
| **Starfield** ✱<br>`starfield` | artwork | Fills the opaque parts of the layer with a deep field of stars. Offset moves through the field, with nearby stars moving farther than distant stars. | Offset, Scale, Brightness |
| **Static** ✱<br>`static` | artwork | Flickering gray noise, like a television with no signal. | Amount, Size |
| **Stripes** ✱<br>`stripes` | artwork | Draws a pattern of stripes over the opaque parts of the layer, or punches the stripes out of it. | Count, Width, Angle |
| **Turbulence** ✱<br>`turbulence` | artwork | Fills the opaque parts of the layer with smooth fractal noise, for clouds, smoke or a brightness map. | Parallax, Offset, Evolution |
| **Volumetric Clouds** ✱<br>`volumetricclouds` | artwork | Render a three-dimensional cloud field. | Camera, Density, Seed |
| **Voronoi Cells** ✱<br>`voronoicells` | artwork | Fills the opaque parts of the layer with a pattern of cells around randomly placed points. | Scale, Phase, Line Width |

## 3D

For a new edit use [Move & Transform → Rotation → 3D Rotation](editing.md#animate-3d-type). The effects in this section are retained for older projects and MCP. They are hidden in the Add Effect browser.

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **3D Fracture** ✱<br>`fracture3d` | artwork | Breaks the layer into moving 3D shards. | Progress, Pieces, Seed |
| **3D Scatter** ✱<br>`scatter3d` | artwork | Turns the layer into a grid of scattered 3D pieces. | Shape, Grid Spacing, Piece Size |
| **Box** ✱<br>`box` | artwork | Wraps the layer onto a box whose width, height and depth you choose. | Orientation, Rotation, Width |
| **Cube** ✱<br>`cube` | artwork | Wraps the layer onto every face of a turning cube with rounded edges and lighting. | Orientation, Rotation, Width |
| **Cylinder** ✱<br>`cylinder` | artwork | Wraps the layer around a cylinder and onto its round ends. | Orientation, Rotation, Radius |
| **Ellipsoid** ✱<br>`ellipsoid` | artwork | Wraps the layer around a sphere that you can squeeze and flatten. | Orientation, Rotation, Radius |
| **Flip Layer** ✱<br>`flip` | artwork | Turns the layer like a card in 3D, with its back see-through, a picture or a color. | Angle, Axis, Pivot<br>Try **Flip Horizontal** |
| **Heart** ✱<br>`heart` | artwork | Cuts the layer into a puffy heart. | Orientation, Rotation, Size |
| **Hexagonal Prism** ✱<br>`hexprism` | artwork | Puts the layer on the front and back of a six-sided prism. | Orientation, Rotation, Radius |
| **Hollow Box** ✱<br>`hollowbox` | artwork | A box with open top and bottom: the layer covers the outside and the inside takes the interior color. | Orientation, Rotation, Width |
| **Octahedron** ✱<br>`octahedron` | artwork | Puts the layer on the eight faces of an octahedron. | Orientation, Rotation, Size |
| **Page Curl** ✱<br>`pagecurl` | artwork | Turns the layer like a page: a corner lifts and rolls over, showing the back of the page. Animate Progress to turn the page. With Follow Shape on, the page turns from the edges of what you can see, so a round picture or a 3D model curls from its own edge instead of an invisible box. | Progress, Radius, Angle |
| **Pyramid** ✱<br>`pyramid` | artwork | Puts the layer on the faces of a square pyramid. | Rotation X, Orientation, Rotation |
| **Raster Extrude** ✱<br>`rasterextrude` | artwork | Pushes the layer's picture out into a solid block. the sides take the interior color. | Orientation, Rotation, Width |
| **Ring** ✱<br>`ring` | artwork | Wraps the layer around a ring with flat faces, like a short pipe, with light and depth. | Orientation, Rotation, Radius |
| **Spherize** ✱<br>`spherize` | artwork | Wraps the layer onto a sphere using a front projection or an equirectangular texture. | Orientation, Rotation, Radius |
| **Star Polyhedron** ✱<br>`starpolyhedron` | artwork | Puts the layer on a star whose points rise to a ridge in front and behind, with light and depth. | Orientation, Rotation, Size |
| **Star Prism** ✱<br>`starprism` | artwork | Cuts the layer into a star and gives it depth. | Orientation, Rotation, Size |
| **Three-axis Cross** ✱<br>`cross` | artwork | Puts the layer on three bars that cross at the middle. | Orientation, Rotation, Size |
| **Torus** ✱<br>`torus` | artwork | Wraps the layer around a ring. | Orientation, Rotation, Radius |
| **Triangular Prism** ✱<br>`triprism` | artwork | Project a texture onto a triangular prism. | Orientation, Radius, Length |
| **Tunnel** ✱<br>`tunnel` | artwork | Lines an endless tunnel with the layer and flies through it. Phase shifts the texture along its length. | Phase, Fog Color, Fog |

## Transform

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Auto-Shake** ✱<br>`autoshake` | artwork or Null | Moves the layer randomly over time within the set limits. | Magnitude, Frequency, Evolution |
| **Grow Parts** ✱<br>`growparts` | shape | Animate the growth of separate vector components. | Progress, Depth |
| **Morph Path** ✱<br>`morphpath` | shape with a shape or drawing directly below | Interpolate between path outlines. | Progress |
| **Move Along Path** ✱<br>`movealongpath` | artwork with a visual guide directly below | Places the layer partway along the outline of the layer just beneath it. | Progress, Orientation, Rotate Automatically |
| **Offset** ✱<br>`offset` | artwork | Shifts the layer's picture, wrapping it round at the edges of the layer's box. | Offset, Feather, Mask To Layer |
| **Oscillate** ✱<br>`oscillate` | artwork or Null | Moves the layer back and forth along an angle, in depth or round in an orbit. | Direction, Angle, Frequency |
| **Pulse Size** ✱<br>`pulsesize` | artwork or Null | Grows and shrinks the layer over and over, on a sine or triangle wave. | Frequency, Shrink, Grow |
| **Random Displacement** ✱<br>`randomdisplace` | artwork | Automatically moves the layer smoothly but randomly over time. Seed picks a different movement, Speed sets how fast it wanders and Evolution shifts the pattern. | Magnitude, Evolution, Seed |
| **Random Jitter** ✱<br>`randomjitter` | artwork or Null | Makes the layer jump back and forth at random along an angle. | Angle, Frequency, Magnitude |
| **Raster Transform** ✱<br>`rastertransform` | artwork | Scales, turns and moves the finished picture of the layer, after the effects above it, so their result can be transformed too. Fill keeps some of the original underneath and Mask To Layer keeps the result inside the original shape. | Scale, Angle, Offset |
| **Scale Assist**<br>`scaleassist` | artwork or null controller | Adds extra scale on top of the layer's own size along X, Y, both, or X with Y the other way. Layers parented to it follow the new size. | Axis, Scale, Damping |
| **Shake Parts** ✱<br>`shakeparts` | shape | Jitter individual pieces of a vector path. | Magnitude, Evolution |
| **Spin** ✱<br>`spin` | artwork or Null | Turns the layer round and round at a steady speed. below zero it turns the other way. | RPM |
| **Stretch Axis** ✱<br>`stretchaxis` | artwork | Stretches the layer in any direction. | Scale, Angle, Mask To Layer |
| **Swing** ✱<br>`swing` | artwork or Null | Turns the layer back and forth between two angles. | Frequency, Angle 1, Angle 2 |

## Movement

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Beat Rotate** ✱<br>`beatrotate` | artwork | Tilts the layer on every beat, left and right in turn, and swings back. Select your music clip, open its menu and tap Mark Beats first. without beat marks it follows the BPM setting. | Strength, Alternate, Fill Frame |
| **Beat Shake** ✱<br>`beatshake` | artwork | Shakes the layer on every beat, in a new direction each time, and settles before the next one. Select your music clip, open its menu and tap Mark Beats first. without beat marks it follows the BPM setting. | Strength, Frequency, Decay |
| **Beat Zoom** ✱<br>`beatzoom` | artwork | Zooms in on every beat and eases back out. Select your music clip, open its menu and tap Mark Beats first. without beat marks it follows the BPM setting. | Strength, Decay, Beats |
| **Face Tracking** ✱<br>`facetrack` | video clip with decodable source timeline | Choose a textured patch on the face in the first source frame with Target X and Y. Follows the selected patch through the video and holds it at Position. Analysis runs again when the clip is reopened. Changing Target restarts tracking. | Zoom, Position, Smoothing |
| **Stabilizer** ✱<br>`stabilizer` | video clip with decodable source timeline | Analyze a video clip for camera shake and correct translation and rotation, cropping the edges. Higher levels smooth over more frames. Motion is measured again on reopen. | Stabilization |

## Drawing and edge

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **ASCII** ✱<br>`ascii` | artwork | Turns the layer into text art made of letters and symbols: brighter parts get fuller characters. Size sets how wide each character is on the layer, so the characters move, turn and scale with it. Color keeps the picture's own colors or uses one color, and Edge Lines draws outlines with \| - / and \ characters. | Size, Characters, Custom<br>Try **Terminal** |
| **CMYK Halftone Dots** ✱<br>`cmykhalftone` | artwork | Redraws the layer like a magazine print: cyan, magenta, yellow and black dots on four rotated screens. | Amount, Strength, Black |
| **Contour Gradient** ✱<br>`contourgradient` | artwork | Paints a two-color gradient outwards from the edges of the opaque parts of the layer, like a soft colored halo. | Color 1, Color 2, Width |
| **Contour Lines** ✱<br>`contourlines` | artwork | Draws outline rings around the opaque parts of the layer, for stacked sticker or neon outlines. | Color, Outset, Width |
| **Drawing Progress** ✱<br>`drawingprogress` | drawing or stroked shape | Draws a freehand drawing stroke by stroke, or the outline of a shape, from Start to End. Keyframe End from 0% to 100% to watch it being drawn. Works best on shapes with Fill off and a Stroke. | Start, End, Style |
| **Edge Glow** ✱<br>`edgeglow` | artwork | Finds the edges in the layer and makes them glow like neon over a darkened picture. | Threshold, Blur, Smoothing |
| **Electric Edges** ✱<br>`electricedges` | artwork | Draws a crackling, glowing outline around the layer. Thickness widens it into a glowing band, each Seed value gives a different pattern so an animated Seed crackles on every frame, and Evolution makes it flow. Optional contour lines inside. | Reach (pixels), Thickness, Detail |
| **Emboss** ✱<br>`emboss` | artwork | Applies an emboss effect using luminance gradients along a specified light angle. | Light Angle, Strength |
| **Find Edges** ✱<br>`edgedetect` | artwork | Find luminance edges with a Sobel filter. Adjust smoothing and threshold or invert the result. | Smoothing, Threshold, Invert |
| **Glow** ✱<br>`glow` | artwork | A halo in one color around the outside of the layer's shape. Hardness turns it from a soft fade into a solid outline. | Radius, Alpha, Hardness |
| **Glow Scan** ✱<br>`glowscan` | artwork | Draws a glowing outline where the picture's brightness crosses the Threshold, like a contour scan. | Threshold, Radius, Feather |
| **Halftone Dots** ✱<br>`halftone` | artwork | Printed dots that grow where the picture is dark. | Size, Angle, Style |
| **Halftone Lines** ✱<br>`halftonelines` | artwork | Redraws the layer as printed lines that get thicker in dark areas and thinner in light ones. | Amount, Strength, Angle |
| **Inner Glow** ✱<br>`innerglow` | artwork | Adds a glow along the inside edges of the opaque parts of the layer. | Size, Intensity, Color |
| **Light Sweep** ✱<br>`lightsweep` | artwork | Sweeps a soft band of light across the layer. | Angle, Width, Softness |
| **Outline** ✱<br>`outline` | artwork | Draws a solid outline of Color around the outside of the layer's shape, Width pixels wide. | Width, Color, Style |
| **Pixel Tiles** ✱<br>`pixeltiles` | artwork | Rebuilds the layer from a grid of small pixel-pattern tiles. Each tile picks how much of its pattern to draw from the brightness under it, like a mix of ASCII art and mosaic. Chaos breaks the grid up with random tiles. | Pattern, Tone From, Tile Size |
| **Roughen Edges** ✱<br>`roughenedges` | artwork | Eats into the edges of the opaque parts with noise, for a torn, worn or burnt outline. | Strength, Evolution, Detail |
| **Smooth Bevel** ✱<br>`smoothbevel` | artwork | Gives the opaque parts of the layer a smooth, rounded bevel lit from one side. | Radius, Light Angle, Depth |
| **Smooth Edges** ✱<br>`smoothedges` | artwork | Rounds and smooths the edges of the opaque parts of the layer without changing the colors inside. Mask To Layer only lets the edges move inward. | Strength, Mask To Layer |
| **Stroke Color** ✱<br>`strokecolor` | drawing or stroked shape | Recolor a shape outline or the pen strokes in a drawing. | Color |
| **Stroke Taper** ✱<br>`stroketaper` | drawing or stroked shape | Thins strokes to a point: the pen and brush strokes of a freehand drawing, and the Stroke of lines and shapes (Frame & Shadow > Stroke). From nothing up to Start, and from End down to nothing. Squeeze makes the taper sharper. | Start, End, Squeeze |

## Matte

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Advanced Chroma Key** ✱<br>`advancedchromakey` | artwork | Removes up to four colors at once. Each color can be removed (Exclude) or protected from the other keys (Include), with its own Threshold, Feather and Luma Sensitivity. Show Mask shows what is kept in red. | Color 1, Mode, Color |
| **Chroma Key**<br>`chromakey` | artwork | Removes one color, such as a green screen. | Key Color, Threshold, Feather |
| **Key Spill Cleaner** ✱<br>`spillclean` | artwork | Replace color spill at the matte edge with color from the interior, preserving brightness. | Strength |
| **Luma Key** ✱<br>`lumakey` | artwork | Removes the dark parts of the layer (or the light ones). | Low, High, Feather |
| **Luma Stamper** ✱<br>`lumastamp` | artwork | Turns the layer into a flat color whose opacity follows how bright each pixel is, like a stamp or stencil. | Color, Clip Low, Clip High |
| **Matte Choker** ✱<br>`mattechoker` | artwork | Erode the matte inward by a chosen width. Feather softens the boundary and Invert reverses the result. | Choke, Feather, Invert |
| **Matte Fringe** ✱<br>`fringeclean` | artwork | Blend the background hue into the inside edge of a matte, retaining brightness and up to three protected colors. | Edge Size, Feather, Color |
| **Radial Wipe** ✱<br>`radialwipe` | artwork | Hides a wedge of the layer swept round Center from Start Angle, like a clock hand. Progress is the angle swept, Count repeats the wedge round the circle and Both sweeps both ways. Animate Progress for a transition. Wedges Exact keeps a fractional Count, so the last wedge is narrower, and Feather softens both sides of each wedge. | Progress, Start Angle, Center |
| **Solid Matte** ✱<br>`solidmatte` | artwork | Puts a solid color behind the layer, filling its transparent parts. Punch Out shows only the color with the layer's shape cut out of it, and Screen Space fills the whole screen instead of the layer's box. | Color, Alpha, Punch Out |
| **Vignette** ✱<br>`vignette` | artwork | Darkens the layer toward its edges outside a rounded shape: Size sets the shape, Roundness how round it is, Feather how soft its edge is, Strength how dark it gets and Tint how much it takes on Color. Punch Out makes the edges transparent instead. | Size, Roundness, Feather |
| **Wipe** ✱<br>`wipe` | artwork | Hides the layer from two opposite sides. Animate Start or End for a wipe transition. | Start, End, Angle |

## Keying

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Crop** ✱<br>`crop` | artwork | Cuts the edges off the layer: Left, Top, Right and Bottom say how much of the layer's own width or height goes on each side, Roundness rounds the corners and Feather softens the edges. The layer stays where it is. | Left, Top, Right |
| **Difference Matte** ✱<br>`differencematte` | artwork | Hides the parts of the layer that look like the layers behind it, so only what differs stays. Threshold sets how different a spot must be to stay and Feather softens the edge. | Threshold, Feather |

## Opacity

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Blink** ✱<br>`blink` | artwork | Switches the layer on and off a number of times per second. | Frequency |
| **Block Dissolve** ✱<br>`blockdissolve` | artwork | Removes random grid-aligned blocks from the layer. Animate Strength to take away more and more blocks. | Strength, Size, Stretch |
| **Dissolve** ✱<br>`dissolve` | artwork | Removes random pixels or blocks from the layer. Animate Strength for a dissolve transition. Seed chooses the pattern and Size sets the size of each speck. | Strength, Seed |
| **Fade In/Out**<br>`fade` | artwork | Fades the layer in at its start and out again at its end, over the times you set. | In, Out, Style |
| **Feather** ✱<br>`feather` | artwork | Blur the alpha boundary while retaining colors in the interior. | Strength, Iterations |
| **Flicker** ✱<br>`flicker` | artwork | Flickers the opacity of the layer at random. | Frequency, Strength, Seed |
| **Pulse Opacity** ✱<br>`pulseopacity` | artwork | Fades the layer out and in over and over, on a sine or triangle wave. | Frequency, Strength, Starting Phase |

## Repeat

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Grid Repeat** ✱<br>`gridrepeat` | shape, text, image or video, 64 extra copies | Dynamically generates multiple copies of the layer, arranged in a grid. | Count, Position, Stagger |
| **Linear Repeat** ✱<br>`linearrepeat` | shape, text, image or video, 64 extra copies | Dynamically generates multiple copies of the layer, arranged along a line. | Count, Position, Range Position |
| **Radial Repeat** ✱<br>`radialrepeat` | shape, text, image or video, 64 extra copies | Dynamically generates multiple copies of the layer, arranged in a circular pattern. | Count, Radius, Orientation |
| **Repeat** ✱<br>`repeat` | shape, text, image or video, up to 9999 copies | Add up to 9,999 transformed copies. Time offsets sample the layer motion in frames. | Count, Time, Offset |
| **Repeat Along Path** ✱<br>`repeatalongpath` | shape, text, image or video, up to 150 copies with a visual guide directly below | Dynamically generates multiple copies of the layer along the outline path of the layer immediately beneath. | Count, Start, End |
| **Scatter Field** ✱<br>`scatterfield` | shape, text, image or video, 64 extra copies | Scatters copies of the layer within an infinite 3D field while hiding the original layer, and allows simulated motion within the field in three dimensions through keyframe animation. | Position, Position Z, Density |
| **Scatter Repeat** ✱<br>`scatterrepeat` | shape, text, image or video, 64 extra copies | Makes copies of the layer and scatters them at random inside a circle around it. Evolution moves the copies around. Scatter Seed picks a different pattern. | Count, Radius, Evolution |
| **Tile** ✱<br>`tile` | artwork | Repeats the picture in a grid. | Scale, Offset, Mirror |
| **Video Feedback** ✱<br>`videofeedback` | artwork | Draws nested copies of the current frame. Transform Trails places that same image at earlier layer positions, rotations and scales using the feedback settings at each step. Delay is at least one frame. | Copies, Zoom, Rotation |

## Text

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Count Up/Down** ✱<br>`countupdown` | text | Changes every number in a text layer: multiplies it and adds to it, so keyframing Multiply from 0% to 100% counts up to the number you typed. Words around the numbers stay as they are. | Add, Multiply |
| **Font Weight** ✱<br>`fontweight` | text with a variable wght axis | Animate the weight axis of Lora Variable or an imported variable font. Each font sets its own minimum and maximum weight. Fixed-weight fonts keep their original appearance. | Weight |
| **Text Along Path** ✱<br>`textpath` | text | Sets the text along an arc, a circle or the outline of the layer just beneath it, letter by letter, with the shaping, fonts and emoji of the text kept. | Path, Position, Align |
| **Text Blips** ✱<br>`textblips` | text | Types the text out letter by letter with a short blip for each letter, like a character talking in a game. Pick a Voice, then set its Pitch, how fast the letters type and how long to pause after punctuation. Spaces and punctuation stay silent. For Custom Sound, enter the name or ID of an imported audio clip. The first quarter second is played at each blip. | Voice, Project audio name or ID, Volume<br>Try **Hero** |
| **Text Progress** ✱<br>`textprogress` | text | Reveal a range of characters and optionally show a blinking cursor. | Start, End, Cursor |
| **Text Randomizer** ✱<br>`textrandomizer` | text | Replace a seeded subset of characters within a range. Animate Evolution to refresh them. | Amount, Evolution, Seed |
| **Text Shake** ✱<br>`textshake` | text | Shakes each letter on its own, like nervous dialogue in a game. Shake drifts between spots, Jitter jumps to a new spot at each step, Wave bobs the letters up and down, Circle moves them in small loops and Wobble tilts them back and forth. Lower Letters Shaking to shake only some letters, picked at random again every few moments. | Style, Amount, Speed<br>Try **Nervous** |
| **Text Spacing** ✱<br>`textspacing` | text | Changes the space between the letters and between the lines of a text layer. Letter Spacing spreads the letters apart, or pulls them closer together below 0%. Line Spacing sets how far apart the lines are: 100% is normal and 200% doubles it. Keyframe either one to animate the spacing. | Letter Spacing, Word Spacing, Line Spacing |
| **Text Transform** ✱<br>`texttransform` | text | Moves, scales, turns, fades and tints letters, words or lines inside a range. Anchor sets whether scaling and rotation use each component or the center of the layer. Move the range with Phase to make the change travel through the text. | Start, End, Phase<br>Try **Wave** |
| **Timecode** ✱<br>`timecode` | text | Replaces the text of a layer with a running clock of the layer or project time. Start At and a negative Speed make a countdown. | Relative, Frames |

## Other

| Effect | Apply to | What it does | Controls to try |
| --- | --- | --- | --- |
| **Channel Remap (HSV)** ✱<br>`channelremaphsv` | artwork | Rebuilds hue, saturation, value and alpha from other channels of the layer. | H, S, V |
| **Channel Remap (RGB)** ✱<br>`channelremap` | artwork | Rebuilds each color channel from another channel of the layer, for false color or for moving luminance into alpha. | R, G, B |
| **Copy Background** ✱<br>`backdrop` | artwork | Sample the layers behind the opaque area. Fill mixes in the mask layer’s own color before subsequent filters. | Fill |
| **Echo Keyframes** ✱<br>`echo` | shape, text, image or video, up to 20 copies | Draws copies of the layer as it was a moment ago, following its animation. | Seconds, Count, Alpha |
| **Fill Behind** ✱<br>`fillbehind` | artwork | Fills the frame behind the layer with a blurred, zoomed copy of itself, the usual fix for a portrait video in a landscape project. | Strength, Feather, Saturation |
| **Magnify Background** ✱<br>`magnifybackground` | artwork | Makes the layer a magnifying glass: its shape shows the layers behind it enlarged around its center. | Scale, Magnify Layer, Sampling |
| **Parenting Helper** ✱<br>`parenthelper` | artwork or null controller | Changes how a child layer follows its parent: scale and rotation can follow fully, stay locked or follow by a set amount. Auto Rotate turns the layer as it moves, like a rolling wheel. | Scale, Rotation, Scale Weight |
| **Time Quantization** ✱<br>`timequant` | artwork | Makes this layer move at a lower frame rate, like choppy or stop-motion footage. | Steps/sec |
