// ExoMotion native GPU finishing shader.
//
// Depth-limited occlusion, disk lens taps and vignette adapted from
// NoCodeHack animation-engine engine/renderer/shaders/finish.frag.glsl
// (commit 6f317821e63c1afcaac873d3973aebe5cab3b87d), Apache-2.0.
// Source attribution and full third-party license are in the repository NOTICE.
// Changes: WGSL, actual separate linear-depth texture, alpha-preserving
// compositing, explicit emissive HDR texture, bounded separable bloom,
// exponential distance fog and optional independent ACES filmic approximation.

struct Settings {
    // Resolution in pixels, ao strength, scene-unit AO radius.
    resolution_ao: vec4<f32>,
    // Depth of field, focus distance, fog density, fog start.
    lens_fog: vec4<f32>,
    // Linear fog RGB, bloom intensity.
    color_bloom: vec4<f32>,
    // Exposure multiplier, ACES (0/1), vignette, heterogeneous volume amount.
    grade: vec4<f32>,
};

@group(0) @binding(0) var source_color: texture_2d<f32>;
@group(0) @binding(1) var linear_depth: texture_2d<f32>;
@group(0) @binding(2) var emissive_mask: texture_2d<f32>;
@group(0) @binding(3) var bloom_input: texture_2d<f32>;
@group(0) @binding(4) var<uniform> cfg: Settings;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // One full-screen oversized triangle.
    let px = f32((index << 1u) & 2u);
    let py = f32(index & 2u);
    return vec4<f32>(px * 2.0 - 1.0, py * 2.0 - 1.0, 0.0, 1.0);
}

fn clamp_source(p: vec2<i32>) -> vec2<i32> {
    return clamp(p, vec2<i32>(0), vec2<i32>(textureDimensions(source_color)) - 1);
}

fn depth_at(p: vec2<i32>) -> f32 {
    return textureLoad(linear_depth, clamp_source(p), 0).r;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let high = pow(max((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(0.0)), vec3<f32>(2.4));
    return select(high, c / 12.92, c <= vec3<f32>(0.04045));
}
fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let positive = max(c, vec3<f32>(0.0));
    let high = 1.055 * pow(positive, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, 12.92 * positive, positive <= vec3<f32>(0.0031308));
}
fn straight_color(c: vec4<f32>) -> vec3<f32> {
    return srgb_to_linear(clamp(c.rgb / max(0.000001, c.a), vec3<f32>(0.0), vec3<f32>(1.0)));
}
fn emission_at(p: vec2<i32>) -> vec3<f32> {
    let extent = vec2<i32>(textureDimensions(emissive_mask));
    let e = textureLoad(emissive_mask, clamp(p, vec2<i32>(0), extent - 1), 0);
    // Alpha carries source-local emissive strength 0..4; not transparency.
    // A non-emissive pixel has strength 0. Source coverage remains in color alpha.
    return e.rgb * (e.a * 4.0);
}
fn radiance_at(p: vec2<i32>) -> vec3<f32> {
    let clamped_p = clamp_source(p);
    let c = textureLoad(source_color, clamped_p, 0);
    if (c.a <= 0.0) {
        return vec3<f32>(0.0);
    }
    return straight_color(c) + emission_at(clamped_p);
}

// Extract only explicitly emissive HDR contributors. The fixed quarter-resolution
// target averages a real 4x4 source footprint with no unbounded mip-chain allocation.
@fragment
fn fs_extract(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(frag.xy) * 4;
    let size = vec2<i32>(textureDimensions(source_color));
    var total = vec3<f32>(0.0);
    var weight = 0.0;
    for (var y = 0; y < 4; y += 1) {
        for (var x = 0; x < 4; x += 1) {
            let q = p + vec2<i32>(x, y);
            if (all(q < size)) {
                let src = textureLoad(source_color, q, 0);
                let e = emission_at(q);
                let emissive = max(e.r, max(e.g, e.b));
                if (emissive > 0.0 && src.a > 0.0) {
                    // Adapt the upstream highlight threshold and warm highlight
                    // weighting, but never infer emission from LDR brightness.
                    let c = straight_color(src) + e;
                    let bright = max(vec3<f32>(0.0), c - vec3<f32>(0.877));
                    total += bright * src.a * min(1.0, emissive);
                }
                weight += 1.0;
            }
        }
    }
    return vec4<f32>(total / max(1.0, weight), 1.0);
}

