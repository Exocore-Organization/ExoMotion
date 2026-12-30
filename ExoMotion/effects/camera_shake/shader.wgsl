fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let t=params.info.z; let d=vec2f(sin(t*25.),cos(t*19.))*strength*0.045; return current(uv+d);
}
