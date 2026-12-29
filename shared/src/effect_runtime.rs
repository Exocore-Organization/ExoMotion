//! One dispatch contract for the inspector, renderer and remote clients.
//! The presence of a descriptor by itself does not provide an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Raster,
    Backdrop,
    Text,
    Transform,
    Opacity,
    Geometry,
    Stroke,
    Instance,
    Rig,
    Temporal,
}
pub fn stage(key: &str) -> Option<Stage> {
    use Stage::*;
    Some(match key {
        "difference" | "differencematte" | "liquidglass" => Backdrop,
        "shutterblur" | "videofeedback" | "datamosh" => Raster,
        "facetrack" | "stabilizer" | "beatzoom" | "beatshake" | "beatrotate" => Transform,
        "huesaturation" | "hsl" | "coloradjust" | "duotone" | "levels" | "sepia" | "tint"
        | "retrodither" | "warmglow" | "deepglow" | "dropshadow" | "beatflash" | "beatglow"
        | "beatrgbsplit" | "beatpulse" | "blur" | "smear" | "denoise" | "beatblur" | "crop" => {
            Raster
        }
        "glitch" | "noisedisplace" | "ripple" | "brokenglass" | "beatglitch" | "vhs" | "tile"
        | "puppet" => Raster,
        "scatter3d" | "fracture3d" => Raster,

        "displacementmap" | "polardisplacement" | "glass" | "ominoglass" => Backdrop,
        "stroketaper" => Stroke,
        "texttransform" | "textshake" | "fontweight" | "textpath" | "textblips" => Text,
        "repeatalongpath" | "scatterfield" | "echo" => Instance,
        "growparts" | "shakeparts" | "morphpath" => Geometry,
        "movealongpath" => Transform,
        "pagecurl" | "cube" | "box" | "hollowbox" | "cylinder" | "ellipsoid" | "torus" | "ring"
        | "octahedron" | "hexprism" | "starprism" | "starpolyhedron" | "heart" | "cross"
        | "rasterextrude" | "spherize" | "tunnel" | "triprism" => Raster,
        "glow" | "outline" | "innerglow" | "edgeglow" | "contourlines" | "contourgradient"
        | "electricedges" | "glowscan" | "smoothbevel" | "roughenedges" | "halftone"
        | "halftonelines" | "cmykhalftone" | "ascii" | "pixeltiles" | "lightsweep" => Raster,
        "ominodiffusion" | "contourstrips" | "ribbon" | "lensflare" | "scanlines" | "star"
        | "dots" | "radialrays" | "lightning" | "energybeam" | "iridescence" | "starfield"
        | "simplestarfield" | "filmgrain" | "grunge" | "turbulence" | "clouds" | "static"
        | "volumetricclouds" => Raster,
        "fractalwarp" | "bend" | "curl" => Raster,

        "maskblur" | "backdrop" | "fringeclean" | "magnifybackground" | "bumpmap2" => Backdrop,
        "longshadow" | "radialshadow" | "rays" => Raster,
        "gradientoverlay" | "fourcolor" | "colorbalance" | "spectralmap" | "palettemap"
        | "colorize" | "colorwheels" | "splittone" | "lightglow" | "softglow" | "darkglow"
        | "cartoon" | "channelremaphsv" | "fillbehind" => Raster,
        "vignette" | "lumastamp" | "advancedchromakey" | "solidmatte" | "mattechoker"
        | "spillclean" => Raster,
        "scaleassist" | "parenthelper" => Rig,
        "particles" => Geometry,
        "turbulentdisplace" => Raster,
        "drawingprogress" | "strokecolor" => Stroke,
        "repeat" | "gridrepeat" | "scatterrepeat" | "linearrepeat" | "radialrepeat" => Instance,
        "autoshake" | "randomdisplace" | "randomjitter" => Transform,
        "offset" | "stretchaxis" | "rastertransform" | "tiles" | "voronoicells" | "smoothedges" => {
            Raster
        }
        "timequant" => Temporal,
        "spin" | "pulsesize" | "swing" | "oscillate" => Transform,
        "textspacing" | "timecode" | "textprogress" | "countupdown" | "textrandomizer" => Text,
        "fade" | "blink" | "pulseopacity" | "flicker" => Opacity,
        "pixelate" | "mirror" | "tileshift" | "tilerotate" | "wavewarp" | "circularripple"
        | "stretch" | "innerbulge" | "rgbsplit" | "channelmixer" | "grid" | "stripes"
        | "replacecolor" | "spotcolor" | "noise" | "blocknoise" | "fractalridges" => Raster,
        "exposure"
        | "rgbgamma"
        | "invert"
        | "saturationvibrance"
        | "hueshift"
        | "posterize"
        | "brightnesscontrast"
        | "solid"
        | "threshold"
        | "gradientmap"
        | "highlightshadow"
        | "temperature"
        | "channelremap"
        | "lumakey"
        | "chromakey"
        | "wipe"
        | "radialwipe"
        | "dissolve"
        | "blockdissolve"
        | "checker"
        | "boxblur"
        | "gaussianblur"
        | "innerblur"
        | "feather"
        | "unsharpmask"
        | "sharpen"
        | "emboss"
        | "edgedetect"
        | "mosaic"
        | "directionalblur"
        | "spinblur"
        | "radialblur"
        | "lensblur"
        | "vortexblur"
        | "linearstreaks"
        | "spinstreaks"
        | "zoomstreaks"
        | "streakstrips"
        | "twirl"
        | "squeeze"
        | "bulge"
        | "hexgrid"
        | "hexagontiling"
        | "hexagontilerotate"
        | "hexagontileshift"
        | "viewer360"
        | "reorient360"
        | "vrcombined"
        | "polar"
        | "kaleidoscope"
        | "gradientdisplace"
        | "pyramid"
        | "flip"
        | "bumpmap"
        | "warpblur"
        | "chromaticvortexblur"
        | "chromaticzoomblur"
        | "motionblur" => Raster,
        _ => return None,
    })
}