fn bloom_at(p: vec2<i32>) -> vec3<f32> {
    let limit = vec2<i32>(textureDimensions(bloom_input)) - 1;
    return textureLoad(bloom_input, clamp(p, vec2<i32>(0), limit), 0).rgb;
}

fn blur9(p: vec2<i32>, axis: vec2<i32>) -> vec3<f32> {
    // Normalized nine-tap Gaussian. True separable blur in linear HDR.
    var c = bloom_at(p) * 0.227027;
    c += (bloom_at(p + axis) + bloom_at(p - axis)) * 0.1945946;
    c += (bloom_at(p + axis * 2) + bloom_at(p - axis * 2)) * 0.1216216;
    c += (bloom_at(p + axis * 3) + bloom_at(p - axis * 3)) * 0.054054;
    c += (bloom_at(p + axis * 4) + bloom_at(p - axis * 4)) * 0.016216;
    return c;
}

@fragment
fn fs_blur_h(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(blur9(vec2<i32>(frag.xy), vec2<i32>(1, 0)), 1.0);
}
@fragment
fn fs_blur_v(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(blur9(vec2<i32>(frag.xy), vec2<i32>(0, 1)), 1.0);
}

fn sample_bloom(pixel: vec2<f32>) -> vec3<f32> {
    // Bilinear reconstruction using unfilterable-safe textureLoad.
    let q = pixel / cfg.resolution_ao.xy * vec2<f32>(textureDimensions(bloom_input)) - vec2<f32>(0.5);
    let base = vec2<i32>(floor(q));
    let f = fract(q);
    return mix(
        mix(bloom_at(base), bloom_at(base + vec2<i32>(1, 0)), f.x),
        mix(bloom_at(base + vec2<i32>(0, 1)), bloom_at(base + vec2<i32>(1, 1)), f.x),
        f.y
    );
}

fn rotate_disk(v: vec2<f32>) -> vec2<f32> {
    // Golden-angle spiral basis from the upstream lens/occlusion pass.
    return vec2<f32>(-0.73737 * v.x - 0.67549 * v.y, 0.67549 * v.x - 0.73737 * v.y);
}

