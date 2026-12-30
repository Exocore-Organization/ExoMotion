fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let d=vec2f(strength*0.05,0.); let a=current(uv); return vec4f(current(uv+d).r,a.g,current(uv-d).b,a.a);
}
