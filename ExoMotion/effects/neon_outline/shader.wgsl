fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let d=pixel_size()*3.; let a=current(uv); let g=length(current(uv+d).rgb-current(uv-d).rgb); return vec4f(mix(a.rgb,vec3f(0.1,0.95,0.8)*a.a,clamp(g*strength*3.,0.,1.)),a.a);
}
