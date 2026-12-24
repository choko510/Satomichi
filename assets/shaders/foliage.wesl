// 木と下草。下草は地形の高さと土の種類を直接読むので、掘られたり踏まれたりすると自分で消える。

import super::common::{hash21, vnoise2, fbm2};
import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions,
    mesh_view_bindings::view,
    mesh_view_types,
};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::{io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex}, bindings as prepass_bindings};
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings as view_bindings,
    mesh_view_bindings::globals,
    pbr_lighting as lighting,
    clustered_forward as clustering,
    shadows,
};
@if(!PREPASS_PIPELINE)
import bevy_pbr::atmosphere::functions::{calculate_visible_sun_ratio, clamp_to_surface};
@if(!PREPASS_PIPELINE)
import bevy_render::maths::{PI, quat_rotate};
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wind: vec4<f32>;  // xy = 向き、z = 強さ、w = 草を敷く範囲（m）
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
    if (amount == 0.0) { return vec3(0.0); }
    let gust = vnoise2(p.xz * 0.035 - wind.xy * t * 0.35) * 0.8 + vnoise2(p.xz * 0.15 - wind.xy * t * 0.9) * 0.35;
    let s = sin(t * (1.6 + phase * 1.4) + phase * 6.28 + p.x * 0.4) * 0.35 + sin(t * 4.3 + phase * 17.0 + p.z) * 0.12;
    let a = amount * wind.z;
    return vec3(wind.x, 0.0, wind.y) * (gust - 0.25 + s * 0.4) * a + vec3(0.0, s * 0.18 * a, 0.0);
}

// 草の段（近いほど細かい）ごとに、株が現れて消える距離。どの段でも、同じ株は同じ所に同じ高さで立つ。
// 伸び縮みはさせない（近づくと、草がひょっこり出たり引っ込んだりして見える）。網目を通して、その場で現れて消える。
// last は、次の段にはない株。広い範囲で、1株ずつ消えていく。敷く範囲は `foliage.rs` の RINGS と合わせる
fn reach(ring: u32, last: bool, d: f32, r: f32) -> f32 {
    // 遠い段の株がすっかり現れてから、近い段の株が消える
    var a = vec4(-2.0, -1.0, 11.8, 14.0);
    if (ring == 1u) { a = vec4(8.8, 11.6, 28.6, 34.0); }
    if (ring == 2u) { a = vec4(21.0, 28.0, 65.0, 78.0); }
    if (ring == 3u) { a = vec4(48.0, 64.0, 100.0, wind.w - 3.0); }
    if (last) { a.z = vec4(4.5, 15.0, 38.0, wind.w * 0.55)[ring]; }
    let s = (a.yw - a.xz) * 0.35;
    let e = mix(a.xz, a.yw - s, r);
    return saturate((d - e.x) / s.x) * (1.0 - saturate((d - e.y) / s.y));
}

// 1本ずつの立体と、板の絵が入れ替わる距離（m）。foliage.rs と合わせる
const MID = 92.0;
// 遠くの木の絵か（23 と 24 は草むらとすすき）。1枚に、横4方向 × 見下ろす角度4段（26度ずつ）の16枚が並ぶ
fn far_tree(code: u32) -> bool { return (code >= 5u && code <= 7u) || (code >= 15u && code <= 24u); }

// 遠くの木の板。いつも目のほうを向く。c は木の中ほど、right と up は板の横と縦、out は目の向き（見下ろす角度は78度まで）
struct Board { right: vec3<f32>, up: vec3<f32>, out: vec3<f32>, tilt: f32 }
fn board(c: vec3<f32>) -> Board {
    let d = normalize(view.world_position.xyz - c);
    let h = normalize(vec3(d.x, 0.0, d.z) + vec3(0.0, 0.0, 1e-6));
    var b: Board;
    b.tilt = clamp(asin(clamp(d.y, -1.0, 1.0)), 0.0, 1.3614);
    b.right = vec3(h.z, 0.0, -h.x);
    b.up = vec3(0.0, cos(b.tilt), 0.0) - h * sin(b.tilt);
    b.out = vec3(0.0, sin(b.tilt), 0.0) + h * cos(b.tilt);
    return b;
}

// 画素とコマごとに変わる、0〜1の乱れ
fn grain(xy: vec2<f32>) -> f32 {
    let g = xy + 5.588238 * f32(globals.frame_count % 64u);
    return fract(52.9829189 * fract(dot(g, vec2(0.06711056, 0.00583715))));
}

