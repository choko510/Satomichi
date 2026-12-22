// 地面と岩。地表（ハイトマップ）も坑内（ボクセル）もこの1つで描き、素材をそろえる。

import super::common::{hash21, hash31, vnoise2, vnoise3, fbm2, fbm3, cave_light};
import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings::{view, globals},
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::{
    io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    bindings as prepass_bindings,
};
@else
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct GroundParams {
    // 光の格子の始まりと、法線方向へのずらし
    vol_origin: vec4<f32>,
    vol_size: vec4<f32>,
    // 断層：位置、zの傾き、yの傾き、半分の幅（m）
    fault: vec4<f32>,
    // 地層：xの傾き、zの傾き、厚さ（m）、雨の強さ
    strata: vec4<f32>,
    // 工具の照準：位置と半径
    cursor: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> P: GroundParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var heights: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var cells: texture_2d<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var tex_a: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var tex_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var tex_b: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var warp: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var layer_table: texture_2d<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var light_vol: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var vol_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var holes: texture_2d<u32>;

const CELLS_PER_M = 4.0;

fn height_at(c: vec2<i32>) -> f32 {
    let m = vec2<i32>(textureDimensions(heights)) - 1;
    return textureLoad(heights, clamp(c, vec2(0), m), 0).r;
}

fn height_lerp(xz: vec2<f32>) -> f32 {
    let g = xz * CELLS_PER_M;
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    return mix(mix(height_at(i), height_at(i + vec2(1, 0)), f.x), mix(height_at(i + vec2(0, 1)), height_at(i + vec2(1, 1)), f.x), f.y);
}

// 3次Bスプラインで地表の法線を求める。マス目の折れ線が見えなくなる。
fn ground_normal(xz: vec2<f32>) -> vec3<f32> {
    let g = xz * CELLS_PER_M;
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    let f2 = f * f;
    let f3 = f2 * f;
    let wx = vec4((1.0 - f.x) * (1.0 - f.x) * (1.0 - f.x), 3.0 * f3.x - 6.0 * f2.x + 4.0, -3.0 * f3.x + 3.0 * f2.x + 3.0 * f.x + 1.0, f3.x) / 6.0;
    let wz = vec4((1.0 - f.y) * (1.0 - f.y) * (1.0 - f.y), 3.0 * f3.y - 6.0 * f2.y + 4.0, -3.0 * f3.y + 3.0 * f2.y + 3.0 * f.y + 1.0, f3.y) / 6.0;
    let dx = vec4(-0.5 * (1.0 - f.x) * (1.0 - f.x), 1.5 * f2.x - 2.0 * f.x, -1.5 * f2.x + f.x + 0.5, 0.5 * f2.x);
    let dz = vec4(-0.5 * (1.0 - f.y) * (1.0 - f.y), 1.5 * f2.y - 2.0 * f.y, -1.5 * f2.y + f.y + 0.5, 0.5 * f2.y);
    var sx = 0.0;
    var sz = 0.0;
    for (var j = 0; j < 4; j++) {
        let h = vec4(height_at(i + vec2(-1, j - 1)), height_at(i + vec2(0, j - 1)), height_at(i + vec2(1, j - 1)), height_at(i + vec2(2, j - 1)));
        sx += dot(h, dx) * wz[j];
        sz += dot(h, wx) * dz[j];
    }
    return normalize(vec3(-sx * CELLS_PER_M, 1.0, -sz * CELLS_PER_M));
}

@if(HEIGHTMAP)
@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
    let m = mesh_functions::get_world_from_local(vertex_in.instance_index);
    var p = (m * vec4(v.position.x, 0.0, v.position.z, 1.0)).xyz;
    let c = vec2<i32>(round(p.xz * CELLS_PER_M));
    // 端の余分な頂点は下へ折り、詳しさの違う区画の間をふさぐ
    p.y = height_at(c);
    // 坑口の区画は折らない。穴の縁に土の幕が垂れて見えるため
@if(!HOLED)
    p.y -= v.position.y * m[0][0] * 0.05;
    out.world_position = vec4(p, 1.0);
    out.position = position_world_to_clip(p);
    let s = i32(max(round(m[0][0] / 64.0 * CELLS_PER_M), 1.0));
    let e = f32(s) * 0.5;
    let n = normalize(vec3(height_at(c - vec2(s, 0)) - height_at(c + vec2(s, 0)), e, height_at(c - vec2(0, s)) - height_at(c + vec2(0, s))));
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = n;
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
    out.previous_world_position = out.world_position;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
    return out;
}

