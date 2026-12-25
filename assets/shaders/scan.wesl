// 岸の岩。立体スキャンの絵に、上を向いた面の苔、水ぎわの濡れ、足元の土の汚れを足す。

import super::common::{fbm3, vnoise3};
import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(101) var tex_a: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var tex_b: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var heights: texture_2d<f32>;

fn ground(xz: vec2<f32>) -> f32 {
    let g = xz * 4.0;
    let i = clamp(vec2<i32>(floor(g)), vec2(0), vec2<i32>(textureDimensions(heights)) - 2);
    let f = saturate(g - vec2<f32>(i));
    return mix(mix(textureLoad(heights, i, 0).r, textureLoad(heights, i + vec2(1, 0), 0).r, f.x), mix(textureLoad(heights, i + vec2(0, 1), 0).r, textureLoad(heights, i + vec2(1, 1), 0).r, f.x), f.y);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xyz;
    let layer = i32(in.uv_b.x + 0.5);
    let finer = exp2(view.mip_bias);
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let a = textureSampleGrad(tex_a, samp, in.uv, layer, dx * finer, dy * finer);
    let b = textureSampleGrad(tex_b, samp, in.uv, layer, dx * finer, dy * finer);
    // 絵の向きは、画面での変わり方から求める（Mikkelsen 2010）
    let geo = normalize(in.world_normal) * select(-1.0, 1.0, is_front);
    let px = dpdx(p);
    let py = dpdy(p);
    let r1 = cross(py, geo);
    let r2 = cross(geo, px);
    let tu = r1 * dx.x + r2 * dy.x;
    let tv = r1 * dx.y + r2 * dy.y;
    let inv = 1.0 / sqrt(max(max(dot(tu, tu), dot(tv, tv)), 1e-20));
    let d = b.rg * 2.0 - 1.0;
    let n = normalize(geo * sqrt(max(1.0 - dot(d, d), 0.05)) + (tu * d.x - tv * d.y) * inv * sign(dot(px, r1)) * 1.15);

    let tag = mesh_functions::get_tag(in.instance_index);
    let tint = f32(tag & 255u) / 255.0;
    // 地面からの高さ（急な斜面では、面までの距離）と、水ぎわの濡れ
    let above = saturate((p.y - ground(p.xz)) * 1.6);
    let soaked = smoothstep(0.22, 0.06, p.y - f32(tag >> 8u) * 0.01) * f32(tag >= 256u);
    var color = a.rgb * mix(vec3(0.72, 0.72, 0.74), vec3(1.25, 1.2, 1.1), tint);
    var rough = clamp(b.b, 0.45, 1.0);
    // 足元は、はねた土と細かい砂で汚れている
    if (above < 0.85) {
        let foot = smoothstep(0.55, 0.0, above + (vnoise3(p * 3.0) - 0.5) * 0.6);
        color = mix(color, vec3(0.085, 0.07, 0.052) * (0.7 + b.a * 0.5), foot * 0.6);
    }
    // 苔：上を向いた面と、くぼみに沿って広がる
    var moss = 0.0;
    if (soaked < 1.0) {
        let spread = fbm3(p * 0.55 + 7.0) * 0.62 + vnoise3(p * 5.0) * 0.2;
        moss = smoothstep(0.62, 0.8, spread + saturate(n.y) * 0.34 - b.a * 0.06) * (1.0 - soaked);
        if (moss > 0.0) {
            // 点々とした株が寄り集まって広がる
            let clump = vnoise3(p * 6.1) * 0.4 + vnoise3(p * 17.0) * 0.35 + vnoise3(p * 46.0) * 0.25;
            moss *= smoothstep(0.5, 0.58, clump + (moss - 0.62) * 0.5 - (b.a - 0.6) * 0.3);
            color = mix(color, mix(vec3(0.022, 0.031, 0.01), vec3(0.085, 0.092, 0.027), clump) * 1.1, moss * 0.85);
        }
    }
    rough = mix(rough, 0.96, moss);
    // 水ぎわは濡れて黒い
    color *= mix(1.0, 0.38, soaked);
    rough = mix(rough, 0.2, soaked);

    pbr.material.base_color = vec4(color, 1.0);
    pbr.material.perceptual_roughness = rough;
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3(0.42);
    pbr.N = normalize(mix(n, geo, moss * 0.4));
    pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(b.a * mix(0.55, 1.0, smoothstep(0.0, 0.35, above))));
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