pub fn param_key<'a>(effect: &str, name: &'a str) -> &'a str {
    match (effect, name) {
        ("turbulentdisplace", "parr") => "parallax",
        ("turbulentdisplace", "position") => "offset",
        ("turbulentdisplace", "intensity") => "strength",
        ("turbulentdisplace", "offs") => "bias",
        ("innerglow", "radius") => "blur",
        ("innerglow", "alpha") => "opacity",
        ("edgeglow", "fillColor") => "color",
        ("contourgradient", "width") => "blur",
        ("electricedges", "complexity") => "detail",
        ("electricedges", "disort") => "distortion",
        ("electricedges", "color1") => "color",
        ("electricedges", "color2") => "glowColor",
        ("electricedges", "glowAlpha") => "glow",
        ("electricedges", "renderContours") => "contours",
        ("electricedges", "contourCount") => "count",
        ("electricedges", "contourOffset") => "phase",
        ("glowscan", "power") => "feather",
        ("glowscan", "strength") => "smoothing",
        ("glowscan", "fillColor") => "tint",
        ("smoothbevel", "radius") => "blur",
        ("halftone", "color1") => "ink",
        ("halftone", "color2") => "paper",
        ("cmykhalftone", "blackWeight") => "black",
        ("ominodiffusion", "errorWeight") => "weight",
        ("ominodiffusion", "errorFalloff") => "falloff",
        ("ominodiffusion", "blendMode") => "blend",
        ("contourstrips", "amount") => "count",
        ("contourstrips", "width") => "height",
        ("contourstrips", "lineColor") => "edgeColor",
        ("contourstrips", "lightColor") => "light",
        ("contourstrips", "heightSource") => "map",
        ("contourstrips", "maskToLayer") => "mask",
        ("ribbon", "frequency") => "waves",
        ("ribbon", "offset") => "shift",
        ("ribbon", "punchout") => "punch",
        ("ribbon", "smoothing") => "soften",
        ("ribbon", "tintColor") => "tint",
        ("ribbon", "angle") => "tilt",
        ("lensflare", "position") => "center",
        ("lensflare", "pointCount") => "points",
        ("star", "pointCount") => "points",
        ("star", "blendMode") => "blend",
        ("dots", "scale") => "zoom",
        ("dots", "radius") => "dotRadius",
        ("dots", "color") => "color1",
        ("dots", "position") => "offset",
        ("dots", "blendMode") => "blend",
        ("radialrays", "position") => "center",
        ("radialrays", "pointCount") => "count",
        ("radialrays", "rayWidth") => "width",
        ("lightning", "start") => "from",
        ("lightning", "end") => "to",
        ("lightning", "color1") => "color",
        ("energybeam", "start") => "from",
        ("energybeam", "end") => "to",
        ("energybeam", "color2") => "color",
        ("energybeam", "color3") => "haloColor",
        ("energybeam", "alpha") => "opacity",
        ("energybeam", "glowAlpha") => "glow",
        ("energybeam", "haloAlpha") => "halo",
        ("energybeam", "haloSpread") => "haloWidth",
        ("energybeam", "clip") => "span",
        ("energybeam", "blendMode") => "blend",
        ("starfield", "zoom") => "scale",
        ("starfield", "darkmatter") => "darkMatter",
        ("simplestarfield", "starParallax") => "position",
        ("simplestarfield", "starFeather") => "feather",
        ("simplestarfield", "starCount") => "amount",
        ("simplestarfield", "blendMode") => "blend",
        ("turbulence", "parr") => "parallax",
        ("turbulence", "offs") => "offset",
        ("turbulence", "blendMode") => "blend",
        ("clouds", "parr") => "parallax",
        ("clouds", "offs") => "offset",
        ("bend", "originType") => "origin",
        ("bend", "offset") => "start",
        ("bend", "oppositeType") => "before",
        ("bend", "highLimit") => "tuneHead",
        ("bend", "lowLimit") => "tuneTail",
        ("fractalwarp", "mag") => "strength",
        ("fractalwarp", "parr") => "parallax",
        ("fractalwarp", "offs") => "offset",
        ("fractalwarp", "octaves") => "complexity",
        ("curl", "curlDirection") => "direction",
        ("displacementmap", "offs") => "offset",
        ("displacementmap", "typex") => "xchannel",
        ("displacementmap", "typey") => "ychannel",
        ("displacementmap", "fromctr") => "fromCenter",
        ("polardisplacement", "offsAngle") => "angle",
        ("polardisplacement", "offsRadius") => "reach",
        ("polardisplacement", "typex") => "phi",
        ("polardisplacement", "typey") => "rho",
        ("polardisplacement", "centerPoint") => "center",
        ("polardisplacement", "fromctr") => "fromCenter",
        ("ominoglass", "strength") => "bevel",
        ("ominoglass", "featureSize") => "feature",
        ("ominoglass", "tintcolor") => "color",
        ("ominoglass", "shadingType") => "shading",
        ("ominoglass", "lightIntensity") => "intensity",
        ("ominoglass", "lightShine") => "shine",
        ("ominoglass", "lightSpec") => "specularity",
        ("ominoglass", "lightAmbient") => "ambient",
        ("ominoglass", "lightColor") => "light",
        ("ominoglass", "lightDir") => "direction",
        ("ominoglass", "lightDepth") => "elevation",
        ("ominoglass", "useLumaHeight") => "useLuma",
        ("ominoglass", "roughness") => "amount",
        ("ominoglass", "roughnessScale") => "scale",
        ("movealongpath", "angle") => "orientation",
        ("movealongpath", "tangent") => "rotate",
        ("repeatalongpath", "startPos") => "start",
        ("repeatalongpath", "endPos") => "end",
        ("repeatalongpath", "pathPhase") => "phase",
        ("repeatalongpath", "offset") => "rangePosition",
        ("repeatalongpath", "angle") => "rangeRotation",
        ("repeatalongpath", "scale") => "rangeScale",
        ("repeatalongpath", "alpha") => "rangeOpacity",
        ("repeatalongpath", "blend") => "fillAmount",
        ("scatterfield", "pos") => "position",
        ("scatterfield", "shapeSize") => "size",
        ("scatterfield", "shapeAngle") => "angle",
        ("scatterfield", "layerCount") => "amount",
        ("scatterfield", "blendMode") => "blending",
        ("scatterfield", "interpHue") => "interpolateHue",
        ("texttransform", "phase") => "offset",
        ("texttransform", "component") => "unit",
        ("texttransform", "anchor") => "anchorTo",
        ("texttransform", "angle") => "rotation",
        ("texttransform", "scale") => "scaleBy",
        ("texttransform", "shape") => "curve",

        ("autoshake" | "randomdisplace" | "randomjitter", "magnitude") => "mag",
        ("autoshake" | "randomjitter", "frequency") => "freq",
        ("hexagontileshift" | "hexagontilerotate" | "hexagontiling" | "hexgrid", "offset") => {
            "position"
        }
        ("hexagontileshift" | "hexagontilerotate", "count") => "size",
        ("hexagontilerotate", "rotation") => "rotate",
        ("hexagontilerotate", "random") => "twirl",
        ("hexagontiling", "mask") => "maskToLayer",
        ("hexagontiling", "crop") => "texCrop",
        ("hexagontiling", "edges") => "edgeMode",
        ("hexgrid", "opacity") => "alpha",
        ("hexgrid", "gap") => "lineWidth",
        ("hexgrid", "colors") => "colorMode",
        ("rastertransform", "sample") => "sampling",
        ("rastertransform" | "smoothedges", "maskToLayer") => "mask",
        ("tiles", "scale") => "zoom",
        ("tiles", "phase") => "offset",
        ("tiles", "vertoffs") => "vertical",
        ("fractalridges", "parr") => "parallax",
        ("fractalridges", "offs") => "offset",
        ("voronoicells", "scale") => "cellScale",
        ("voronoicells", "color") => "color1",
        ("stretchaxis", "mask") => "contentOnly",
        ("offset", "seamFeather") => "feather",
        ("timequant", "fps") => "stepsPerSecond",
        ("channelremaphsv", "h") => "hue",
        ("channelremaphsv", "s") => "sat",
        ("channelremaphsv", "v") => "val",
        ("channelremaphsv", "a") => "alpha",
        ("magnifybackground", "sampling") => "sample",
        ("magnifybackground", "magnify") => "scaleMask",
        ("gradientoverlay", "shape") => "gradType",
        ("gradientoverlay", "blend") => "blendMode",
        ("gradientoverlay", "opacity") => "alpha",
        ("fourcolor", "blend") => "blendMode",
        ("fourcolor", "softness") => "blend",
        ("fourcolor", "opacity") => "alpha",
        ("fourcolor", "point1") => "offset1",
        ("fourcolor", "point2") => "offset2",
        ("fourcolor", "point3") => "offset3",
        ("fourcolor", "point4") => "offset4",
        ("cartoon", "color") => "outline_color",
        ("colorbalance", "preserve") => "fixLum",
        ("fillbehind", "blur") => "strength",
        ("fillbehind", "bgAlpha") => "alpha",
        ("fillbehind", "tint") => "tintStrength",
        ("fillbehind", "scanStrength") => "scanLines",
        ("fillbehind", "scanCount") => "scanLineCount",
        ("darkglow", "blur") => "strength",
        ("lightglow", "blur") => "strength",
        ("lightglow", "opacity") => "alpha",
        ("softglow", "diffusion") => "strength",
        ("softglow", "opacity") => "alpha",
        ("softglow", "outside") => "outsideAlpha",
        ("bumpmap2", "texture") => "imgNo",
        ("bumpmap2", "textureScale") => "texScale",
        ("bumpmap2", "textureAngle") => "texAngle",
        ("bumpmap2", "textureStretch") => "texStretch",
        ("bumpmap2", "textureColor") => "texColor",
        ("bumpmap2", "coloring") => "texNo",
        ("bumpmap2", "textureCrop") => "texCrop",
        ("bumpmap2", "lightDirection") => "lightDir",
        ("rays", "reach") => "strength",
        ("rays", "center") => "centerPoint",
        ("rays", "color") => "fillColor",
        ("rays", "thresholdAdd") => "thresholdColor",
        ("radialshadow", "reach") => "size",
        ("longshadow", "reach") => "size",
        ("vignette", "extent") => "scale",
        ("vignette", "rounding") => "roundness",
        ("vignette", "color") => "overlaycolor",
        ("vignette" | "solidmatte", "punch") => "punchout",
        ("lumastamp", "low") => "clipLow",
        ("lumastamp", "high") => "clipHigh",
        ("fringeclean", "blur") => "thickness",
        ("fringeclean", "color1") => "excludeColor1",
        ("fringeclean", "color2") => "excludeColor2",
        ("fringeclean", "color3") => "excludeColor3",
        ("mattechoker", "blur") => "choke",
        ("mattechoker", "softness") => "feather",
        ("backdrop", "mix") => "fill",
        ("motionblur", "position") => "usePos",
        ("motionblur", "scale") => "useScale",
        ("motionblur", "rotation") => "useAngle",
        ("chromaticzoomblur", "amount") => "strength",
        ("warpblur", "parallax") => "parr",
        ("warpblur", "offset") => "position",
        ("warpblur", "strength") => "intensity",
        ("warpblur", "bias") => "offs",
        ("pixelate", "blockSize") => "size",
        ("blocknoise", "blockSize") => "size",
        ("tileshift" | "tilerotate" | "stripes", "count") => "amount",
        ("grid" | "tileshift" | "tilerotate" | "noise" | "blocknoise", "offset") => "position",
        ("tilerotate", "random") => "strength",
        ("wavewarp", "angle") => "a1d",
        ("wavewarp", "spacing") => "m1",
        ("wavewarp", "magnitude") => "m2",
        ("wavewarp", "warp") => "a2d",
        ("stretch", "cutAngle") => "angle",
        ("stretch", "span") => "stretch",
        ("stretch", "shift") => "offset",
        ("stretch", "spread") => "smooth",
        ("circularripple" | "innerbulge", "center") => "centerPoint",
        ("rgbsplit", "center") => "centerChannel",
        ("mirror", "blend") => "blendMode",
        ("channelmixer", "red") => "rmix",
        ("channelmixer", "green") => "gmix",
        ("channelmixer", "blue") => "bmix",
        ("grid" | "stripes", "punch") => "punchout",
        ("replacecolor", "source") => "oldcolor",
        ("replacecolor", "target") => "newcolor",
        ("replacecolor", "tolerance") => "threshold",
        ("replacecolor", "softness") => "feather",
        ("spotcolor", "sat") => "saturation",
        ("blocknoise", "strength") => "amount",
        ("exposure", "stops") => "exposure",
        ("fade", "inTime") => "fadeIn",
        ("fade", "outTime") => "fadeOut",
        ("posterize", "stepCount") => "levels",
        ("saturationvibrance", "vib") => "vibrance",
        ("invert", "invertRed") => "red",
        ("invert", "invertGreen") => "green",
        ("invert", "invertBlue") => "blue",
        (
            "blink" | "pulseopacity" | "flicker" | "swing" | "pulsesize" | "oscillate",
            "frequency",
        ) => "freq",
        ("pulseopacity" | "pulsesize" | "swing" | "oscillate", "wave") => "type",
        ("sharpen", "sharpness") => "strength",
        ("swing", "angle1") => "a1",
        ("swing", "angle2") => "a2",
        ("oscillate", "magnitude") => "mag",
        ("pulsesize", "grow") => "maxsize",
        ("pulsesize", "shrink") => "minsize",
        ("flicker", "intensity") => "mag",
        ("flicker", "speed") => "freq",
        ("countupdown", "add") => "offset",
        ("countupdown", "multiply") => "scale",
        ("textrandomizer", "keepSpaces") => "preserveSpace",
        ("textrandomizer", "evolution") => "evo",
        ("textprogress", "progress") => "end",
        ("solid", "amount") => "alpha",
        ("threshold" | "solid", "blend") => "blendMode",
        ("threshold", "level") | ("chromakey", "tolerance") => "threshold",
        ("chromakey", "key") => "keyColor",
        ("chromakey" | "lumakey" | "wipe", "softness") => "feather",
        ("lumakey", "threshold") => "lowThreshold",
        ("lumakey", "high") => "highThreshold",
        ("channelremap", "r") => "red",
        ("channelremap", "g") => "green",
        ("channelremap", "b") => "blue",
        ("channelremap", "a") => "alpha",
        ("dissolve", "progress")
        | ("blockdissolve", "strength")
        | ("streakstrips", "count")
        | ("checker", "cells") => "amount",
        ("checker", "offset") => "position",
        ("checker", "punch") => "punchout",
        ("blockdissolve", "blockSize") => "size",
        ("mosaic", "offset") => "phase",
        ("spinblur" | "spinstreaks", "sweep") => "angle",
        (
            "spinblur" | "spinstreaks" | "radialblur" | "zoomstreaks" | "twirl" | "bulge"
            | "radialwipe" | "kaleidoscope" | "vortexblur" | "lensblur",
            "center",
        ) => "centerPoint",
        ("kaleidoscope", "segments") => "rcount",
        ("kaleidoscope", "angle") => "offsetAngle",
        ("innerblur", "iterations") => "iter",
        ("squeeze" | "bulge", "amount")
        | ("innerblur", "blur")
        | ("radialblur" | "zoomstreaks", "zoom") => "strength",
        _ => name,
    }
}