@if(!HEIGHTMAP)
@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
    let m = mesh_functions::get_world_from_local(vertex_in.instance_index);
    let p = (m * vec4(v.position, 1.0)).xyz;
    out.world_position = vec4(p, 1.0);
    out.position = position_world_to_clip(p);
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = v.normal;
@if(VERTEX_COLORS)
    out.color = v.color;
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
    out.previous_world_position = out.world_position;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
    return out;
}

fn cut_hole(xz: vec2<f32>) {
    let b = vec2<i32>(floor(xz / 8.0));
    if (textureLoad(holes, clamp(b, vec2(0), vec2<i32>(textureDimensions(holes)) - 1), 0).r != 0u) { discard; }
}

@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    var out: FragmentOutput;
@if(HOLED)
    cut_hole(in.world_position.xz);
@if(NORMAL_PREPASS)
    out.normal = vec4(normalize(in.world_normal) * 0.5 + 0.5, 1.0);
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
@if(HOLED)
    cut_hole(in.world_position.xz);
}

// ---- 素材 ----

struct Surface {
    color: vec3<f32>,
    height: f32,
    normal: vec3<f32>,
    rough: f32,
    ao: f32,
}

struct Tri {
    p: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    n: vec3<f32>,
    w: vec3<f32>,
    dist: f32,
}

struct Tap { a: vec4<f32>, b: vec4<f32> }

// 繰り返し模様を崩すため、場所ごとにずらした2枚をまぜる。
fn tap(layer: u32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, dist: f32) -> Tap {
    let k = vnoise2(uv * 0.31 + f32(layer) * 7.3) * 6.0;
    let i = floor(k);
    let f = smoothstep(0.25, 0.75, k - i);
    let o1 = vec2(hash21(vec2(i, 1.7)), hash21(vec2(i, 9.2)));
    let o2 = vec2(hash21(vec2(i + 1.0, 1.7)), hash21(vec2(i + 1.0, 9.2)));
    var t: Tap;
    if (f < 0.99) {
        t.a = textureSampleGrad(tex_a, tex_samp, uv + o1, layer, dx, dy);
        t.b = textureSampleGrad(tex_b, tex_samp, uv + o1, layer, dx, dy);
    }
    if (f > 0.01) {
        let a2 = textureSampleGrad(tex_a, tex_samp, uv + o2, layer, dx, dy);
        let b2 = textureSampleGrad(tex_b, tex_samp, uv + o2, layer, dx, dy);
        if (f >= 0.99) { t.a = a2; t.b = b2; } else {
            let s = smoothstep(-0.15, 0.15, f - 0.5 + (a2.a - t.a.a) * 0.4);
            t.a = mix(t.a, a2, s);
            t.b = mix(t.b, b2, s);
        }
    }
    return t;
}

fn sample_layer(layer: u32, t: Tri, scale: f32) -> Surface {
    var s: Surface;
    var a = vec4(0.0);
    var rao = vec2(0.0);
    var n = vec3(0.0);
    let k = 1.0 / scale;
    if (t.w.y > 0.01) {
        let q = tap(layer, t.p.xz * k, t.dx.xz * k, t.dy.xz * k, t.dist);
        a += q.a * t.w.y;
        rao += q.b.ba * t.w.y;
        let d = (q.b.rg * 2.0 - 1.0);
        n += vec3(d.x, 0.0, -d.y) * t.w.y;
    }
    if (t.w.x > 0.01) {
        let q = tap(layer, vec2(t.p.z, -t.p.y) * k, vec2(t.dx.z, -t.dx.y) * k, vec2(t.dy.z, -t.dy.y) * k, t.dist);
        a += q.a * t.w.x;
        rao += q.b.ba * t.w.x;
        let d = (q.b.rg * 2.0 - 1.0);
        n += vec3(0.0, d.y, d.x) * t.w.x;
    }
    if (t.w.z > 0.01) {
        let q = tap(layer, vec2(t.p.x, -t.p.y) * k, vec2(t.dx.x, -t.dx.y) * k, vec2(t.dy.x, -t.dy.y) * k, t.dist);
        a += q.a * t.w.z;
        rao += q.b.ba * t.w.z;
        let d = (q.b.rg * 2.0 - 1.0);
        n += vec3(d.x, d.y, 0.0) * t.w.z;
    }
    s.color = a.rgb;
    s.height = a.a;
    s.rough = rao.x;
    s.ao = rao.y;
    s.normal = n;
    return s;
}

