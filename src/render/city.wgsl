// (common.wgsl is put in front)

@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) rel: vec3<f32>,
    @location(2) @interpolate(flat) solid: f32,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) at: vec4<f32>) -> VsOut {
    var o: VsOut;
    o.rel = pos + at.xyz;
    o.clip = g.view_proj * vec4<f32>(o.rel, 1.0);
    o.uv = uv;
    o.solid = at.w;
    return o;
}

@fragment
fn fs(i: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(picture, picture_sampler, i.uv).rgb;
    // (seen through: pixels left out, evenly)
    if (i.solid < 0.995) {
        let p = vec2<u32>(i.clip.xy) & vec2<u32>(3u);
        var bayer = array<f32, 16>(0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
        if ((bayer[p.y * 4u + p.x] + 0.5) / 16.0 > i.solid) { discard; }
    }
    if (veiled(i.rel.z, i.clip)) { discard; }
    // (the sun is in the picture already: only the hour's light makes it darker)
    let day = clamp(dot(g.sun_color.rgb * max(g.sun_dir.z, 0.0) + g.light_b.rgb + g.light_c.rgb, vec3<f32>(0.3333)), 0.04, 1.0);
    return vec4<f32>(tonemap(apply_fog(c * day, i.rel)), 1.0);
}
