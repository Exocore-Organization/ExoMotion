fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let a=current(uv); let n=fract(sin(dot(floor(uv*90.),vec2f(12.9898,78.233)))*43758.5453); return vec4f(mix(a.rgb,vec3f(n)*a.a,strength),a.a);
}