fn blend(a: Surface, b: Surface, k: f32, sharp: f32) -> Surface {
    let t = saturate((k - 0.5 + (b.height - a.height) * 0.5 * (1.0 - abs(k * 2.0 - 1.0))) / sharp + 0.5);
    var s: Surface;
    s.color = mix(a.color, b.color, t);
    s.height = mix(a.height, b.height, t);
    s.normal = mix(a.normal, b.normal, t);
    s.rough = mix(a.rough, b.rough, t);
    s.ao = mix(a.ao, b.ao, t);
    return s;
}

fn warp_at(xz: vec2<f32>) -> f32 {
    let g = clamp(xz / 4.0, vec2(0.0), vec2(127.99));
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    let a = mix(textureLoad(warp, i, 0).r, textureLoad(warp, i + vec2(1, 0), 0).r, f.x);
    let b = mix(textureLoad(warp, i + vec2(0, 1), 0).r, textureLoad(warp, i + vec2(1, 1), 0).r, f.x);
    return mix(a, b, f.y);
}

// 地層。sim_core/src/geology.rs と同じ式なので、見た目と掘りやすさが一致する。
struct Strata { rock: u32, tone: f32, seam: f32 }
fn strata(p: vec3<f32>) -> Strata {
    let w = warp_at(p.xz);
    let rough = (vnoise3(p * 1.7) - 0.5) * 0.16 + (vnoise3(p * 6.0) - 0.5) * 0.05;
    let fx = P.fault.x + p.z * P.fault.y + p.y * P.fault.z + w * 0.5;
    let h = (p.y + p.x * P.strata.x + p.z * P.strata.y + w + rough) / P.strata.z;
    let l = floor(h);
    let id = i32(l) - i32(floor(l / 256.0)) * 256;
    var s: Strata;
    s.rock = textureLoad(layer_table, vec2(id, 0), 0).r;
    s.tone = hash21(vec2(f32(id), 3.0));
    let f = h - l;
    s.seam = smoothstep(0.09, 0.0, min(f, 1.0 - f));
    if (abs(p.x - fx) < P.fault.w + rough * 6.0) { s.rock = 3u; s.seam = 0.0; }
    return s;
}

fn rock_surface(t: Tri, fresh: f32) -> Surface {
    let st = strata(t.p);
    var s = sample_layer(st.rock, t, select(2.6, 1.6, st.rock == 3u));
    var tint = vec3(1.0);
    switch (st.rock) {
        case 0u: { tint = vec3(0.62, 0.64, 0.66); }
        case 1u: { tint = vec3(0.98, 0.86, 0.72); }
        case 2u: { tint = vec3(1.25, 1.22, 1.2); s.rough = max(s.rough, 0.55); }
        default: { tint = vec3(0.92, 0.74, 0.58); }
    }
    s.color *= tint * mix(0.78, 1.16, st.tone);
    s.color *= 1.0 - st.seam * 0.45;
    s.ao *= 1.0 - st.seam * 0.3;
    // 掘りたての面は明るく、古い面は苔と汚れで暗い
    let old = 1.0 - fresh;
    let stain = fbm3(t.p * vec3(0.9, 0.35, 0.9));
    s.color *= mix(1.0, mix(0.5, 0.95, stain), old);
    let moss = old * smoothstep(0.45, 0.75, fbm3(t.p * 0.7 + 40.0) + t.n.y * 0.35);
    s.color = mix(s.color, vec3(0.05, 0.075, 0.022) * (0.6 + s.height), moss * 0.75);
    return s;
}

