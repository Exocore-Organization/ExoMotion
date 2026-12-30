fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let t=params.info.z; let d=vec2f(sin(uv.y*31.+t)*sin(uv.x*13.),cos(uv.x*27.-t)*sin(uv.y*20.))*0.1*strength; return current(uv+d);
}