pub fn migrate(e: &mut crate::project::Effect) {
    let key = crate::effects::resolve_key(&e.effect_type);
    if stage(key).is_none() {
        return;
    }
    // Preserve v1 IDs on disk. Both forms resolve to the same operation.
    let names: std::collections::BTreeSet<_> = e
        .parameters
        .keys()
        .chain(e.keyframes.keys())
        .cloned()
        .collect();
    for name in names {
        let id = if (key, name.as_str()) == ("temperature", "kelvin") {
            "temperature"
        } else {
            param_key(key, &name)
        };
        if id == name && !(key == "hexagontiling" && id == "stretch") {
            continue;
        }
        let convert = |v: &mut serde_json::Value| {
            match (key, name.as_str()) {
                ("hexagontilerotate" | "hexagontileshift", "count") => {
                    // Old counts span the short side. Pitch uses percent of that side.
                    if let Some(n) = v.as_f64() {
                        *v = (100. / n.clamp(0.5, 200.)).into();
                    }
                }
                ("hexagontiling", "stretch") if v.is_array() => {
                    if let (Some(x), Some(y)) = (v[0].as_f64(), v[1].as_f64()) {
                        *v = (x / y.max(0.01)).clamp(0.01, 10.).into();
                    }
                }
                ("hexagontiling", "edges") => *v = u8::from(v.as_i64() == Some(3)).into(),
                ("hexagontilerotate", "random") => {
                    if let Some(x) = v.as_f64() {
                        *v = (x * 360.).into()
                    }
                }
                ("hexgrid", "colors") => {
                    if let Some(x) = v.as_i64() {
                        *v = (x.clamp(0, 2) + 1).into()
                    }
                }
                _ => {}
            }
            if key == "bumpmap2" && name == "texture" {
                if let Some(i) = v.as_u64() {
                    *v = match i {
                        1..=6 => (i + 1).into(),
                        _ => 0.into(),
                    };
                }
            }
            if key == "lumastamp" && name == "high" {
                if let Some(n) = v.as_f64() {
                    *v = (1. - n).into();
                }
            }
            if name == "kelvin" {
                if let Some(n) = v.as_f64() {
                    *v = (n / 1000.).into();
                }
            }
            if matches!(name.as_str(), "invertRed" | "invertGreen" | "invertBlue") {
                if let Some(b) = v.as_bool() {
                    *v = u8::from(b).into();
                }
            }
        };
        if let Some(mut v) = e.parameters.remove(&name) {
            convert(&mut v);
            e.parameters.entry(id.into()).or_insert(v);
        }
        if let Some(mut keys) = e.keyframes.remove(&name) {
            for k in &mut keys {
                convert(&mut k.value);
            }
            e.keyframes.entry(id.into()).or_insert(keys);
        }
    }
}