// 板の上の位置から、16枚のうちのどれのどこを読むか。隣の向きの絵とは、境目の近くだけで画素ごとに混ぜる
fn picture_uv(uv: vec2<f32>, side: f32, row: f32, xy: vec2<f32>) -> vec2<f32> {
    const PAD = 10.0 / 256.0;
    let n = 0.5 + (grain(xy) - 0.5) * 0.3;
    let tile = vec2(f32(u32(side + n) & 3u), f32(min(u32(row + n), 3u)));
    return (tile + PAD + clamp(vec2(uv.x, 1.0 - uv.y), vec2(0.0), vec2(1.0)) * (1.0 - 2.0 * PAD)) * 0.25;
}
fn picture_lod(uv: vec2<f32>) -> f32 {
    let g = max(length(dpdx(uv)), length(dpdy(uv))) * 236.0;
    return clamp(log2(g + 1e-6) - 1.0, 0.0, 4.0);
}
// 遠くの木の葉むらの細かさ。縮めた絵では葉がならされて、粘土のような塊に見えるので、画面の2〜4画素の大きさの明暗を木に固定して足す。
// 大きさは距離に合わせて2倍ずつ変え、間はなめらかにつなぐ
fn leafy(uv: vec2<f32>, seed: f32) -> f32 {
    let px = max(length(dpdx(uv)), length(dpdy(uv))) + 1e-6;
    let l = max(log2(0.38 / px), 0.0);
    let k = exp2(floor(l));
    let a = vnoise2(uv * k + seed * 91.0);
    let b = vnoise2(uv * k * 2.0 + seed * 91.0);
    return mix(a, b, fract(l));
}

// 木ごとの葉の色。広葉樹は深緑から黄緑まで大きくちがい、花や若葉で明るい木が混じる
fn hue(code: u32, v: f32) -> vec3<f32> {
    if (code == 23u) { return mix(vec3(1.35, 1.2, 0.95), vec3(2.5, 1.75, 1.15), v); }
    if (code == 24u) { return mix(vec3(0.95, 1.0, 0.8), vec3(1.5, 1.3, 0.9), v); }
    if (code == 12u || code == 20u) { return mix(vec3(0.78, 0.86, 0.6), vec3(1.2, 1.05, 0.62), v); }
    // 松の針葉は、杉より黄みがある
    if (code == 11u || code == 19u) { return mix(vec3(0.62, 0.72, 0.5), vec3(1.0, 0.94, 0.62), v); }
    let conifer = code <= 1u || code == 11u || code == 5u || code == 6u || code == 15u || code == 16u || code == 19u;
    if (conifer) { return mix(vec3(0.44, 0.58, 0.46), vec3(0.86, 0.86, 0.58), v); }
    let broad = code == 2u || code == 3u || code == 4u || code == 10u || (code >= 15u && code <= 24u) || code == 7u;
    if (!broad) { return mix(vec3(0.7, 0.88, 0.78), vec3(1.32, 1.12, 0.78), v); }
    return mix(vec3(0.72, 0.88, 0.56), vec3(1.75, 1.46, 0.72), v) * mix(vec3(1.0), vec3(1.5, 1.32, 0.8), smoothstep(0.8, 0.95, fract(v * 13.7)));
}

struct Placed { p: vec3<f32>, n: vec3<f32>, tint: f32, dry: f32, show: f32, grow: f32 }

