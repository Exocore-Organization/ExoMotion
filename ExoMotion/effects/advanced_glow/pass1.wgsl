fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let d = vec2f(0.0,pixel_size().y) * strength * 14.0;
    return (current(uv) * 4.0 + (current(uv+d)+current(uv-d))*2.0 + current(uv+d*2.0)+current(uv-d*2.0))/10.0;
}