/// Controls still waiting for a native implementation must never accept edits.
pub fn accepts(key: &str, param: &str) -> bool {
    match key {
        "pagecurl" => !matches!(
            param,
            "frontShadow" | "roll" | "rollAlpha" | "shadow" | "shine" | "space" | "style"
        ),
        "cube" => !matches!(
            param,
            "alDepth"
                | "alElev"
                | "alHeight"
                | "alLight"
                | "alShading"
                | "alight"
                | "edge"
                | "glossiness"
                | "light"
                | "lightHeight"
                | "lighting"
                | "shading"
                | "style"
                | "texAnchor"
                | "texMode"
        ),
        "box" => !matches!(
            param,
            "alElev"
                | "alLight"
                | "alight"
                | "faceStyle"
                | "glossiness"
                | "light"
                | "lightHeight"
                | "lightStyle"
                | "lighting"
                | "shading"
                | "smoothing"
                | "texAnchor"
                | "texMode"
        ),
        "hollowbox" => !matches!(
            param,
            "alElev"
                | "alLight"
                | "alight"
                | "glossiness"
                | "interior"
                | "light"
                | "lightHeight"
                | "lighting"
                | "shading"
                | "smoothing"
                | "style"
                | "texAnchor"
                | "texMode"
                | "thickness"
        ),
        "cylinder" => !matches!(
            param,
            "alElev"
                | "alLight"
                | "alight"
                | "glossiness"
                | "light"
                | "lightHeight"
                | "lighting"
                | "shading"
                | "smoothing"
                | "texAnchor"
                | "texMode"
        ),
        "ellipsoid" => !matches!(
            param,
            "alElev"
                | "alLight"
                | "alight"
                | "flattenRatio"
                | "glossiness"
                | "light"
                | "lightHeight"
                | "lighting"
                | "shading"
                | "squeezeRatio"
                | "texAnchor"
                | "texMode"
        ),
        "torus" | "spherize" => !matches!(
            param,
            "alElev"
                | "alLight"
                | "alight"
                | "glossiness"
                | "light"
                | "lightHeight"
                | "lighting"
                | "shading"
                | "texAnchor"
                | "texMode"
        ),
        "ring" => !matches!(
            param,
            "intensity" | "orientA" | "orientB" | "orientG" | "smoothing"
        ),
        "octahedron" => !matches!(
            param,
            "alElev"
                | "alHeight"
                | "alLight"
                | "alight"
                | "glossiness"
                | "light"
                | "lightHeight"
                | "lighting"
                | "radius"
                | "shading"
                | "texAnchor"
                | "texMode"
        ),
        "hexprism" => !matches!(
            param,
            "alElev"
                | "alLight"
                | "alight"
                | "depth"
                | "glossiness"
                | "light"
                | "lightHeight"
                | "lighting"
                | "shading"
                | "smoothing"
                | "texAnchor"
                | "texMode"
        ),
        "starprism" => !matches!(
            param,
            "alElev"
                | "alLight"
                | "alight"
                | "depth"
                | "glossiness"
                | "light"
                | "lightHeight"
                | "lighting"
                | "points"
                | "radius"
                | "shading"
                | "starStyle"
                | "style"
                | "texAnchor"
                | "texMode"
        ),
        "starpolyhedron" => !matches!(
            param,
            "alAmbient"
                | "alColor"
                | "alCrop"
                | "alMirror"
                | "alPos"
                | "alRepeatX"
                | "alRepeatY"
                | "alScale"
                | "alShine"
                | "alTexAngle"
                | "glossiness"
                | "intensity"
                | "light"
                | "lightHeight"
                | "lighting"
                | "orientA"
                | "orientB"
                | "orientG"
                | "points"
                | "radius"
                | "shading"
                | "smoothing"
                | "starDepth"
                | "starSize"
                | "style"
                | "texAnchor"
                | "texMode"
        ),
        "heart" => !matches!(
            param,
            "alElev"
                | "alLight"
                | "alight"
                | "depth"
                | "glossiness"
                | "heartSize"
                | "light"
                | "lightHeight"
                | "lighting"
                | "shading"
                | "smoothing"
                | "style"
                | "texAnchor"
                | "texMode"
        ),
        "cross" => !matches!(
            param,
            "alElev"
                | "alLight"
                | "alight"
                | "glossiness"
                | "keep"
                | "light"
                | "lightHeight"
                | "lighting"
                | "reach"
                | "shading"
                | "smoothing"
                | "style"
                | "texAnchor"
                | "texMode"
                | "thickness"
        ),
        "rasterextrude" => !matches!(
            param,
            "alElev"
                | "alLight"
                | "glossiness"
                | "interior"
                | "light"
                | "lightHeight"
                | "lighting"
                | "shading"
                | "style"
        ),
        "tunnel" => !matches!(
            param,
            "position"
                | "repeat"
                | "rotX"
                | "rotY"
                | "rotZ"
                | "scale"
                | "speed"
                | "style"
                | "twist"
                | "wrapStyle"
        ),
        "movealongpath" | "repeatalongpath" | "stroketaper" | "echo" | "glass" | "ominoglass"
        | "displacementmap" | "texttransform" => !matches!(param, "style" | "version"),
        "rastertransform" => param != "style",
        "pyramid" | "flip" => !matches!(
            param,
            "alight"
                | "alLight"
                | "alElev"
                | "light"
                | "lightHeight"
                | "lighting"
                | "glossiness"
                | "shading"
                | "style"
        ),
        _ => stage(key).is_some(),
    }
}
pub fn experimental(key: &str) -> bool {
    !matches!(
        key,
        "exposure"
            | "boxblur"
            | "invert"
            | "chromakey"
            | "fade"
            | "brightnesscontrast"
            | "scaleassist"
    )
}

