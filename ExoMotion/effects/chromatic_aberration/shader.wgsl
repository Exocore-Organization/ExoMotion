fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let d=(uv-vec2f(0.5))*strength*0.16; let a=current(uv); return vec4f(current(uv+d).r,a.g,current(uv-d).b,a.a);
}
