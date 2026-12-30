fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let n=mix(512.,12.,strength); return current((floor(uv*n)+0.5)/n);
}
