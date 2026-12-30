fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    return current(uv+vec2f(sin(uv.y*20.+params.info.z*3.)*strength*0.07,0.));
}