#[cfg(test)]
mod tests {
    use super::{migrate, param_key};
    use crate::project::{Effect, Interpolation, Keyframe};
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn fractal_ridges_legacy_parameter_ids_migrate() {
        assert_eq!(param_key("fractalridges", "parr"), "parallax");
        assert_eq!(param_key("fractalridges", "offs"), "offset");
        let mut effect = Effect {
            id: "ridge".into(),
            effect_type: "com.alightcreative.effects.ridges2".into(),
            enabled: true,
            strength: 1.0,
            parameters: BTreeMap::from([
                ("parr".into(), json!([25.0, -12.0])),
                ("offs".into(), json!([90.0, 45.0])),
            ]),
            keyframes: BTreeMap::from([(
                "parr".into(),
                vec![Keyframe {
                    curve: None,
                    frame: 12,
                    value: json!([60.0, 0.0]),
                    interpolation: Interpolation::Bezier,
                }],
            )]),
        };
        migrate(&mut effect);
        assert_eq!(effect.parameters["parallax"], json!([25.0, -12.0]));
        assert_eq!(effect.parameters["offset"], json!([90.0, 45.0]));
        assert_eq!(effect.keyframes["parallax"][0].frame, 12);
        assert_eq!(effect.keyframes["parallax"][0].value, json!([60.0, 0.0]));
        assert_eq!(
            effect.keyframes["parallax"][0].interpolation,
            Interpolation::Bezier
        );
    }

