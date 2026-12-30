fn effect(uv: vec2f) -> vec4f {
    let strength = params.values[0].x;
    let a=current(uv); let d=pixel_size()*6.*strength; let b=(current(uv+vec2f(d.x,0.))+current(uv-vec2f(d.x,0.))+current(uv+vec2f(0.,d.y))+current(uv-vec2f(0.,d.y)))*0.25; let halo=b.a*strength; return vec4f(a.rgb+vec3f(0.4,0.7,1.)*halo*(1.-a.a),max(a.a,halo));
}
