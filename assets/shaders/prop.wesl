// 重機、建物、小物。頂点色の遮蔽と角のはげ、場所ごとの汚れ、坑内の光を足す。

import super::common::{fbm3, vnoise3, cave_light};
import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct Prop {
    // 種類（0 塗装や木、1 窓、2 灯り、3 ガラス、4 尾灯）、汚れ、角のはげ、予備
    kind: vec4<f32>,
    base: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> prop: Prop;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var light_vol: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var vol_samp: sampler;
// 0 = 光の格子の始まりと空の明るさ、1 = 窓の明かり、雨、光の格子の幅と高さ
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var info: texture_2d<f32>;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let i0 = textureLoad(info, vec2(0, 0), 0);
    let i1 = textureLoad(info, vec2(1, 0), 0);
    let p = in.world_position.xyz;
    let m = mesh_functions::get_world_from_local(in.instance_index);
    // 動いても模様がすべらないよう、部品の座標で汚れを付ける。描く順番の番号は、視点が動くたびに変わるので使わない
    let d = p - m[3].xyz;
    let q = vec3(dot(d, m[0].xyz), dot(d, m[1].xyz), dot(d, m[2].xyz)) / dot(m[1].xyz, m[1].xyz);
    let vol_size = vec4(i1.z, i1.w, i1.z, 1.0);
    let up = saturate(pbr.world_normal.y);
    var c = vec4(1.0, 0.0, 0.0, 1.0);
@if(VERTEX_COLORS) {
    c = in.color;
}
    let ao = mix(1.0, c.r, 0.9);
    var base = pbr.material.base_color;
    // in.color は標準の処理で色に掛かっているので、いったん戻す
@if(VERTEX_COLORS) {
    base = vec4(prop.base.rgb, base.a);
}
    let kind = u32(prop.kind.x + 0.5);
    let light = cave_light(light_vol, vol_samp, p, pbr.world_normal, vec4(i0.xyz, 0.3), vol_size, 1.0);
    let cave = 1.0 - smoothstep(0.8, 0.98, light.a);
    var glow = vec3(0.0);
    if (kind == 0u) {
        let n = fbm3(q * 2.3);
        let fine = vnoise3(q * 21.0);
        // 角の塗装がはげて、下の金属が出る
        let bare = smoothstep(0.55, 0.8, c.g * (0.45 + n) * prop.kind.z + fine * 0.12 * c.g);
        base = vec4(mix(base.rgb, vec3(0.2, 0.17, 0.14), bare * 0.85), 1.0);
        pbr.material.metallic = mix(pbr.material.metallic, 0.7, bare);
        // 土ぼこりは下と上向きの面、すき間に多い
        let low = smoothstep(1.8, 0.0, q.y + (n - 0.5) * 0.8);
        let dust = saturate((low * 0.55 + up * 0.3 + (1.0 - c.r) * 0.4) * smoothstep(0.25, 0.7, n + fine * 0.15)) * prop.kind.y;
        base = vec4(mix(base.rgb, vec3(0.21, 0.165, 0.115), dust), 1.0);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness * mix(0.8, 1.2, fine), 0.95, dust);
        base = vec4(base.rgb * mix(0.86, 1.1, n), 1.0);
    } else if (kind == 1u) {
        // 家ごとに、灯る窓と暗い窓がある
        let id = fract(sin(dot(floor(q.xz * 0.6 + 0.37) + floor(m[3].xz), vec2(12.9898, 78.233))) * 43758.5);
        let on = step(id, i1.x * 0.8);
        glow = vec3(1.0, 0.55, 0.22) * min(260.0, 2.6 / max(view.exposure, 1e-9)) * on * mix(0.6, 1.2, vnoise3(q * 1.7));
        pbr.material.reflectance = vec3(0.6);
    } else if (kind == 2u) {
        glow = min(base.rgb * vec3(1.0, 0.92, 0.78) * 26000.0, vec3(24.0 / max(view.exposure, 1e-9)));
    } else if (kind == 4u) {
        glow = vec3(1.0, 0.03, 0.01) * min(900.0, 4.0 / max(view.exposure, 1e-9));
    }
    // 細かい凹凸が1画素より小さくなる遠くでは、その分だけ粗い面とみなす。屋根や手すりの光のちらつきを防ぐ
    let dn = fwidth(pbr.N);
    pbr.material.perceptual_roughness = sqrt(saturate(pbr.material.perceptual_roughness * pbr.material.perceptual_roughness + min(dot(dn, dn) * 0.7, 0.45)));
    let wet = i1.y * (1.0 - cave);
    pbr.material.perceptual_roughness = clamp(mix(pbr.material.perceptual_roughness, 0.18, wet * 0.7), 0.06, 1.0);
    base = vec4(base.rgb * (1.0 - wet * 0.3), base.a);
    pbr.material.base_color = base;
    pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(ao)) * (1.0 - cave);
    pbr.specular_occlusion *= mix(ao, 1.0, 0.3) * mix(1.0, light.a, cave);
    let sky_in = vec3(0.86, 0.95, 1.06) * light.a * i0.w * cave;
    let bounce = (light.rgb + sky_in) * base.rgb * (1.0 - pbr.material.metallic * 0.6) * ao * 0.3183;
    pbr.material.emissive = vec4((bounce + glow) * view.exposure, 0.0);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