    #[test]
    fn hex_migration_preserves_track_time_and_explicit_values() {
        let mut e = Effect {
            id: "cells".into(),
            effect_type: "hexagontilerotate".into(),
            enabled: true,
            strength: 1.,
            parameters: BTreeMap::from([
                ("count".into(), json!(20)),
                ("random".into(), json!(0.25)),
                ("rotation".into(), json!(45)),
                ("rotate".into(), json!(60)),
            ]),
            keyframes: BTreeMap::from([(
                "count".into(),
                vec![Keyframe {
                    curve: None,
                    frame: 8,
                    value: json!(4),
                    interpolation: Interpolation::Bezier,
                }],
            )]),
        };
        migrate(&mut e);
        assert_eq!(e.parameters["size"], json!(5.0));
        assert_eq!(e.parameters["twirl"], json!(90.0));
        assert_eq!(e.parameters["rotate"], json!(60));
        let k = &e.keyframes["size"][0];
        assert_eq!(
            (k.frame, &k.value, k.interpolation),
            (8, &json!(25.0), Interpolation::Bezier)
        );
        e.effect_type = "hexagontiling".into();
        e.parameters = BTreeMap::from([
            ("stretch".into(), json!([2, 4])),
            ("edges".into(), json!(3)),
        ]);
        e.keyframes.clear();
        migrate(&mut e);
        assert_eq!(e.parameters["stretch"], json!(0.5));
        assert_eq!(e.parameters["edgeMode"], json!(1));
        let saved = e.clone();
        migrate(&mut e);
        assert_eq!(e, saved);
    }

    #[test]
    fn polar_coordinates_is_a_raster_effect() {
        assert_eq!(super::stage("polar"), Some(super::Stage::Raster));
        assert_eq!(super::param_key("polar", "position"), "position");
    }
}