fn filmic_aces(c: vec3<f32>) -> vec3<f32> {
    // Narkowicz ACES filmic fit; this is a bounded ACES-inspired curve, not
    // the official ACES RRT/ODT color-management transform.
    let x = max(c, vec3<f32>(0.0));
    return clamp((x * (2.51 * x + vec3<f32>(0.03))) /
        (x * (2.43 * x + vec3<f32>(0.59)) + vec3<f32>(0.14)),
        vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_finish(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(frag.xy);
    let src = textureLoad(source_color, p, 0);

    // Preserve exact source coverage, and never paint glow across a transparent
    // silhouette. Separate layers continue to composite correctly in ExoMotion.
    if (src.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    let depth = depth_at(p);
    var c = radiance_at(p);
    let side = max(cfg.resolution_ao.x, cfg.resolution_ao.y);

    // Actual linear-depth bokeh. Exclude invalid/background/nearer layers;
    // the radius depends on the relative focus distance, never image luminance.
    if (cfg.lens_fog.x > 0.0 && depth > 0.0) {
        let radius = cfg.lens_fog.x * min(20.0, 0.012 * side * abs(1.0 - cfg.lens_fog.y / max(0.002, depth)));
        if (radius >= 0.65) {
            var total = c;
            var weight = 1.0;
            var r = vec2<f32>(0.761, 0.649);
            for (var i = 0; i < 16; i += 1) {
                r = rotate_disk(r);
                let q = clamp_source(p + vec2<i32>(round(r * radius * sqrt((f32(i) + 0.5) / 16.0))));
                let other_depth = depth_at(q);
                let a = textureLoad(source_color, q, 0).a;
                if (other_depth > 0.0 && a > 0.0) {
                    let separation = abs(other_depth - depth) / max(depth, 0.002);
                    let depth_gate = (1.0 - smoothstep(0.08, 0.45, separation))
                        * mix(0.055, 1.0, smoothstep(0.85, 0.98, other_depth / depth));
                    let v = radiance_at(q);
                    let w = a * depth_gate * (1.0 + 0.2 * min(dot(v, v), 6.0));
                    total += v * w;
                    weight += w;
                }
            }
            c = total / max(1.0, weight);
        }
    }

    // The nearby depth-limited AO formula is adapted from finish.frag.glsl.
    // The cutoff is in stable scene units so separated surfaces do not create
    // a false dark outline against distant silhouettes.
    if (cfg.resolution_ao.z > 0.0 && depth > 0.0) {
        var occ = 0.0;
        var r = vec2<f32>(0.761, 0.649);
        let radius_px = clamp(cfg.resolution_ao.w * side / max(0.05, depth) * 0.45, 2.0, 22.0);
        for (var i = 0; i < 12; i += 1) {
            r = rotate_disk(r);
            let tap = (2.0 + f32(i) * 1.7) / 20.7 * radius_px;
            let q = p + vec2<i32>(round(r * tap));
            if (all(q >= vec2<i32>(0)) && all(q < vec2<i32>(textureDimensions(source_color)))) {
                let d = depth_at(q);
                let coverage = textureLoad(source_color, q, 0).a;
                if (d > 0.0 && coverage > 0.0) {
                    let dz = depth - d;
                    let world_radius = max(0.0003, depth * tap / side * 2.0);
                    occ += smoothstep(0.31, 1.84, dz / world_radius)
                        * (1.0 - smoothstep(cfg.resolution_ao.w * 0.17, cfg.resolution_ao.w, dz))
                        * coverage;
                }
            }
        }
        c *= vec3<f32>(1.0) - vec3<f32>(0.52, 0.47, 0.36) * (occ / 12.0 * cfg.resolution_ao.z);
    }

    // Depth-only homogeneous medium is the cheapest mode. The optional layered
    // medium really integrates extinction and in-scattering over eight segments.
    // The rays use view-local normalized screen coordinates and axial camera
    // distance, not a world-space position buffer; there are no shadowed shafts.
    if (cfg.lens_fog.z > 0.0 && depth > 0.0) {
        let travel = max(0.0, depth - cfg.lens_fog.w);
        if (cfg.grade.w > 0.001 && travel > 0.0001) {
            let ndc = (frag.xy / cfg.resolution_ao.xy - vec2<f32>(0.5)) * 2.0;
            // Approximate view-local cone of rays, up positive for height falloff.
            let ray = vec3<f32>(ndc.x, -ndc.y, 1.0);
            let ds = travel / 8.0;
            var transmission = 1.0;
            var scattered = vec3<f32>(0.0);
            for (var i = 0; i < 8; i += 1) {
                let position = ray * (cfg.lens_fog.w + (f32(i)+0.5)*ds);
                // Denser low fog with smooth layered bands; no random noise or
                // time-dependent flicker. The view-local pattern follows camera.
                let height = exp(-max(0.0, position.y+0.2) * 2.3);
                let wave = 0.73 + 0.27 * sin(position.x*2.1 + position.z*1.1)
                                  * sin(position.z*1.8 - position.y*3.1);
                let density_shape = 0.12 + 1.65 * height * wave;
                let density = cfg.lens_fog.z * mix(1.0, density_shape, cfg.grade.w);
                let segment_t = exp(-density * ds);
                let unshadowed_light = mix(1.0, 0.91 + 0.09 * height, cfg.grade.w);
                scattered += cfg.color_bloom.rgb * unshadowed_light * (1.0-segment_t) * transmission;
                transmission *= segment_t;
            }
            c = c * transmission + scattered;
        } else {
            let transmission = exp(-cfg.lens_fog.z * travel);
            c = c * transmission + cfg.color_bloom.rgb * (1.0 - transmission);
        }
    }

    c += sample_bloom(frag.xy) * cfg.color_bloom.w * vec3<f32>(1.0, 0.945, 0.862);
    c *= cfg.grade.x;
    if (cfg.grade.y > 0.5) {
        c = filmic_aces(c);
    }
    let centered = (frag.xy / cfg.resolution_ao.xy - vec2<f32>(0.5)) * vec2<f32>(1.24, 1.0);
    c *= 1.0 - 0.75 * cfg.grade.z * pow(dot(centered, centered), 1.52);
    let rgb = clamp(linear_to_srgb(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0))), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(rgb * src.a, src.a);
}
