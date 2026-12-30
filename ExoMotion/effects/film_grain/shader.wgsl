fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let a=current(uv); let n=fract(sin(dot(floor(uv*params.info.xy),vec2f(12.9898,78.233))+params.info.w)*43758.5453)-0.5; return vec4f(a.rgb+vec3f(n*strength*0.25*a.a),a.a);
}