fn kind_surface(kind: u32, t: Tri, fresh: f32) -> Surface {
    var s: Surface;
    switch (kind) {
        case 0u: {
            s = sample_layer(4u, t, 2.4);
            let k = fbm2(t.p.xz * 0.23);
            var g = sample_layer(13u, t, 3.1);
            g.color *= vec3(0.3, 0.38, 0.22);
            s = blend(s, g, smoothstep(0.42, 0.62, k), 0.3);
            s.color *= vec3(0.82, 0.8, 0.68);
        }
        case 1u: {
            s = sample_layer(5u, t, 2.2);
            let k = fbm2(t.p.xz * 0.06 + 9.0);
            s.color *= mix(vec3(0.27, 0.4, 0.22), vec3(0.42, 0.48, 0.3), k) * mix(0.7, 1.1, fbm2(t.p.xz * 0.7));
            var g = sample_layer(13u, t, 2.7);
            g.color *= vec3(0.34, 0.42, 0.26);
            s = blend(s, g, smoothstep(0.55, 0.75, fbm2(t.p.xz * 0.17 + 3.0)) * 0.55, 0.4);
        }
        case 2u: { s = sample_layer(6u, t, 2.2); s.color *= vec3(1.25, 1.06, 0.86); }
        case 3u: {
            s = sample_layer(7u, t, 1.7);
            let k = fbm3(t.p * 0.8);
            s.color *= mix(vec3(0.72, 0.68, 0.62), vec3(0.95, 0.88, 0.78), k);
        }
        case 4u: { s = sample_layer(8u, t, 1.8); s.color *= vec3(0.52, 0.5, 0.46); }
        case 5u: { s = sample_layer(9u, t, 2.4); }
        case 6u: { s = sample_layer(10u, t, 2.2); s.color *= 0.9; }
        case 7u: { s = sample_layer(11u, t, 3.0); s.color *= vec3(0.55, 0.55, 0.57); s.normal *= 0.6; }
        default: { s = rock_surface(t, fresh); }
    }
    return s;
}

fn shotcrete(t: Tri) -> Surface {
    var s = sample_layer(12u, t, 1.9);
    // 素材の黄みを抜いて、固まったばかりのセメントの灰色に寄せる
    s.color = mix(s.color, vec3(dot(s.color, vec3(0.2126, 0.7152, 0.0722))) * vec3(1.0, 0.99, 0.95), 0.8);
    s.color *= mix(vec3(0.5, 0.51, 0.5), vec3(0.72, 0.72, 0.7), fbm3(t.p * 1.3));
    s.normal *= 1.5;
    return s;
}

@if(!PREPASS_PIPELINE && !MACRO)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(HOLED)
    cut_hole(in.world_position.xz);
    let p = in.world_position.xyz;
    var t: Tri;
    t.p = p;
    t.dx = dpdx(p);
    t.dy = dpdy(p);
    t.dist = distance(p, view.world_position.xyz);

    var geo = normalize(in.world_normal);
    var is_top = 1.0;
