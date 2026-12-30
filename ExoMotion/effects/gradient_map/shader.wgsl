fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let a=current(uv); let l=dot(a.rgb,vec3f(0.2126,0.7152,0.0722))/max(a.a,0.001); let b=mix(vec3f(0.10,0.20,0.55),vec3f(1.,0.65,0.20),l)*a.a; return vec4f(mix(a.rgb,b,strength),a.a);
}
