// Input and output are premultiplied sRGB bytes (not sRGB texture views).
// All loads are at exact sample centers. No filtering across transparent edges.
@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var<uniform> params: vec4<f32>;

@vertex fn triangle(@builtin(vertex_index) index:u32) -> @builtin(position) vec4<f32> {
    let p=array<vec2f,3>(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3));
    return vec4f(p[index],0,1);
}

fn read_pixel(p:vec2i) -> vec4f {
    if any(p < vec2i(0)) || any(p >= vec2i(textureDimensions(input_tex))) {
        return vec4f(0);
    }
    return textureLoad(input_tex,p,0);
}
@fragment fn filter_pixel(@builtin(position) pos:vec4f) -> @location(0) vec4f {
    let p=vec2i(pos.xy);
    let src=read_pixel(p);
    if params.w == 0.0 {
        if src.a == 0.0 { return vec4f(0); }
        let base=max(src.rgb/src.a+params.z,vec3f(0));
        let bright=pow(base,vec3f(params.y))*params.x;
        return vec4f(min(bright,vec3f(1))*src.a,src.a);
    }
    let step=select(vec2i(0,1),vec2i(1,0),params.w==1.0);
    let radius=params.x;
    var sum=src;
    for(var i=1; i<=i32(ceil(radius)); i++) {
        let weight=min(1.0,radius+1.0-f32(i));
        sum+=weight*(read_pixel(p+step*i)+read_pixel(p-step*i));
    }
    return sum/(2.0*radius+1.0);
}
