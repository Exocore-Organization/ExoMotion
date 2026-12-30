fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let a=original(uv); let b=current(uv); let halo=b * strength * 0.75; return vec4f(a.rgb+halo.rgb*(1.0-a.rgb),max(a.a,halo.a));
}
