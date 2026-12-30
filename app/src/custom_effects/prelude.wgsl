struct Uniforms {
    info: vec4f, // target width, height, time seconds, frame index
    source_info: vec4f, // original width, height, duration seconds, pass index
    values: array<vec4f,16>,
}
@group(0) @binding(0) var current_tex: texture_2d<f32>;
@group(0) @binding(1) var original_tex: texture_2d<f32>;
@group(0) @binding(2) var linear_sampler: sampler;
@group(0) @binding(3) var<uniform> params: Uniforms;
fn current(uv:vec2f)->vec4f { return textureSample(current_tex,linear_sampler,uv); }
fn original(uv:vec2f)->vec4f { return textureSample(original_tex,linear_sampler,uv); }
fn pixel_size()->vec2f { return 1.0/params.info.xy; }
