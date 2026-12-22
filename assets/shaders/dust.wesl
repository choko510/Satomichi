// 粉じんと霧吹き。坑内の光、太陽、前照灯を受けて光る、やわらかい煙。

import super::common::{fbm3, cave_light};
import bevy_pbr::{
    prepass::utils::prepass_depth,
    render::{
        mesh_view_bindings::view,
        pbr_fragment::pbr_input_from_standard_material,
        forward_io::{VertexOutput, FragmentOutput},
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
        view_transformations::depth_ndc_to_view_z,
    },
};

@group(constants::MATERIAL_BIND_GROUP) @binding(101) var light_vol: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var vol_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var info: texture_2d<f32>;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // uv は中心からの差に、粒ごとの種を整数で足したもの
    let seed = floor(in.uv / 4.0);
    let q = in.uv - seed * 4.0 - 2.0;
    let r = length(q);
    let p = in.world_position.xyz;
    let n1 = fbm3(vec3(q * 1.3 + seed * 7.3, seed.x * 1.7 + in.color.a * 0.6));
    let shape = smoothstep(1.0, 0.1, r + (n1 - 0.5) * 0.9);
    let mine = -depth_ndc_to_view_z(in.position.z);
    var soft = 1.0;
@if(DEPTH_PREPASS) {
    let behind = -depth_ndc_to_view_z(prepass_depth(in.position, 0u));
    soft = saturate((behind - mine) / 0.7);
}
    let a = shape * in.color.a * soft * smoothstep(0.35, 1.6, mine);
    if (a < 0.003) { discard; }
    let i0 = textureLoad(info, vec2(0, 0), 0);
    let i1 = textureLoad(info, vec2(1, 0), 0);
    let size = vec4(i1.z, i1.w, i1.z, 1.0);
    let v = normalize(view.world_position.xyz - p);
    let light = cave_light(light_vol, vol_samp, p, v, vec4(i0.xyz, 0.0), size, 1.0);
    let cave = 1.0 - smoothstep(0.8, 0.98, light.a);
    var pbr = pbr_input_from_standard_material(in, is_front);
    // 丸い煙として光を受けさせる
    let right = normalize(cross(vec3(0.0, 1.0, 0.0), v) + vec3(1e-5, 0.0, 0.0));
    let bent = normalize(v * sqrt(max(0.05, 1.0 - r * r * 0.8)) + right * q.x * 0.8 + cross(v, right) * q.y * 0.8);
    pbr.world_normal = bent;
    pbr.N = bent;
    pbr.material.base_color = vec4(in.color.rgb, a);
    pbr.material.perceptual_roughness = 1.0;
    pbr.material.reflectance = vec3(0.0);
    pbr.material.diffuse_transmission = 0.5;
    pbr.diffuse_occlusion = vec3(1.0 - cave);
    pbr.specular_occlusion = 0.0;
    let sky_in = vec3(0.86, 0.95, 1.06) * light.a * i0.w * cave;
    pbr.material.emissive = vec4((light.rgb + sky_in) * in.color.rgb * 0.3183 * view.exposure, 0.0);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    out.color.a = a;
    return out;
}
