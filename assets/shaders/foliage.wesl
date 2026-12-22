// 木と下草。下草は地形の高さと土の種類を直接読むので、掘られたり踏まれたりすると自分で消える。

import super::common::{hash21, vnoise2, fbm2};
import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions,
    mesh_view_bindings::view,
};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::{io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex}, bindings as prepass_bindings};
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings::globals,
};
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wind: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var leaf_a: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var leaf_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var leaf_b: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var bark_a: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var bark_b: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var heights: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var cells: texture_2d<u32>;

fn height_lerp(xz: vec2<f32>) -> f32 {
    let g = xz * 4.0;
    let m = vec2<i32>(textureDimensions(heights)) - 2;
    let i = clamp(vec2<i32>(floor(g)), vec2(0), m);
    let f = g - floor(g);
    let a = mix(textureLoad(heights, i, 0).r, textureLoad(heights, i + vec2(1, 0), 0).r, f.x);
    let b = mix(textureLoad(heights, i + vec2(0, 1), 0).r, textureLoad(heights, i + vec2(1, 1), 0).r, f.x);
    return mix(a, b, f.y);
}

// 風。大きなうねりと、枝ごとの細かなふるえ
fn sway(p: vec3<f32>, amount: f32, phase: f32, t: f32) -> vec3<f32> {
    let gust = vnoise2(p.xz * 0.035 - wind.xy * t * 0.35) * 0.8 + vnoise2(p.xz * 0.15 - wind.xy * t * 0.9) * 0.35;
    let s = sin(t * (1.6 + phase * 1.4) + phase * 6.28 + p.x * 0.4) * 0.35 + sin(t * 4.3 + phase * 17.0 + p.z) * 0.12;
    let a = amount * wind.z;
    return vec3(wind.x, 0.0, wind.y) * (gust - 0.25 + s * 0.4) * a + vec3(0.0, s * 0.18 * a, 0.0);
}

struct Placed { p: vec3<f32>, n: vec3<f32>, tint: f32, base: vec3<f32> }

fn place(pos: vec3<f32>, nor: vec3<f32>, uv1: vec2<f32>, color: vec4<f32>, instance: u32) -> Placed {
    let m = mesh_functions::get_world_from_local(instance);
    let code = u32(uv1.x + 0.5);
    let kind = code >> 5u;
    var o: Placed;
    o.p = (m * vec4(pos, 1.0)).xyz;
    o.n = normalize((m * vec4(nor, 0.0)).xyz);
    o.tint = fract(hash21(m[3].xz * 1.37) + color.b * 0.35);
    o.base = o.p;
    if (kind == 0u) { return o; }
    // 下草：株の根元が立つマスを調べ、生えない場所なら点につぶす
    let q = u32(uv1.y + 0.5);
    let local = vec3(f32(q >> 8u) / 64.0, 0.0, f32(q & 255u) / 64.0);
    let root = (m * vec4(local, 1.0)).xz;
    let c = vec2<i32>(floor(root * 4.0 + 0.5));
    let dim = vec2<i32>(textureDimensions(cells));
    let cell = textureLoad(cells, clamp(c, vec2(0), dim - 1), 0);
    let r = hash21(root * 3.1);
    let big = fbm2(root * 0.11);
    var grow = 0.0;
    if (kind == 1u) { grow = f32(cell.r == 1u) * mix(0.55, 1.15, big) * mix(0.75, 1.2, r); }
    if (kind == 2u) { grow = f32(cell.r == 0u) * smoothstep(0.50, 0.58, big + (r - 0.5) * 0.25) * mix(0.75, 1.2, r); }
    if (kind == 3u) { grow = f32(cell.r == 0u) * smoothstep(0.47, 0.41, big + (r - 0.5) * 0.2) * mix(0.7, 1.25, r); }
    if (kind == 4u) { grow = f32(cell.r == 5u) * mix(0.9, 1.1, r); }
    // 新しい土と踏み固めた土には生えない
    grow *= 1.0 - smoothstep(0.25, 0.5, max(f32(cell.a), f32(cell.b)) / 255.0);
    if (any(c < vec2(1)) || any(c >= dim - 1)) { grow = 0.0; }
    let base = vec3(root.x, height_lerp(root), root.y);
    let flat_p = vec3(o.p.x, m[3].y + pos.y, o.p.z);
    let off = vec3(o.p.x - root.x, pos.y, o.p.z - root.y) * grow;
    o.p = base + off;
    // 斜面に沿って根元をずらす
    o.p.y += (height_lerp(o.p.xz) - base.y) * saturate(1.0 - pos.y * 2.0) * step(0.01, grow);
    o.base = base;
    o.tint = big;
    return o;
}

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
@if(PREPASS_PIPELINE && !NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    let nor = vec3(0.0, 1.0, 0.0);
@else
    let nor = v.normal;
    let q = place(v.position, nor, v.uv_b, v.color, vertex_in.instance_index);
    let size = select(1.0, 0.25, u32(v.uv_b.x + 0.5) >= 32u);
    let amp = v.color.g * (1.0 + 0.0 * size);
    let p = q.p + sway(q.p, amp, v.color.b, globals.time);
    out.world_position = vec4(p, 1.0);
    out.position = position_world_to_clip(p);
    out.uv = v.uv;
    out.uv_b = vec2(f32(u32(v.uv_b.x + 0.5) & 31u), 0.0);
    out.color = vec4(v.color.r, q.tint, v.color.b, 1.0);
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = q.n;
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
    out.previous_world_position = vec4(q.p + sway(q.p, amp, v.color.b, globals.time - globals.delta_time), 1.0);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(vertex_in.instance_index, mesh_functions::get_world_from_local(vertex_in.instance_index)[3]);
    return out;
}