fn place(pos: vec3<f32>, nor: vec3<f32>, uv1: vec2<f32>, color: vec4<f32>, plume: bool, instance: u32) -> Placed {
    let m = mesh_functions::get_world_from_local(instance);
    let code = u32(uv1.x + 0.5);
    let kind = (code >> 5u) & 7u;
    var o: Placed;
    o.p = (m * vec4(pos, 1.0)).xyz;
    o.n = normalize((m * vec4(nor, 0.0)).xyz);
    o.tint = saturate(hash21(m[3].xz * 1.37) + (color.b - 0.5) * 0.2);
    o.show = 1.0;
    // 事前ベイク済みの下草（bit 11 = 2048）：cells/heights/fbm2 の計算を完全に省き、距離フェードだけを行う
    if ((code & 2048u) != 0u) {
        let pack = u32(uv1.y + 0.5);
        o.tint = f32((pack >> 16u) & 255u) / 255.0;
        o.dry = f32((pack >> 8u) & 255u) / 255.0;
        let r_fade = f32(pack & 255u) / 255.0;
        let ring = (code >> 8u) & 3u;
        var base = o.p;
        if (!far_tree(code & 31u)) {
            let side = vec4(8.0, 8.0, 16.0, 32.0)[ring];
            let bpack = u32(color.a + 0.5);
            let rx = f32((bpack >> 8u) & 255u) * (side / 255.0);
            let rz = f32(bpack & 255u) * (side / 255.0);
            let ry = f32((bpack >> 16u) & 255u) * 2.0;
            base = vec3(m[3].x + rx, ry, m[3].z + rz);
        }
        o.show = reach(ring, (code & 1024u) != 0u, distance(view.lod_view_world_position, base), r_fade);
        o.grow = 1.0;
        return o;
    }
    if (kind == 0u) { return o; }
    // 下草：株の根元が立つマスを調べ、生えない場所なら点につぶす
    let q = u32(uv1.y + 0.5);
    let local = vec3(f32(q >> 8u) / 64.0, 0.0, f32(q & 255u) / 64.0);
    let root = (m * vec4(local, 1.0)).xz;
    let c = vec2<i32>(floor(root * 4.0 + 0.5));
    let dim = vec2<i32>(textureDimensions(cells));
    let cell = textureLoad(cells, clamp(c, vec2(0), dim - 1), 0);
    // 見えない株は、ここで1点につぶして終える。生え方のむらの計算は重い
    let base = vec3(root.x, height_lerp(root), root.y);
    o.show = reach((code >> 8u) & 3u, code >= 1024u, distance(view.lod_view_world_position, base), hash21(root * 5.3));
    let wall = cell.r == 8u || cell.r == 9u;
    let here = (wall && (kind == 1u || kind == 6u || kind == 7u)) || (cell.r == 1u && (kind == 1u || kind == 5u || kind == 6u))
        || (cell.r == 0u && (kind == 2u || kind == 3u || kind == 6u || kind == 7u)) || (cell.r == 5u && kind == 4u);
    if (o.show <= 0.0 || !here) {
        o.p = base;
        return o;
    }
    let r = hash21(root * 3.1);
    let big = fbm2(root * 0.11);
    var grow = 0.0;
    if (kind == 1u) { grow = f32(cell.r == 1u) * mix(0.55, 1.15, big) * mix(0.75, 1.2, r); }
    if (kind == 2u) { grow = f32(cell.r == 0u) * smoothstep(0.50, 0.58, big + (r - 0.5) * 0.25) * mix(0.75, 1.2, r); }
    if (kind == 3u) { grow = f32(cell.r == 0u) * smoothstep(0.47, 0.41, big + (r - 0.5) * 0.2) * mix(0.7, 1.25, r); }
    if (kind == 4u) { grow = f32(cell.r == 5u) * mix(0.9, 1.1, r); }
    if (kind == 5u) { grow = f32(cell.r == 1u) * step(0.63, fbm2(root * 0.075 + 40.0) + (r - 0.5) * 0.2) * mix(0.75, 1.2, fract(r * 7.0)); }
    // 穂の出た株は、いくつかに1つ
    if (kind == 5u && plume && fract(r * 23.0) > 0.16) { grow = 0.0; }
    if (kind == 6u) { grow = f32(cell.r <= 1u) * step(select(0.62, 0.735, cell.r == 1u), fbm2(root * 0.21 + 80.0) + (r - 0.5) * 0.24) * mix(0.7, 1.25, fract(r * 7.0)); }
    if (kind == 7u) { grow = f32(cell.r == 0u) * step(r, 0.42) * mix(0.6, 1.5, r * 2.0); }
    // 岩や吹き付けの斜面：割れ目や継ぎ目にたまった土から、まばらに生える
    // 坑口の上のように、ほとんど垂直な所には生えない
    if (wall && (kind == 1u || kind == 6u || kind == 7u)) {
        let rise = max(abs(textureLoad(heights, clamp(c + vec2(1, 0), vec2(0), dim - 1), 0).r - textureLoad(heights, clamp(c - vec2(1, 0), vec2(0), dim - 1), 0).r),
            abs(textureLoad(heights, clamp(c + vec2(0, 1), vec2(0), dim - 1), 0).r - textureLoad(heights, clamp(c - vec2(0, 1), vec2(0), dim - 1), 0).r));
        let need = select(0.6, 0.7, cell.r == 9u) + 0.05 * f32(kind != 1u);
        if (rise < 2.3) { grow = step(need, fbm2(root * 0.55 + 70.0) * 0.75 + fract(r * 11.0) * 0.36) * mix(0.55, 1.25, fract(r * 5.0)); }
    }
    // 新しい土と踏み固めた土には生えない
    if (cell.r != 9u) { grow *= 1.0 - smoothstep(0.25, 0.5, max(f32(cell.a), f32(cell.b)) / 255.0); }
    if (any(c < vec2(1)) || any(c >= dim - 1)) { grow = 0.0; }
    o.grow = grow;
    if (grow <= 0.0) {
        o.p = base;
        return o;
    }
    let off = vec3(o.p.x - root.x, pos.y, o.p.z - root.y) * grow;
    o.p = base + off;
    // 斜面に沿って根元をずらす
    let dip = height_lerp(o.p.xz) - base.y;
    o.p.y += dip * saturate(1.0 - pos.y * 2.0) * step(0.01, grow);
    // 株の端が、溝や崖の下まで落ちる葉は描かない（用水路の水の中から草が生えて見える）
    if (dip < -0.4) { o.show = 0.0; }
    o.tint = saturate(big + (r - 0.5) * 0.5);
    // 枯れた株が混じる。すすきは穂の色があるので、葉だけ少し
    if (kind == 1u) { o.dry = smoothstep(0.62, 1.05, hash21(root * 7.7) * 0.75 + fbm2(root * 0.3 + 5.0) * 0.5); }
    return o;
}

// 頂点の出力。中身と番号は Bevy の VertexOutput と同じで、位置に @invariant を付けたところだけが違う。
// 付けないと、深さを先に描く段と色を塗る段で位置がわずかにずれる。真横を向いた葉の板は深さの傾きが急なので、
// 深さの比較に落ちて何も塗られず、背景の黒が筋になって見えてしまう
@if(PREPASS_PIPELINE)
struct Vary {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) uv_b: vec2<f32>,
    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    @location(2) world_normal: vec3<f32>,
    @location(4) world_position: vec4<f32>,
    @if(MOTION_VECTOR_PREPASS)
    @location(5) previous_world_position: vec4<f32>,
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    @location(6) unclipped_depth: f32,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(7) @interpolate(flat) instance_index: u32,
    @location(8) color: vec4<f32>,
    @if(VISIBILITY_RANGE_DITHER)
    @location(9) @interpolate(flat) visibility_range_dither: i32,
}
@if(!PREPASS_PIPELINE)
struct Vary {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) uv_b: vec2<f32>,
    @location(5) color: vec4<f32>,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(6) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(7) @interpolate(flat) visibility_range_dither: i32,
}

