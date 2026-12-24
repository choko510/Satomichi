// 拡大し終えた絵を、描いた大きさへ縮める。光のにじみは、この小さい絵に掛ける。

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var full: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct Out {
    @location(0) view: vec4<f32>,
    // にじみを掛ける前の控え（present.wesl）
    @location(1) keep: vec4<f32>,
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> Out {
    // 縮める割合に合わせた四角の、4点の平均
    let d = vec2(length(dpdx(in.uv)), length(dpdy(in.uv))) * 0.25;
    var c = textureSampleLevel(full, samp, in.uv + vec2(-d.x, -d.y), 0.0).rgb;
    c += textureSampleLevel(full, samp, in.uv + vec2(d.x, -d.y), 0.0).rgb;
    c += textureSampleLevel(full, samp, in.uv + vec2(-d.x, d.y), 0.0).rgb;
    c += textureSampleLevel(full, samp, in.uv + vec2(d.x, d.y), 0.0).rgb;
    var o: Out;
    o.view = vec4(c * 0.25, 1.0);
    o.keep = o.view;
    return o;
}