@if(!HEIGHTMAP) {
    is_top = smoothstep(0.35, 0.65, in.color.a);
}
    if (is_top > 0.5) {
        let g = ground_normal(p.xz);
        geo = normalize(mix(geo, g, smoothstep(0.5, 0.9, is_top)));
    }
    t.n = geo;
    var w = pow(abs(geo), vec3(5.0));
    t.w = w / (w.x + w.y + w.z);

    var s: Surface;
    var moisture = 0.3;
    var fresh = 1.0;
    var firm = 0.0;
    if (is_top > 0.5) {
        // 4つのマスのうち重みの大きい2種類をまぜる
        let g = p.xz * CELLS_PER_M + (vec2(vnoise2(p.xz * 5.0), vnoise2(p.xz * 5.0 + 31.0)) - 0.5) * 0.9;
        let i = vec2<i32>(floor(g));
        let f = g - floor(g);
        let m = vec2<i32>(textureDimensions(cells)) - 1;
        var ws = array<f32, 4>((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y);
        var ks = array<u32, 4>();
        moisture = 0.0;
        fresh = 0.0;
        for (var k = 0; k < 4; k++) {
            let c = textureLoad(cells, clamp(i + vec2(k & 1, k >> 1), vec2(0), m), 0);
            ks[k] = c.r;
            moisture += f32(c.g) / 255.0 * ws[k];
            firm += f32(c.b) / 255.0 * ws[k];
            fresh += f32(c.a) / 255.0 * ws[k];
        }
        for (var a = 0; a < 3; a++) {
            for (var b = a + 1; b < 4; b++) {
                if (ks[a] == ks[b]) { ws[a] += ws[b]; ws[b] = 0.0; }
            }
        }
        var k0 = 0;
        for (var k = 1; k < 4; k++) { if (ws[k] > ws[k0]) { k0 = k; } }
        var k1 = select(0, 1, k0 == 0);
        for (var k = 0; k < 4; k++) { if (k != k0 && ws[k] > ws[k1]) { k1 = k; } }
        s = kind_surface(ks[k0], t, fresh);
        if (ws[k1] > 0.02) {
            let o = kind_surface(ks[k1], t, fresh);
            s = blend(s, o, ws[k1] / (ws[k0] + ws[k1]), 0.35);
        }
        // 踏み固めた土は平らで、わずかに明るい
        let track = firm * f32(ks[k0] >= 2u && ks[k0] <= 5u);
        s.normal *= 1.0 - track * 0.55;
        s.color *= 1.0 + track * 0.12;
    } else {
        s = rock_surface(t, 1.0);
@if(!HEIGHTMAP) {
        // 刃の跡。切った方向の細い溝を重ねる
        let q = dot(p, vec3(0.31, 1.0, 0.17)) * 9.0 + vnoise3(p * 2.1) * 2.4;
        let groove = sin(q * 6.283) * 0.5 + 0.5;
        let near = 1.0 - smoothstep(12.0, 30.0, t.dist);
        s.normal += normalize(vec3(0.31, 1.0, 0.17)) * cos(q * 6.283) * 0.09 * near * (1.0 - in.color.r);
        s.color *= mix(1.0, 0.95 + groove * 0.07, near);
        if (in.color.g > 0.02) {
            var r = sample_layer(7u, t, 1.7);
            r.color *= vec3(0.8, 0.7, 0.6);
            s = blend(s, r, in.color.g, 0.3);
        }
        if (in.color.r > 0.02) { s = blend(s, shotcrete(t), in.color.r, 0.35); }
        if (in.color.b > 0.02) {
            var r = sample_layer(11u, t, 3.0);
            r.color *= vec3(0.55, 0.55, 0.57);
            s = blend(s, r, in.color.b, 0.3);
        }
        // 湧水の筋
        let seep = smoothstep(0.6, 0.82, fbm3(vec3(p.x * 0.35, p.y * 0.05, p.z * 0.35))) * (1.0 - in.color.b);
        moisture = 0.25 + seep * 0.75;
}
    }

    // 細かな凹凸を遠くで消し、ちらつきを防ぐ
    let detail = 1.0 - smoothstep(60.0, 220.0, t.dist) * 0.7;
    let n = normalize(geo + (s.normal - geo * dot(s.normal, geo)) * 1.15 * detail);

    let wet = saturate(smoothstep(0.55, 1.0, moisture) + P.strata.w * 0.8);
    let porous = saturate(s.rough * 1.3 - 0.3);
    s.color *= mix(1.0, mix(0.75, 0.38, porous), wet);
    s.rough = mix(s.rough, 0.22 + s.rough * 0.25, wet);
    // 広い範囲の色むら
    s.color *= mix(0.82, 1.15, fbm2(p.xz * 0.035));

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = vec4(s.color, 1.0);
    pbr.material.perceptual_roughness = clamp(s.rough, 0.12, 1.0);
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3(mix(0.4, 0.5, wet));
    pbr.world_normal = geo;
    pbr.N = n;
    // 格子の外では、地表からの深さで空の見え方を見積もる
    let outside = select(1.0 - smoothstep(0.3, 4.0, height_lerp(p.xz) - p.y), 1.0, is_top > 0.5);
    let light = cave_light(light_vol, vol_samp, p, geo, P.vol_origin, P.vol_size, outside);
    let ao = min(s.ao, mix(0.55, 1.0, s.height));
    // 坑内では向きのある空の光をやめ、坑口から回り込む光（無彩色）に置き換える
    let cave = 1.0 - smoothstep(0.8, 0.98, light.a);
    pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(ao)) * (1.0 - cave);
    pbr.specular_occlusion *= light.a * ao * (1.0 - cave * 0.8);
    let sky_in = vec3(0.86, 0.95, 1.06) * light.a * P.vol_size.w * cave;
    pbr.material.emissive = vec4((light.rgb + sky_in) * s.color * ao * 0.3183 * view.exposure, 0.0);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    // 照準の輪
    let cd = abs(distance(p, P.cursor.xyz) - P.cursor.w);
    if (P.cursor.w > 0.0) {
        out.color = vec4(out.color.rgb + vec3(1.0, 0.72, 0.3) * smoothstep(0.045, 0.015, cd) * 0.5, out.color.a);
    }
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}

