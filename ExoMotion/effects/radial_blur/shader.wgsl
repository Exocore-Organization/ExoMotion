fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let d=(uv-vec2f(0.5))*strength*0.18; return (current(uv)*2.0+current(uv+d)+current(uv-d)+current(uv+d*2.0)+current(uv-d*2.0))/6.0;
}