@vertex
fn vertex(vertex_in: Vertex) -> Vary {
    var out: Vary;
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
@if(PREPASS_PIPELINE && !NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    let nor = vec3(0.0, 1.0, 0.0);
@else
    let nor = v.normal;
    var q = place(v.position, nor, v.uv_b, v.color, v.uv.x > 0.49, vertex_in.instance_index);
    var color = v.color;
    let raw_code = u32(v.uv_b.x + 0.5);
    let baked = (raw_code & 2048u) != 0u;
    let code = raw_code & 31u;
    let tree = far_tree(code);
    // 距離範囲外の事前ベイク下草は1株の全頂点で同時にクリップ外へ送り、ラスタライズを完全に省く
    if (baked && !tree && q.show <= 0.0) {
        out.position = vec4(0.0, 0.0, 2.0, 1.0);
        return out;
    }
    if (tree) {
        // color は幅、高さ、木の向き。点はどれも木の根元にあるので、目を向いた板に広げる。草むらは、生え方に合わせて大きさを変える
        let grass = code >= 23u;
        var root = select(v.position, q.p, grass);
        var size = color.rg * select(1.0, q.grow, grass);
        if (code == 23u && !baked) {
            // 草むらは、同じ並びのくり返しが見えないよう、世界の位置でずらす。よく茂る所とまばらな所を作り、壁には出さない
            let w = root.xz;
            let r = vec3(hash21(w * 5.7), hash21(w * 9.1 + 3.0), hash21(w * 2.3 + 8.0));
            let thick = smoothstep(0.32, 0.66, fbm2(w * 0.09 + 60.0));
            size *= step(r.z, 0.3 + 0.7 * thick) * mix(0.45, 1.25, r.x * r.x) * vec2(1.0, mix(0.7, 1.5, thick));
            let at = w + (r.xy - 0.5) * 3.2;
            let c = vec2<i32>(floor(at * 4.0 + 0.5));
            let cell = textureLoad(cells, clamp(c, vec2(0), vec2<i32>(textureDimensions(cells)) - 1), 0);
            if (cell.r != 1u || max(cell.a, cell.b) > 90u) { size = vec2(0.0); }
            root = vec3(at.x, height_lerp(at), at.y);
        }
        let c = root + vec3(0.0, size.y * 0.5, 0.0);
        let b = board(c);
        let d = view.world_position.xyz - c;
        q.p = c + b.right * (v.uv.x - 0.5) * size.x + b.up * (v.uv.y - 0.5) * (size.y * cos(b.tilt) + size.x * sin(b.tilt));
        q.n = c;
        // 近くでは立体と入れ替わる
        if (grass) { q.dry = q.show; } else {
            q.tint = hash21(root.xz * 1.37);
            q.dry = saturate((distance(root, view.lod_view_world_position) - (MID - 9.0)) / 8.0);
        }
        if (q.dry <= 0.0) { q.p = c; }
        out.uv_b.y = fract((atan2(d.x, d.z) - color.b) / 6.2831853) * 4.0;
        color = vec4(degrees(b.tilt) / 26.0, 0.0, color.r, 0.0);
    }
    // 影だけは風で揺らさない。影の画像は粗いので、揺らすと地面に黒いもやが這って見える
@if(PREPASS_PIPELINE && !MOTION_VECTOR_PREPASS)
    let p = q.p;
@else
    let p = q.p + sway(q.p, color.g, color.b, globals.time);
    out.world_position = vec4(p, 1.0);
    out.position = position_world_to_clip(p);
    out.uv = v.uv;
    out.uv_b.x = f32(code);
    out.color = vec4(color.r, q.tint, select(q.show, color.b, tree), q.dry);
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = q.n;
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
    out.previous_world_position = vec4(q.p + sway(q.p, color.g, color.b, globals.time - globals.delta_time), 1.0);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(vertex_in.instance_index, mesh_functions::get_world_from_local(vertex_in.instance_index)[3]);
    return out;
}

// 頂点から来た絵の番号。+0.5 で切り捨てると、GPU のドライバーが切り捨てを省いて「6.5番」のまま絵を読み、
// 画素ごとに 6番と7番がランダムに混ざる（遠くの木がレースのように透けてちらつく）。0.25 ならどちらの扱いでも同じ番号になる
fn picture(layer: f32) -> u32 { return u32(layer + 0.25); }

fn cut(in: VertexOutput) -> vec4<f32> {
    let code = picture(in.uv_b.x);
    if (code >= 28u) { return vec4(1.0); }
    if (far_tree(code)) {
        let c = textureSampleLevel(leaf_a, leaf_samp, picture_uv(in.uv, in.uv_b.y, in.color.r, in.position.xy), code, picture_lod(in.uv));
    @if(PREPASS_PIPELINE || !DEPTH_PREPASS) {
        if (c.a < 0.5 || grain(in.position.yx) > in.color.a) { discard; }
    }
        return c;
    }
    // 低い解像度で描いて拡大するので、その分だけ細かい絵を読む
    var c = textureSampleBias(leaf_a, leaf_samp, in.uv, code, view.mip_bias);
@if(!PREPASS_PIPELINE || MOTION_VECTOR_PREPASS) {
    // 木の葉の板を真横から見ると、葉が引き伸ばされた筋になる。その向きの板は、葉をやせさせて消す。
    // 影を描くときの目は太陽なので、そちらでは消さない
    if (code <= 4u || (code >= 10u && code <= 12u)) {
        let flat_ = normalize(cross(dpdx(in.world_position.xyz), dpdy(in.world_position.xyz)) + vec3(0.0, 1e-9, 0.0));
        c.a *= smoothstep(0.04, 0.24, abs(dot(flat_, normalize(view.world_position.xyz - in.world_position.xyz))));
    }
}
    // すすきの穂は、小さく縮めた絵では1枚の板につぶれる。根元から広がる筋に沿って、間を抜く
    if (code == 14u && in.uv.x > 0.49 && in.uv.y < 0.44) {
        let q = in.uv - vec2(0.75, 0.46);
        let s = vnoise2(vec2(atan2(q.x, -q.y) * 9.0 + 40.0, length(q) * 16.0 + in.color.g * 30.0));
        c.a *= mix(1.0, smoothstep(0.3, 0.5, s), smoothstep(6.0, 14.0, distance(in.world_position.xyz, view.world_position.xyz)));
    }
    // 色を塗る段では、抜く画素は深さの比較で先に落ちている
    @if(PREPASS_PIPELINE || !DEPTH_PREPASS) {
    if (c.a < 0.5 || grain(in.position.xy) > in.color.b) { discard; }
    }
    return c;
}

@if(PREPASS_PIPELINE)
fn dither_range(in: VertexOutput) {
@if(VISIBILITY_RANGE_DITHER) {
    var p = in.position;
    // 近景と遠景が入れ替わる網目を、コマごとに1つずつずらす。残像をならす処理が混ぜて、なめらかな入れ替わりになる。
    // 影の画像では混ざらないので、ずらさない
@if(MOTION_VECTOR_PREPASS) {
    let k = globals.frame_count * 7u;
    p += vec4(f32(k & 3u), f32((k >> 2u) & 3u), 0.0, 0.0);
}
    pbr_functions::visibility_range_dither(p, in.visibility_range_dither);
}
}

@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    dither_range(in);
    let c = cut(in);
@if(NORMAL_PREPASS) {
    // 裏向きのまま渡すと、SSAO が「完全に隠れた面」とみなして真っ黒になる
    let v = view.world_position.xyz - in.world_position.xyz;
    var n = normalize(in.world_normal);
    if (far_tree(picture(in.uv_b.x))) { n = normalize(normalize(v) + vec3(0.0, 0.6, 0.0)); }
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
    let c = cut(in);
}

// 空から届く光。汎用の計算と同じ画像を、同じ向きの決まりで読む
@if(!PREPASS_PIPELINE)
fn sky_light(n: vec3<f32>) -> vec3<f32> {
    var d = quat_rotate(view_bindings::light_probes.view_rotation, n);
    d.z = -d.z;
    let i = view_bindings::light_probes.view_cubemap_index;
    if (i < 0) { return vec3(0.0); }
@if(MULTIPLE_LIGHT_PROBES_IN_ARRAY)
    let c = textureSampleLevel(view_bindings::diffuse_environment_maps[i], view_bindings::environment_map_sampler, d, 0.0).rgb;
@else
    let c = textureSampleLevel(view_bindings::diffuse_environment_map, view_bindings::environment_map_sampler, d, 0.0).rgb;
    return c * view_bindings::light_probes.intensity_for_view;
}

// 大気を通って届く日光の色
@if(!PREPASS_PIPELINE)
fn sun_color(i: u32, p: vec3<f32>) -> vec3<f32> {
    let light = &view_bindings::lights.directional_lights[i];
    var e = (*light).color.rgb;
@if(ATMOSPHERE) {
    let l = (*light).direction_to_light.xyz;
    let a = view_bindings::atmosphere;
    let q = clamp_to_surface(a, (a.world_to_atmosphere * vec4(p, 1.0)).xyz);
    let r = length(q);
    let mu = dot(l, q / r);
    e *= lighting::sample_transmittance_lut(r, mu) * calculate_visible_sun_ratio(a, r, mu, (*light).sun_disk_angular_size);
}
    return e;
}

// 板の絵の木に当たる光。lit は、板から見て右、左、上、手前から日が当たったときの明るさ（撮った絵。textures.rs の bake_far_tree）
@if(!PREPASS_PIPELINE)
fn far_tree_light(p: vec4<f32>, b: Board, color: vec3<f32>, lit: vec4<f32>, height: f32, z: f32, xy: vec2<f32>, wide: f32) -> vec3<f32> {
    // 下のほうは、まわりの木にさえぎられて空があまり見えない
    let open = mix(0.35, 1.0, smoothstep(0.05, 0.75, height));
    let n = normalize(b.right * (lit.x - lit.y) + b.up * lit.z + b.out * lit.w * 0.6 + vec3(0.0, 0.6, 0.0));
    // 葉の表面に映る空（近くの葉と同じ反射率）。これがないと、日の当たらない葉が黄色く濁る
    let shine = lighting::F_AB(0.62, 0.6);
    var sum = sky_light(n) * (color + (0.016 * shine.x + shine.y) * 0.3 * saturate(lit.w)) * open;
    for (var i = 0u; i < view_bindings::lights.n_directional_lights; i++) {
        let light = &view_bindings::lights.directional_lights[i];
        let l = (*light).direction_to_light.xyz;
        // 太陽の向きを、撮ったときの向きに分ける。2乗なので、合わせると1になる
        let d = vec3(dot(l, b.right), dot(l, b.up), dot(l, b.out));
        let w = d * d;
        let behind = dot(lit.xyz, vec3(0.13));
        let k = select(lit.y, lit.x, d.x > 0.0) * w.x + select(behind * 0.5, lit.z, d.y > 0.0) * w.y + select(behind, lit.w, d.z > 0.0) * w.z;
        var e = sun_color(i, p.xyz) * color * k / PI;
        if (any(e > vec3(0.0)) && ((*light).flags & mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u) {
            // 遠くの木は、葉の形ではなく単純な立体で影を落とす（foliage.rs の HULL）。葉が自分の木の立体に隠れないよう、太陽の側へ抜けたところで調べる
            e *= shadows::fetch_directional_shadow(i, p + vec4(l * wide * 0.5 / max(length(l.xz), 0.4), 0.0), l, z, xy);
        }
        sum += e;
    }
    return sum * view.exposure;
}

// 遠くの葉だけの、軽い光の計算。日光、影、空の光、裏から透ける光を1回ずつ足す。
// 汎用の計算は影を2回、空を4回読むので、葉が何枚も重なる森では3倍以上重い
@if(!PREPASS_PIPELINE)
fn far_leaf(p: vec4<f32>, n: vec3<f32>, side: vec3<f32>, color: vec3<f32>, through: f32, occ: vec3<f32>, z: f32, xy: vec2<f32>, lift: f32) -> vec3<f32> {
    let front = color * (1.0 - through);
    let back = color * through;
    let v = normalize(view.world_position.xyz - p.xyz);
    // 葉の表面に映る空（0.016 は葉の反射率、0.3 は葉どうしの隠し合い。近くの葉と同じ値にそろえる）
    let shine = lighting::F_AB(0.62, saturate(dot(n, v)) + 0.0001);
    var sum = sky_light(n) * (front + (0.016 * shine.x + shine.y) * 0.3) * occ + sky_light(-n) * back;
    for (var i = 0u; i < view_bindings::lights.n_directional_lights; i++) {
        let light = &view_bindings::lights.directional_lights[i];
        let l = (*light).direction_to_light.xyz;
        let d = dot(n, l);
        var e = sun_color(i, p.xyz) * (front * saturate(d) + back * saturate(-d)) / PI;
        if (any(e > vec3(0.0)) && ((*light).flags & mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u) {
            e *= shadows::fetch_directional_shadow(i, p + vec4(l * lift, 0.0), side * select(-1.0, 1.0, dot(side, l) >= 0.0), z, xy);
        }
        sum += e;
    }
    return sum * view.exposure;
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER && !DEPTH_PREPASS)
    pbr_functions::visibility_range_dither(in.position, in.visibility_range_dither);
    let code = picture(in.uv_b.x);
    var pbr = pbr_input_from_standard_material(in, front);
    let view_z = dot(vec4(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z), in.world_position);
    if (far_tree(code)) {
        // 遠くの木：撮っておいた色（空の光の届き方込み）と、5つの向きから日が当たったときの明るさを混ぜる。
        // 葉のかたまりどうしの影と、枝の奥の暗さは、撮った絵の中にある
        let c = cut(in);
        let b = board(in.world_normal);
        let raw = textureSampleLevel(leaf_b, leaf_samp, picture_uv(in.uv, in.uv_b.y, in.color.r, in.position.xy), code, picture_lod(in.uv));
        var lit = vec4(pow(raw.rgb, vec3(2.2)), raw.a) * 4.0;
        // 草は薄く、どの向きからの光もよく通す
        if (code >= 23u) { lit = mix(lit, vec4(0.42), 0.5); }
        var out: FragmentOutput;
        let speck = leafy(in.uv, in.color.g);
        let color = c.rgb * hue(code, in.color.g) * vec3(0.88, 0.99, 1.04) * mix(0.55, 1.35, smoothstep(0.2, 0.8, speck));
        out.color = vec4(far_tree_light(in.world_position, b, color, lit, in.uv.y, view_z, in.position.xy, in.color.b), 1.0);
        pbr.N = b.out;
        pbr.material.base_color = vec4(c.rgb, 1.0);
        out.color = main_pass_post_lighting_processing(pbr, out.color);
        return out;
    }
    var n = normalize(in.world_normal);
    var color: vec3<f32>;
    let ao = in.color.r;
    if (code >= 28u) {
        // 幹：28 赤松、29 竹、30 広葉樹や枝、31 杉
        // 絵は1枚が約0.5m。幹でも横に張った枝でも、伸びる向きに沿って貼る
        let a = textureSampleBias(bark_a, leaf_samp, in.uv, 14u, view.mip_bias);
        let b = textureSampleBias(bark_b, leaf_samp, in.uv, 14u, view.mip_bias);
        let dx = dpdx(in.world_position.xyz);
        let dy = dpdy(in.world_position.xyz);
        let ux = dpdx(in.uv);
        let uy = dpdy(in.uv);
        let det = sign(ux.x * uy.y - uy.x * ux.y);
        let side = normalize((dx * uy.y - dy * ux.y) * det + vec3(1e-7, 0.0, 0.0));
        let up = normalize((dy * ux.x - dx * uy.x) * det + vec3(0.0, 1e-7, 0.0));
        let d = (b.rg * 2.0 - 1.0) * select(select(1.7, 0.7, code == 30u), 0.12, code == 29u);
        n = normalize(n + side * d.x + up * d.y);
        let p = in.world_position.xyz;
        let grey = dot(a.rgb, vec3(0.2126, 0.7152, 0.0722));
        let patchy = fbm2(vec2(p.x + p.z, p.y * 0.6) * 1.9 + in.color.g * 40.0);
        color = a.rgb * vec3(1.12, 0.88, 0.74) * mix(0.72, 1.12, in.color.g);
        if (code == 29u) {
            // 節：白い粉をふいた輪と、その下の影
            let k = fract(in.uv.y / 0.31);
            color = mix(vec3(0.085, 0.15, 0.035), vec3(0.17, 0.18, 0.05), smoothstep(0.35, 0.75, patchy)) * (1.0 - 0.45 * smoothstep(0.05, 0.0, abs(k - 0.5)));
            color = mix(color, vec3(0.42, 0.45, 0.36), smoothstep(0.06, 0.02, abs(k - 0.57)) * 0.7);
        }
        let far = distance(p, view.world_position.xyz);
        if (code == 31u && far < 60.0) {
            // 縦に長く裂けた樹皮。細い帯が重なり、間に深い溝ができる
            let q = vec2(in.uv.x * 13.0 + vnoise2(vec2(in.uv.x * 6.0, in.uv.y * 1.6)) * 1.3, in.uv.y * 0.9);
            let strip = vnoise2(q) * 0.62 + vnoise2(q * vec2(2.7, 2.1) + 9.0) * 0.38;
            let strong = smoothstep(60.0, 12.0, far);
            let gx = (vnoise2(q + vec2(0.25, 0.0)) - vnoise2(q - vec2(0.25, 0.0))) * 1.6;
            n = normalize(n - side * gx * strong);
            color *= mix(1.0, mix(0.28, 1.35, smoothstep(0.28, 0.66, strip)), strong);
            // 古い皮は灰色にさらされる
            color = mix(color, vec3(dot(color, vec3(0.33))) * vec3(1.12, 1.02, 0.92), 0.45 * smoothstep(0.45, 0.7, strip));
        }
        if (code == 28u) {
            // 赤松：根元は灰色の厚い皮が亀の甲のように割れ、上へ行くほど薄くはがれて赤い肌が出る（ao は根元 0.6 → 上 1）
            let old = 1.0 - smoothstep(0.7, 0.84, ao + (patchy - 0.5) * 0.14);
            let thin = vnoise2(in.uv * vec2(6.0, 3.6) + in.color.g * 30.0) * 0.6 + vnoise2(in.uv * vec2(17.0, 9.0)) * 0.4;
            let red = mix(vec3(0.27, 0.105, 0.05), vec3(0.4, 0.19, 0.1), smoothstep(0.34, 0.62, thin));
            let plate_c = mix(vec3(0.15, 0.115, 0.095), vec3(0.23, 0.185, 0.155), smoothstep(0.3, 0.7, thin));
            color = mix(red, plate_c, old) * (0.6 + 0.7 * a.a);
            let strong = smoothstep(45.0, 9.0, far);
            if (strong > 0.0) {
                // 皮の板の境目。板ごとに位置をずらした升目で、いちばん近い境目までの距離を測る
                let q = in.uv * mix(vec2(9.0, 5.0), vec2(6.0, 3.0), old) + (vec2(vnoise2(in.uv * 11.0), vnoise2(in.uv * 11.0 + 5.0)) - 0.5) * 0.7;
                let cell = floor(q);
                var one = vec3(9.0, 0.0, 0.0);
                var two = 9.0;
                for (var i = -1; i <= 1; i++) {
                    for (var j = -1; j <= 1; j++) {
                        let g = cell + vec2(f32(i), f32(j));
                        let o = g + 0.5 + (vec2(hash21(g), hash21(g + 17.0)) - 0.5) * 0.8 - q;
                        let l = length(o);
                        if (l < one.x) { two = one.x; one = vec3(l, o); } else if (l < two) { two = l; }
                    }
                }
                let gap = two - one.x;
                // 溝は、古い皮で深く黒く、赤い皮では浅い段だけ
                let groove = 1.0 - smoothstep(0.03, mix(0.13, 0.24, old), gap);
                color *= mix(1.0, mix(1.0, mix(0.62, 0.22, old), groove) * mix(0.84, 1.16, hash21(cell + one.yz * 0.0 + round(q + one.yz))), strong);
                n = normalize(n - (side * one.y + up * one.z) * groove * strong * mix(0.35, 0.95, old));
            }
        }
        if (code == 30u) {
            // 広葉樹：縦に網目のようにつながる割れ目。木によって、深く裂けたものと、なめらかなものがある
            color = mix(vec3(grey), a.rgb, 0.22) * mix(vec3(0.8, 0.76, 0.69), vec3(1.25, 1.24, 1.17), smoothstep(0.36, 0.66, patchy));
            let strong = smoothstep(40.0, 8.0, far) * mix(0.3, 1.0, smoothstep(0.25, 0.6, fract(in.color.g * 7.3)));
            if (strong > 0.0) {
                let q = in.uv * vec2(8.0, 2.4) + (vec2(vnoise2(in.uv * vec2(17.0, 9.0)), vnoise2(in.uv * vec2(15.0, 8.0) + 7.0)) - 0.5) * 0.9;
                let e = 0.12;
                let h0 = abs(vnoise2(q) - 0.5);
                let hx = abs(vnoise2(q + vec2(e, 0.0)) - 0.5) - h0;
                let hy = abs(vnoise2(q + vec2(0.0, e)) - 0.5) - h0;
                let rim = 1.0 - smoothstep(0.1, 0.2, h0);
                n = normalize(n - (side * hx * 5.0 + up * hy * 2.2) * rim * strong);
                let plate = smoothstep(0.015, 0.13, h0);
                color *= mix(1.0, mix(0.3, 1.0, plate) * mix(0.86, 1.14, vnoise2(in.uv * vec2(43.0, 21.0))), strong);
            }
            // 地衣：うすい灰緑の、丸い広がり
            let lichen = smoothstep(0.6, 0.74, fbm2(in.uv * 3.1 + in.color.g * 50.0) * 0.66 + vnoise2(in.uv * 13.0) * 0.18 + vnoise2(in.uv * 41.0) * 0.16);
            color = mix(color, vec3(0.3, 0.33, 0.27) * (0.55 + 0.7 * a.a), lichen * 0.5);
        }
        // くぼみは暗く、日の当たらない側には苔が付く
        color *= mix(0.42, 1.12, a.a);
        let moss = smoothstep(0.5, 0.75, patchy + n.z * 0.12) * f32(code != 29u) * 0.6;
        color = mix(color, vec3(0.055, 0.085, 0.024) * (0.5 + a.a), moss);
        pbr.material.perceptual_roughness = select(0.92, 0.42, code == 29u);
        pbr.material.diffuse_transmission = 0.0;
        pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(b.a * select(ao, 0.8, code == 28u)));
    } else {
        let a = cut(in);
        let b = textureSampleBias(leaf_b, leaf_samp, in.uv, code, view.mip_bias).rgb * 2.0 - 1.0;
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
        color = a.rgb * hue(code, v) * mix(0.5, 1.0, ao);
        color = mix(color, vec3(0.34, 0.27, 0.12) * (0.35 + 2.6 * a.g), in.color.a * 0.8);
        // すすきの穂は、日に焼けた薄茶
        if (code == 14u && in.uv.x > 0.49) { color *= vec3(0.62, 0.52, 0.38); }
        pbr.material.perceptual_roughness = 0.62;
        // 大きくすると、斜めから日を受けた葉が粉をふいたように白く照る
        pbr.material.reflectance = vec3(0.11);
        pbr.material.diffuse_transmission = 0.32;
        pbr.diffuse_occlusion = min(max(pbr.diffuse_occlusion, vec3(0.3)), vec3(ao));
        // 葉の集まりは互いに隠し合うので、縁に映る空は1枚の板よりずっと弱い。
        // 弱めないと、夕暮れに森全体が白く粉をふいたように見える
        pbr.specular_occlusion *= ao * 0.38;
        // すすきの穂は、遠くでは白い点に見えてしまうので、草の色になじませる
        if (code == 14u) { color = mix(color, vec3(0.15, 0.15, 0.055), smoothstep(50.0, 150.0, distance(in.world_position.xyz, view.world_position.xyz)) * 0.75); }
        // 裏から光が当たった葉は黄色く透ける
        color *= vec3(1.0, 1.0, 0.92);
    }
    pbr.material.base_color = vec4(color, 1.0);
    pbr.material.metallic = 0.0;
    pbr.world_normal = normalize(in.world_normal);
    pbr.N = n;
    var out: FragmentOutput;
    let away = distance(in.world_position.xyz, view.world_position.xyz);
    // 作業灯が届く場所では、遠くてもきちんと計算する
    let near_lamps = clustering::unpack_clusterable_object_index_ranges(clustering::view_fragment_cluster_index(in.position.xy, view_z, false));
    let lamps = near_lamps.first_reflection_probe_index_offset > near_lamps.first_point_light_index_offset;
    if (away + hash21(floor(in.position.xy)) * 10.0 > 35.0 && !lamps) {
        out.color = vec4(far_leaf(in.world_position, n, pbr.world_normal, color, pbr.material.diffuse_transmission,
            pbr.diffuse_occlusion, view_z, in.position.xy,
            4.0 * smoothstep(36.0, 60.0, away) * f32(code < 28u)), 1.0);
    } else {
        out.color = apply_pbr_lighting(pbr);
    }
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