fn cut(uv: vec2<f32>, layer: f32, sharp: f32) -> vec4<f32> {
    let code = u32(layer + 0.5);
    if (code >= 16u) { return vec4(1.0); }
    let c = textureSample(leaf_a, leaf_samp, uv, code);
    if (c.a < 0.5) { discard; }
    return c;
}

@if(PREPASS_PIPELINE)
fn dither_range(in: VertexOutput) {
@if(VISIBILITY_RANGE_DITHER)
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
}

@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    dither_range(in);
    let c = cut(in.uv, in.uv_b.x, 0.0);
@if(NORMAL_PREPASS) {
    // 裏向きのまま渡すと、SSAO が「完全に隠れた面」とみなして真っ黒になる
    let n = normalize(in.world_normal);
    let v = view.world_position.xyz - in.world_position.xyz;
    out.normal = vec4(n * select(-1.0, 1.0, dot(n, v) >= 0.0) * 0.5 + 0.5, 1.0);
}
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;
@if(MOTION_VECTOR_PREPASS) {
    let a = view.unjittered_clip_from_world * in.world_position;
    let b = prepass_bindings::previous_view_uniforms.unjittered_clip_from_world * in.previous_world_position;
    out.motion_vector = (a.xy / a.w - b.xy / b.w) * vec2(0.5, -0.5);
}
    return out;
}
@if(PREPASS_PIPELINE && !PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) {
    dither_range(in);
    let c = cut(in.uv, in.uv_b.x, 0.0);
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER)
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
    let code = u32(in.uv_b.x + 0.5);
    var pbr = pbr_input_from_standard_material(in, front);
    var n = normalize(in.world_normal);
    var color: vec3<f32>;
    let ao = in.color.r;
    if (code >= 16u) {
        let a = textureSample(bark_a, leaf_samp, in.uv, 14u);
        let b = textureSample(bark_b, leaf_samp, in.uv, 14u);
        let up = vec3(0.0, 1.0, 0.0);
        let side = normalize(cross(up, n));
        let d = b.rg * 2.0 - 1.0;
        n = normalize(n + side * d.x + up * d.y);
        color = a.rgb * vec3(0.95, 0.85, 0.78) * mix(0.7, 1.05, in.color.g);
        pbr.material.perceptual_roughness = 0.9;
        pbr.material.diffuse_transmission = 0.0;
        pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(b.a * ao));
    } else {
        let a = cut(in.uv, in.uv_b.x, 1.0);
        let b = textureSample(leaf_b, leaf_samp, in.uv, code).rgb * 2.0 - 1.0;
        // 絵の中の葉の向きを、板の向きに合わせて足す
        let dx = dpdx(in.world_position.xyz);
        let dy = dpdy(in.world_position.xyz);
        let ux = dpdx(in.uv);
        let uy = dpdy(in.uv);
        let det = ux.x * uy.y - uy.x * ux.y;
        let t = normalize((dx * uy.y - dy * ux.y) * sign(det) + vec3(1e-5));
        let bt = normalize((dy * ux.x - dx * uy.x) * sign(det) + vec3(0.0, 1e-5, 0.0));
        let near = 1.0 - smoothstep(15.0, 70.0, distance(in.world_position.xyz, view.world_position.xyz)) * 0.6;
        n = normalize(n + (t * b.x - bt * b.y) * 0.55 * near);
        let v = in.color.g;
        color = a.rgb * mix(vec3(0.78, 0.92, 0.75), vec3(1.25, 1.1, 0.85), v) * mix(0.62, 1.0, ao);
        pbr.material.perceptual_roughness = 0.62;
        pbr.material.reflectance = vec3(0.32);
        pbr.material.diffuse_transmission = 0.32;
        pbr.diffuse_occlusion = min(max(pbr.diffuse_occlusion, vec3(0.3)), vec3(ao));
        pbr.specular_occlusion *= ao;
        // 裏から光が当たった葉は黄色く透ける
        color *= vec3(1.0, 1.0, 0.92);
    }
    pbr.material.base_color = vec4(color, 1.0);
    pbr.material.metallic = 0.0;
    pbr.world_normal = normalize(in.world_normal);
    pbr.N = n;
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    // ごくまれに、真横を向いた葉で値が壊れる（NaN か無限大）。残像をならす処理が抱え込むと、
    // 葉が真っ黒なまま何秒も残るので、ここで見つけて近い暗さに置き換える
    if (any((bitcast<vec3<u32>>(out.color.rgb) & vec3(0x7f800000u)) == vec3(0x7f800000u))) {
        out.color = vec4(color * 0.12, 1.0);
    }
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