// 遠くの山。梢の丸みを高さの模様で作り、森と田畑を描き分ける。
fn canopy(p: vec2<f32>) -> vec2<f32> {
    // x = 梢の高さ（0〜1）、y = 木ごとの色の違い
    let g = p / 4.6;
    let i = floor(g);
    var best = 0.0;
    var tone = 0.0;
    for (var z = -1; z <= 1; z++) {
        for (var x = -1; x <= 1; x++) {
            let c = i + vec2(f32(x), f32(z));
            let o = vec2(hash21(c), hash21(c + 71.3));
            let r = 0.55 + hash21(c + 13.7) * 0.4;
            let d = length(g - c - o) / r;
            let h = (1.0 - d * d) * (0.6 + 0.4 * hash21(c + 37.1));
            if (h > best) { best = h; tone = hash21(c + 5.5); }
        }
    }
    return vec2(best, tone);
}

@if(!PREPASS_PIPELINE && MACRO)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let p = in.world_position.xyz;
    let dist = distance(p, view.world_position.xyz);
    let geo = normalize(in.world_normal);
    // 木が1本ずつ立っている範囲では、地面は林床の色だけにする
    let floor_k = in.color.g;
    let near = (1.0 - smoothstep(700.0, 1800.0, dist)) * (1.0 - floor_k);
    let c = canopy(p.xz);
    let e = 0.6;
    let gx = canopy(p.xz + vec2(e, 0.0)).x - c.x;
    let gz = canopy(p.xz + vec2(0.0, e)).x - c.x;
    let bump = vec3(-gx, 0.0, -gz) / e * 3.2 * near;
    let big = fbm2(p.xz * 0.011);
    let broad = smoothstep(0.5, 0.62, fbm2(p.xz * 0.006 + 50.0));
    let cedar = mix(vec3(0.012, 0.028, 0.012), vec3(0.022, 0.042, 0.016), c.y);
    let leaf = mix(vec3(0.045, 0.075, 0.018), vec3(0.09, 0.1, 0.026), c.y);
    var forest = mix(cedar, leaf, broad) * mix(0.75, 1.25, big);
    forest *= mix(1.0, mix(0.25, 1.25, c.x), near);
    forest = mix(forest, vec3(0.028, 0.032, 0.014) * mix(0.6, 1.4, fbm2(p.xz * 0.4)), floor_k);
    // 田畑：四角い区切り
    let f = p.xz / vec2(34.0, 22.0);
    let id = floor(f);
    let q = abs(fract(f) - 0.5);
    let ridge = smoothstep(0.455, 0.485, max(q.x, q.y));
    var field = mix(vec3(0.1, 0.13, 0.03), vec3(0.2, 0.18, 0.06), hash21(id));
    field = mix(field, vec3(0.07, 0.075, 0.035), ridge) * mix(0.8, 1.15, fbm2(p.xz * 0.2));
    let k = smoothstep(0.35, 0.65, in.color.r + (big - 0.5) * 0.5);

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = vec4(mix(field, forest, k), 1.0);
    pbr.material.perceptual_roughness = 0.95;
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3(0.25);
    pbr.world_normal = geo;
    pbr.N = normalize(geo + bump * k);
    pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(mix(1.0, mix(0.35, 1.0, c.x), k * near)));
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
