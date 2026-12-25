// 地面と岩。地表（ハイトマップ）も坑内（ボクセル）もこの1つで描き、素材をそろえる。

import super::common::{hash21, hash31, vnoise2, vnoise3, vnoise33, fbm2, fbm3, cave_light};
import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings::{view, globals, lights},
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
    // トンネルの形の光の線：重機の位置と点灯、前の向きと届く距離
    laser: vec4<f32>,
    laser_dir: vec4<f32>,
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
// 道の白線：横の距離、進んだ距離、端の線までの距離＋描き方×16、塗った線（1 左、2 中央、4 右）＋残り具合
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var lines: texture_2d<f32>;
// 履帯の跡：進む向き、板の位相、中心からの横の距離、濃さ
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var tracks: texture_2d<f32>;

// 直前のコマから、地表が上がった高さ（m）
@group(constants::MATERIAL_BIND_GROUP) @binding(113) var moved: texture_2d<f32>;
// 事前計算した3次Bスプライン地表勾配（-sx*4, -sz*4）
@group(constants::MATERIAL_BIND_GROUP) @binding(114) var normals: texture_2d<f32>;
// 事前計算したセル補助表（R = 5x5吹き付けガウスぼかし、G = 3x3均一かつ吹き付け境界外）
@group(constants::MATERIAL_BIND_GROUP) @binding(115) var cell_aux: texture_2d<f32>;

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

// 事前計算した3次Bスプライン勾配をハードウェア補間で1タップ読みする。
fn ground_normal(xz: vec2<f32>) -> vec3<f32> {
    let uv = (xz * CELLS_PER_M + 0.5) / vec2<f32>(textureDimensions(normals));
    let g = textureSampleLevel(normals, vol_samp, uv, 0.0).rg;
    return normalize(vec3(g.x, 1.0, g.y));
}

// 頂点の出力。中身と番号は Bevy の VertexOutput と同じで、位置に @invariant を付けたところだけが違う。
// 深さプリパスとメインパスで位置がビット一致し、CompareFunction::Equal でも欠けないようにする。
@if(PREPASS_PIPELINE)
struct Vary {
    @builtin(position) @invariant position: vec4<f32>,
    @if(VERTEX_UVS_A)
    @location(0) uv: vec2<f32>,
    @if(VERTEX_UVS_B)
    @location(1) uv_b: vec2<f32>,
    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    @location(2) world_normal: vec3<f32>,
    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_TANGENTS)
    @location(3) world_tangent: vec4<f32>,
    @location(4) world_position: vec4<f32>,
    @if(MOTION_VECTOR_PREPASS)
    @location(5) previous_world_position: vec4<f32>,
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    @location(6) unclipped_depth: f32,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(7) @interpolate(flat) instance_index: u32,
    @if(VERTEX_COLORS)
    @location(8) color: vec4<f32>,
    @if(VISIBILITY_RANGE_DITHER)
    @location(9) @interpolate(flat) visibility_range_dither: i32,
}
@if(!PREPASS_PIPELINE)
struct Vary {
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @if(VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
    @if(VERTEX_UVS_B)
    @location(3) uv_b: vec2<f32>,
    @if(VERTEX_TANGENTS)
    @location(4) world_tangent: vec4<f32>,
    @if(VERTEX_COLORS)
    @location(5) color: vec4<f32>,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(6) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(7) @interpolate(flat) visibility_range_dither: i32,
}

@if(HEIGHTMAP)
@vertex
fn vertex(vertex_in: Vertex) -> Vary {
    var out: Vary;
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
    let m = mesh_functions::get_world_from_local(vertex_in.instance_index);
    var p = (m * vec4(v.position.x, 0.0, v.position.z, 1.0)).xyz;
    let c = vec2<i32>(round(p.xz * CELLS_PER_M));
    // 端の余分な頂点は下へ折り、詳しさの違う区画の間をふさぐ
    p.y = height_at(c);
    // 崩れたばかりの土は、マスごとにごろごろと盛り上がる。見た目だけで、計算の高さは変えない
    let loose = textureLoad(cells, clamp(c, vec2(0), vec2<i32>(textureDimensions(cells)) - 1), 0);
    if (loose.r >= 2u && loose.r <= 4u) {
        p.y += (hash21(vec2<f32>(c)) - 0.45) * 0.11 * smoothstep(0.35, 0.9, f32(loose.a) / 255.0) * (1.0 - smoothstep(0.0, 0.2, f32(loose.b) / 255.0));
    }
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
    // 土の模様は水平の位置に付いているので、崩れる土は「同じ所の高さが変わった」動きとして伝える
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
    out.previous_world_position = vec4(p.x, p.y - textureLoad(moved, clamp(c, vec2(0), vec2<i32>(textureDimensions(moved)) - 1), 0).r, p.z, 1.0);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
    return out;
}

@if(!HEIGHTMAP)
@vertex
fn vertex(vertex_in: Vertex) -> Vary {
    var out: Vary;
    let v = decompress_vertex(vertex_in, vertex_in.instance_index);
    let m = mesh_functions::get_world_from_local(vertex_in.instance_index);
    let p = (m * vec4(v.position, 1.0)).xyz;
    out.world_position = vec4(p, 1.0);
    out.position = position_world_to_clip(p);
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = v.normal;
@if(VERTEX_UVS_A)
    out.uv = v.uv;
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

fn holed(xz: vec2<f32>) -> bool {
    let b = vec2<i32>(floor(xz / 8.0));
    return textureLoad(holes, clamp(b, vec2(0), vec2<i32>(textureDimensions(holes)) - 1), 0).r != 0u;
}
// 境目の 20cm だけは残して、岩の面と重ねる。土が動いているあいだ、作り直しの遅れで線が透けるのを防ぐ。
// 空間は、境目から 50cm より内側にしかない（voxels.rs の block_holes）
fn cut_hole(xz: vec2<f32>) {
    let e = 0.2;
    if (holed(xz + vec2(e, e)) && holed(xz + vec2(-e, e)) && holed(xz + vec2(e, -e)) && holed(xz + vec2(-e, -e))) { discard; }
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
    // 粒どうしの影（1 = 日なた）
    sun: f32,
}

struct Tri {
    p: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    n: vec3<f32>,
    w: vec3<f32>,
    dist: f32,
    // 目の向き（面から目へ）、太陽の向き、視差の効き（0〜1）
    v: vec3<f32>,
    l: vec3<f32>,
    deep: f32,
    // 画素とコマごとに変わる、0〜1の乱れ
    jit: f32,
}

struct Tap { a: vec4<f32>, b: vec4<f32>, sun: f32 }

// 素材ごとの、凹凸の深さ（m）
const DEPTH = array<f32, 20>(0.11, 0.09, 0.09, 0.09, 0.035, 0.03, 0.045, 0.085, 0.03, 0.04, 0.055, 0.007, 0.022, 0.035, 0.03, 0.01, 0.01, 0.05, 0.02, 0.03);

// 高さの画像をたどり、目に見える点までのずれを求める（視差）。`vt` は、面に沿った目の向き ÷ 面に垂直な成分。
// `px` は1画素の大きさ（uv の単位）。ずれが数画素しかない遠くでは、その分だけ荒く調べる
fn dig_in(layer: u32, uv: vec2<f32>, vt: vec2<f32>, depth: f32, lod: f32, px: f32, jit: f32) -> vec3<f32> {
    let n = min(7.0 + min(length(vt), 3.0) * 3.5, ceil(3.0 + length(vt) * depth / px * 0.6));
    let step = 1.0 / n;
    let d = -vt * depth * step;
    // 平均の高さがもとの面に重なるよう、少し浮かせたところから始める
    // 始まりをコマごとに少しずらし、石の側面に出る段を、残像をならす処理に消してもらう
    var q = uv + vt * depth * 0.45 - d * jit;
    var ray = 1.0 + step * jit;
    var h = textureSampleLevel(tex_a, tex_samp, q, layer, lod).a;
    var last = h;
    for (var k = 0; k < 26 && h < ray; k++) {
        last = h;
        q += d;
        ray -= step;
        h = textureSampleLevel(tex_a, tex_samp, q, layer, lod).a;
    }
    let after = h - ray;
    let before = ray + step - last;
    let w = after / max(after + before, 1e-4);
    return vec3(q - d * w - uv, mix(h, last, w));
}

// 見えた点から太陽へたどり、手前の粒の影に入っているかを調べる。
fn self_shade(layer: u32, uv: vec2<f32>, h: f32, lt: vec2<f32>, depth: f32, lod: f32) -> f32 {
    var s = 0.0;
    for (var k = 1; k <= 5; k++) {
        let t = f32(k) / 5.0 * (1.0 - h);
        let o = textureSampleLevel(tex_a, tex_samp, uv + lt * depth * t, layer, lod).a;
        s = max(s, (o - h - t) * (1.6 - f32(k) * 0.16));
    }
    return 1.0 - saturate(s * 4.5);
}

// 繰り返し模様を崩すため、場所ごとにずらした2枚をまぜる。
// `vt` と `lt` は面に沿った目と太陽の向き、`depth` は凹凸の深さ（uv の単位、0 なら平ら）。
fn tap(layer: u32, uv0: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, vt: vec2<f32>, lt: vec2<f32>, depth: f32, jit: f32) -> Tap {
    var uv = uv0;
    let k = vnoise2(uv * 0.31 + f32(layer) * 7.3) * 6.0;
    let i = floor(k);
    let f = smoothstep(0.25, 0.75, k - i);
    let o1 = vec2(hash21(vec2(i, 1.7)), hash21(vec2(i, 9.2)));
    let o2 = vec2(hash21(vec2(i + 1.0, 1.7)), hash21(vec2(i + 1.0, 9.2)));
    var t: Tap;
    t.sun = 1.0;
    if (depth > 0.0) {
        let o = select(o1, o2, f > 0.5);
        let lod = max(log2(max(dot(dx, dx), dot(dy, dy)) * 4194304.0) * 0.5 - 0.5, 0.0);
        let px = sqrt(max(dot(dx, dx), dot(dy, dy))) + 1e-7;
        let r = dig_in(layer, uv + o, vt, depth, lod, px, jit);
        uv += r.xy;
        // 粒の影が1画素より短くなる遠くでは、調べない
        let far = smoothstep(1.0, 2.5, length(lt) * depth / px);
        if (far > 0.0) { t.sun = mix(1.0, self_shade(layer, uv + o, r.z, lt, depth, lod), far); }
    }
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
    var sun = 0.0;
    var all = 0.0;
    let k = 1.0 / scale;
    let depth = DEPTH[layer] * k * t.deep;
    // 目と太陽の向きを、斜面そのものに沿わせる。貼る向きを基準にすると、斜めの面を横から見たときに絵が流れる。
    // 角度が浅いと、ずれが大きくなりすぎるので止める
    let vn = dot(t.v, t.n);
    let ln = dot(t.l, t.n);
    let vt = (t.v - t.n * vn) / max(vn, 0.42);
    let lt = (t.l - t.n * ln) / max(ln, 0.2);
    // 3方向から貼る。1つの処理を回すのは、描く準備（シェーダーの組み立て）を軽くするため
    for (var ax = 0; ax < 3; ax++) {
        // わずかしか見えない向きは読まず、残りで割り戻す。割合から引いておくので、境目に段は出ない
        let w = max(t.w[ax] - 0.07, 0.0);
        if (w <= 0.0) { continue; }
        all += w;
        let q = tap(layer, side_uv(ax, t.p) * k, side_uv(ax, t.dx) * k, side_uv(ax, t.dy) * k,
            side_uv(ax, vt), side_uv(ax, lt), select(0.0, depth, w > 0.35), t.jit);
        a += q.a * w;
        rao += q.b.ba * w;
        sun += q.sun * w;
        let d = q.b.rg * 2.0 - 1.0;
        n += select(select(vec3(d.x, d.y, 0.0), vec3(d.x, 0.0, -d.y), ax == 1), vec3(0.0, d.y, d.x), ax == 0) * w;
    }
    all = 1.0 / all;
    a *= all;
    rao *= all;
    sun *= all;
    n *= all;
    s.color = a.rgb;
    s.height = a.a;
    s.rough = rao.x;
    // くぼみは、まわりの粒にさえぎられて暗い
    s.ao = rao.y * mix(1.0, smoothstep(-0.15, 0.6, a.a), 0.75 * f32(DEPTH[layer] > 0.02));
    s.sun = sun;
    s.normal = n;
    return s;
}

// 同じ絵を別の大きさでもう1度読み、まわりの平均との比だけを取り出す。
// 1枚の絵だけだと、近くでは粗く、遠くではのっぺりする。色の平均は変えないので、明るさの調整はいらない
struct Fine { k: f32, h: f32, n: vec3<f32> }
fn fine(layer: u32, t: Tri, scale: f32) -> Fine {
    var ax = select(select(2, 1, t.w.y > t.w.z), 0, t.w.x > max(t.w.y, t.w.z));
    let k = 1.0 / scale;
    let uv0 = side_uv(ax, t.p) * k;
    let uv = vec2(uv0.x * 0.829 - uv0.y * 0.559, uv0.x * 0.559 + uv0.y * 0.829) + 0.37;
    let dx = side_uv(ax, t.dx) * k;
    let dy = side_uv(ax, t.dy) * k;
    let a = textureSampleGrad(tex_a, tex_samp, uv, layer, dx, dy);
    let m = textureSampleLevel(tex_a, tex_samp, uv, layer, 6.5);
    let d0 = textureSampleGrad(tex_b, tex_samp, uv, layer, dx, dy).rg * 2.0 - 1.0;
    // 回した分を戻す
    let d = vec2(d0.x * 0.829 + d0.y * 0.559, -d0.x * 0.559 + d0.y * 0.829);
    const LUMA = vec3(0.2126, 0.7152, 0.0722);
    var o: Fine;
    o.k = clamp(dot(a.rgb, LUMA) / max(dot(m.rgb, LUMA), 1e-3), 0.4, 1.6);
    o.h = a.a - m.a;
    o.n = select(select(vec3(d.x, d.y, 0.0), vec3(d.x, 0.0, -d.y), ax == 1), vec3(0.0, d.y, d.x), ax == 0);
    return o;
}

// 面の向きごとの、貼る座標
fn side_uv(ax: i32, v: vec3<f32>) -> vec2<f32> {
    return select(select(vec2(v.x, -v.y), v.xz, ax == 1), vec2(v.z, -v.y), ax == 0);
}

fn blend(a: Surface, b: Surface, k: f32, sharp: f32) -> Surface {
    let t = saturate((k - 0.5 + (b.height - a.height) * 0.5 * (1.0 - abs(k * 2.0 - 1.0))) / sharp + 0.5);
    var s: Surface;
    s.color = mix(a.color, b.color, t);
    s.height = mix(a.height, b.height, t);
    s.normal = mix(a.normal, b.normal, t);
    s.rough = mix(a.rough, b.rough, t);
    s.ao = mix(a.ao, b.ao, t);
    s.sun = mix(a.sun, b.sun, t);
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
fn strata(p: vec3<f32>, dist: f32) -> Strata {
    let w = warp_at(p.xz);
    // 境目は、割れ方に沿ってでこぼこにずれる
    var rough = (vnoise3(p * vec3(0.45, 0.9, 0.45)) - 0.5) * 0.5 + (vnoise3(p * 1.9) - 0.5) * 0.24;
    if (dist < 40.0) { rough += (vnoise3(p * 6.0) - 0.5) * 0.13; }
    let fx = P.fault.x + p.z * P.fault.y + p.y * P.fault.z + w * 0.5;
    let h = (p.y + p.x * P.strata.x + p.z * P.strata.y + w + rough) / P.strata.z;
    let l = floor(h);
    let id = i32(l) - i32(floor(l / 256.0)) * 256;
    var s: Strata;
    s.rock = textureLoad(layer_table, vec2(id, 0), 0).r;
    s.tone = hash21(vec2(f32(id), 3.0));
    let f = h - l;
    // 継ぎ目が開いているのは、いくつかに1つ。どの層も同じ間隔で筋が入ると、作り物に見える
    let low = f < 0.5;
    s.seam = smoothstep(0.12, 0.0, min(f, 1.0 - f)) * step(0.62, hash21(vec2(f32(id + select(1, 0, low)), 17.0) + floor(p.xz / 9.0 + rough) * 0.37));
    if (abs(p.x - fx) < P.fault.w + rough * 6.0) { s.rock = 3u; s.seam = 0.0; }
    return s;
}

// 岩の割れ目。層の面と、それに直角に近い2方向の割れ目で、岩は大小のかたまりに分かれている。
// かたまりごとに面の向きがわずかに違うので、角の立った割れ口に見える
struct Block { tilt: vec3<f32>, edge: f32, tone: f32 }
fn joints(p: vec3<f32>, size: f32, k: f32, open_: bool) -> Block {
    let q = p / size;
    let w = p + (vnoise33(q * 0.8 + k) - 0.5) * size * 0.8;
    let b = dot(w, vec3(0.28, 0.94, -0.16)) / (size * 0.62);
    let r = floor(b);
    let u = dot(w, vec3(0.86, -0.22, 0.46)) / size + hash21(vec2(r, k + 1.0)) * 7.0;
    let c = floor(u);
    let v = dot(w, vec3(-0.42, 0.18, 0.89)) / (size * 1.25) + hash21(vec2(r * 3.1 + c, k + 2.0)) * 7.0;
    let id = vec3(r, c, floor(v)) + k;
    var o: Block;
    o.tilt = vec3(hash31(id + 0.5), hash31(id + 11.5), hash31(id + 23.5)) - 0.5;
    o.tone = hash31(id + 41.5);
    let e = min(min(b - r, 1.0 - b + r) * 0.62, min(min(u - c, 1.0 - u + c), min(fract(v), 1.0 - fract(v)) * 1.25));
    // 開いた割れ目は一部だけ
    o.edge = 1.0;
    if (open_) { o.edge = e * size + 0.03 * smoothstep(0.35, 0.6, vnoise3(q * 0.7 + k + 90.0)); }
    return o;
}
// 高さの模様から、面の向きのずれを求める（Mikkelsen 2010）
fn relief(p: vec3<f32>, n: vec3<f32>, h: f32) -> vec3<f32> {
    let px = dpdx(p);
    let py = dpdy(p);
    let r1 = cross(py, n);
    let r2 = cross(n, px);
    let det = dot(px, r1);
    return -(r1 * dpdx(h) + r2 * dpdy(h)) * sign(det) / max(abs(det), 1e-9);
}

// 遠くの草むらの細かさ。縮めた絵では葉がならされて、塗ったように見えるので、画面の2〜5画素の大きさの明暗を地面に固定して足す。
// 大きさは距離に合わせて2倍ずつ変え、間はなめらかにつなぐ。px は1画素の幅（m）
fn tufts(p: vec2<f32>, px: f32) -> f32 {
    let l = log2(0.3 / max(px, 1e-4));
    let k = exp2(floor(l));
    return mix(vnoise2(p * k), vnoise2(p * k * 2.0), fract(l)) * 0.65 + mix(vnoise2(p * k * 0.37 + 7.0), vnoise2(p * k * 0.74 + 7.0), fract(l)) * 0.35;
}

// すすきなど丈の高い草の割合。foliage.wesl の place がすすきを生やす所と同じ式で決めるので、降りて近づくと、同じ所に同じ草がある
fn tall_grass(p: vec2<f32>) -> f32 { return smoothstep(0.56, 0.7, fbm2(p * 0.075 + 40.0)); }

// 草地のゆるやかな起伏（m）。角のある形にすると、岩や苔のこぶに見える
fn swell(p: vec2<f32>) -> f32 { return vnoise2(p * 0.42 + 21.0) * 0.3 + vnoise2(vec2(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8) * 0.95) * 0.12; }

// 葉の流れ。風になびいた向きへ細長く伸びた、細かい明暗。大きさは画面の画素に合わせる
fn blades(p: vec2<f32>, px: f32) -> f32 {
    let turn = (vnoise2(p * 0.045 + 9.0) + vnoise2(p * 0.16 + 31.0) * 0.5) * 4.2;
    let d = vec2(cos(turn), sin(turn));
    let q = vec2(dot(p, d) * 0.3, dot(p, vec2(-d.y, d.x)));
    return tufts(q, px * 0.75);
}

// 素材の混ぜ方。2枚までの画像を、`k` の割合で混ぜる。
struct Lay { id: u32, scale: f32, sat: f32, tint: vec3<f32> }
struct Recipe { a: Lay, b: Lay, k: f32, sharp: f32 }

// 種類：0〜7 は sim_core と同じ。8 = 岩、9 = 吹付コンクリート、10 = 敷いたばかりの舗装
// `loose` は掘り返したばかりの割合。細かい粒は下へ落ち、粗い石やかたまりが表に出る
fn recipe(kind: u32, p: vec3<f32>, st: Strata, loose: f32, up: f32) -> Recipe {
    var r: Recipe;
    r.sharp = 0.3;
    switch (kind) {
        case 0u: {
            r.a = Lay(4u, 2.4, 1.0, vec3(0.82, 0.8, 0.68));
            r.b = Lay(13u, 3.1, 1.0, vec3(0.246, 0.304, 0.15));
            r.k = smoothstep(0.42, 0.62, fbm2(p.xz * 0.23));
            // 急な所では落ち葉がすべり落ち、崩れた土と小石が出る
            let bare = smoothstep(0.94, 0.78, up + (fbm3(p * 1.9) - 0.5) * 0.4);
            if (bare > 0.02) {
                r.b = Lay(3u, 0.95, 0.9, vec3(0.5, 0.4, 0.31) * mix(0.55, 1.2, fbm3(p * 1.1 + 4.0)));
                r.k = max(r.k * (1.0 - bare), bare);
                r.sharp = 0.2;
            }
        }
        case 1u: {
            r.a = Lay(5u, 2.2, 0.8, mix(vec3(0.17, 0.33, 0.1), vec3(0.33, 0.42, 0.17), fbm2(p.xz * 0.06 + 9.0)) * mix(0.6, 1.15, fbm2(p.xz * 0.7)));
            r.b = Lay(13u, 2.7, 1.0, vec3(0.25, 0.33, 0.15));
            r.k = smoothstep(0.55, 0.75, fbm2(p.xz * 0.17 + 3.0)) * 0.55;
            r.sharp = 0.4;
            // 急な斜面には芝が張れない。土と小石が出て、草は株ごとに残る
            let bare = smoothstep(0.86, 0.66, up + (fbm3(p * 1.7) - 0.5) * 0.34);
            if (bare > 0.02) {
                r.b = Lay(3u, 1.35, 1.0, vec3(0.27, 0.215, 0.145) * mix(0.6, 1.15, fbm3(p * 0.9 + 4.0)));
                r.k = max(r.k, bare * 0.72);
                r.sharp = 0.35;
            }
        }
        case 2u: {
            // 土：かたまりと細かい粒。ところどころに小石が混じる
            r.a = Lay(6u, 1.7, 1.0, vec3(1.12, 0.98, 0.82));
            r.b = Lay(8u, 1.1, 1.0, vec3(0.27, 0.205, 0.145));
            r.k = smoothstep(0.5, 0.8, fbm2(p.xz * 2.1 + 21.0)) * 0.6 * (1.0 - loose * 0.8);
            r.sharp = 0.5;
        }
        case 3u: {
            // ずり：こぶし大の砕けた岩と、その間を埋める細かい粒
            r.a = Lay(7u, 1.5, 1.0, mix(vec3(0.4, 0.375, 0.34), vec3(0.72, 0.66, 0.58), fbm3(p * 0.8)));
        }
        case 4u: {
            // 敷砂利：何年も踏まれて、角ばった砕石が土に埋まっている
            r.a = Lay(3u, 2.6, 0.55, vec3(0.43, 0.42, 0.405) * mix(0.72, 1.14, fbm2(p.xz * 0.5)));
            // ところどころに、敷き足した新しい砕石
            r.b = Lay(7u, 0.62, 0.35, vec3(0.47, 0.455, 0.43) * mix(0.75, 1.15, fbm2(p.xz * 0.9 + 4.0)));
            r.k = max(smoothstep(0.6, 0.72, fbm2(p.xz * 0.41 + 7.0) * 0.75 + fbm2(p.xz * 2.3) * 0.32) * 0.8, loose * 0.7);
            r.sharp = 0.2;
        }
        // 置き場の砂利についた、重機とダンプの轍
        case 5u: { r.a = Lay(9u, 2.4, 0.8, vec3(0.52, 0.47, 0.4)); }
        case 6u: { r.a = Lay(10u, 2.2, 1.0, vec3(0.9)); }
        case 7u: { r.a = Lay(11u, 3.0, 0.7, vec3(1.0, 0.97, 0.92)); }
        case 9u: { r.a = Lay(12u, 1.9, 0.2, mix(vec3(0.27, 0.268, 0.252), vec3(0.45, 0.438, 0.41), fbm3(p * 1.3))); }
        // 骨材の細かい粒が見える舗装。古び方は paint_lines で付ける
        case 10u: { r.a = Lay(11u, 2.4, 0.4, vec3(0.74, 0.745, 0.75)); }
        default: {
            var tint = vec3(0.7, 0.56, 0.44);
            var sat = 0.8;
            if (st.rock == 0u) { tint = vec3(1.13, 1.18, 1.19); sat = 0.2; }
            if (st.rock == 1u) { tint = vec3(0.66, 0.61, 0.54); sat = 0.55; }
            if (st.rock == 2u) { tint = vec3(1.25, 1.2, 1.15); }
            r.a = Lay(st.rock, select(2.6, 1.6, st.rock == 3u), sat, tint * mix(0.82, 1.14, st.tone));
        }
    }
    return r;
}

// `blend` は高さの模様（0〜1）で勝ち負けを決めるので、割合が片寄ると、負けたほうは1画素も見えない。
// その境目の割合。`gap` は、2枚の高さの差のいちばん大きい値
fn unseen(sharp: f32, gap: f32) -> f32 { return (0.5 - sharp * 0.5) / (1.0 + gap) - 0.002; }

// 画像を混ぜたあとの、種類ごとの仕上げ
fn finish(kind: u32, s0: Surface, t: Tri, st: Strata, fresh: f32) -> Surface {
    var s = s0;
    if (kind <= 1u && t.dist < 36.0) {
        // 芝や下草、落ち葉のひとつひとつ。板の草が生えていない所でも、塗った面に見えないように
        let near = 1.0 - smoothstep(16.0, 36.0, t.dist);
        // 計算で作ったむらを強く掛けると、粒のそろった白黒の点になって目に刺さる。本物の葉の絵を細かく重ねる
        // （絵は遠いほど自動でならされるので、画素より細かい点も残らない）
        let q = fine(select(4u, 5u, kind == 1u), t, select(0.9, 0.75, kind == 1u));
        s.color *= mix(1.0, pow(q.k, 1.15) * mix(0.8, 1.08, smoothstep(-0.2, 0.15, q.h)), near);
        s.normal += q.n * 0.55 * near;
        s.ao *= 1.0 - saturate(-q.h * 1.5) * 0.35 * near;
        // 枯れ葉と芝の重なりは、つやがない。粒ごとに日を照り返すと、白い点になる
        s.rough = mix(s.rough, max(s.rough, 0.92), near);
        // 薄い所は、土と枯れ葉がのぞく
        let thin = smoothstep(0.5, 0.7, fbm3(t.p * 1.3 + 8.0) + (s.height + q.h - 0.5) * -0.22);
        s.color = mix(s.color, vec3(0.085, 0.066, 0.042) * clamp(q.k, 0.6, 1.35), thin * 0.6 * near);
    }
    if (kind == 9u) {
        s.normal *= 1.7;
        // 吹き付けた粒と、縮んで入った細いひび
        let close = 1.0 - smoothstep(16.0, 40.0, t.dist);
        if (close > 0.0) {
            let q = fine(12u, t, 0.55);
            s.color *= mix(1.0, pow(q.k, 1.7), close);
            s.normal += q.n * 0.8 * close;
        }
        // 吹き付けた面は、こぶし大に波打っている
        let lump = fbm3(t.p * 5.5);
        s.color *= mix(0.72, 1.12, lump);
        s.ao *= mix(0.6, 1.0, smoothstep(0.25, 0.55, lump));
        if (fresh > 0.99) { return s; }
        // 外の吹付面：雨だれの黒い筋と、下のほうの苔
        let drip = smoothstep(0.46, 0.7, fbm3(t.p * vec3(1.5, 0.13, 1.5) + 7.0)) * (1.0 - fresh);
        s.color *= 1.0 - drip * 0.62;
        // 苔は、粒の間から点々と広がる。なだらかにぼかすと、緑のもやに見える
        let field = fbm3(t.p * vec3(0.5, 0.3, 0.5) + 60.0);
        if (field > 0.42 && fresh < 0.9) {
            let clump = vnoise3(t.p * 6.3) * 0.4 + vnoise3(t.p * 17.0) * 0.35 + vnoise3(t.p * 49.0) * 0.25;
            let moss = smoothstep(0.5, 0.58, clump + (field - 0.6) * 1.5 - (s.height - 0.5) * 0.3) * (1.0 - fresh);
            s.color = mix(s.color, mix(vec3(0.028, 0.036, 0.012), vec3(0.085, 0.092, 0.03), clump) * (0.5 + s.height), moss * 0.82);
            s.normal *= 1.0 - moss * 0.4;
        }
    }
    if (kind == 7u || kind == 10u) {
        // 骨材：石の粒は明るく、間のアスファルトは黒い
        let near = 1.0 - smoothstep(0.004, 0.016, max(length(t.dx), length(t.dy)));
        var grit = 0.5;
        if (near > 0.0) { grit = vnoise2(t.p.xz * 95.0) * 0.6 + vnoise2(t.p.xz * 210.0) * 0.4; }
        s.color *= mix(1.0, 0.42 + grit * 1.16, near);
        // 骨材の集まり方のむら。少し離れても、のっぺりした灰色にならない
        let patch_ = vnoise2(t.p.xz * 11.0) * 0.5 + mix(0.5, vnoise2(t.p.xz * 29.0), 1.0 - smoothstep(0.008, 0.018, max(length(t.dx), length(t.dy)))) * 0.5;
        s.color *= mix(0.8, 1.12, smoothstep(0.2, 0.75, patch_));
        s.ao *= mix(1.0, smoothstep(0.1, 0.5, grit) * 0.4 + 0.6, near);
        s.rough = clamp(0.95 - grit * 0.25 * near, 0.6, 1.0);
    }
    if (kind == 4u && t.dist < 120.0) {
        // 砂利の置き場についた、重機とダンプの轍。何本かの大きな弧に沿って2本ずつ
        const CA = array<f32, 3>(0.93937271, 0.09067162, -0.86200084);
        const SA = array<f32, 3>(0.34289781, 0.99588084, 0.50690685);
        var rut = 0.0;
        for (var k = 0; k < 3; k++) {
            let q = vec2(t.p.x * CA[k] + t.p.z * SA[k], t.p.z * CA[k] - t.p.x * SA[k]);
            let w = q.y + (vnoise2(vec2(q.x * 0.035, f32(k) * 9.0)) - 0.5) * 22.0;
            let lane = floor(w / 7.0);
            let x = abs(w - (lane + 0.5) * 7.0);
            let band = smoothstep(0.3, 0.2, abs(x - 0.95));
            if (band > 0.0) {
                let on = step(0.45, hash21(vec2(lane, f32(k) + 5.0))) * smoothstep(0.35, 0.6, vnoise2(vec2(q.x * 0.09, lane)));
                // 溝のある踏み跡
                let lug = 0.75 + 0.25 * sin(q.x * 21.0 + sign(w - (lane + 0.5) * 7.0) * 1.5 + x * 9.0);
                rut = max(rut, band * on * lug);
            }
        }
        s.color *= mix(vec3(1.0), vec3(0.6, 0.56, 0.5), rut);
        s.normal *= 1.0 - rut * 0.35;
        s.height -= rut * 0.2;
        // 手のひらほどの尺度の細かい粒。近くでは1粒ずつ、離れるとざらつきとして見える
        let close = 1.0 - smoothstep(18.0, 48.0, t.dist);
        if (close > 0.0) {
            let q = fine(3u, t, 0.52);
            s.color *= mix(1.0, pow(q.k, 1.5) * mix(0.7, 1.12, smoothstep(-0.16, 0.1, q.h)), close);
            s.normal += q.n * 0.8 * close;
        }
        // 粒の間は、泥がたまって暗い
        s.color *= mix(0.72, 1.1, smoothstep(0.2, 0.62, s.height + rut * 0.2));
        // 油と泥のしみ
        let stain = fbm2(t.p.xz * 0.23 + 33.0) * 0.6 + fbm2(vec2(t.p.x * 0.8 + t.p.z * 0.6, t.p.z * 0.8 - t.p.x * 0.6) * 0.71) * 0.4;
        s.color *= mix(0.62, 1.04, smoothstep(0.36, 0.56, stain));
    }
    if (kind == 2u || kind == 3u) {
        // 斜面をすべり落ちた筋、湿ってまだらな土、散らばった石
        let steep = smoothstep(0.96, 0.75, t.n.y);
        let run = fbm3(t.p * vec3(1.1, 0.16, 1.1)) * 0.6 + vnoise3(t.p * 0.6 + 3.0) * 0.4;
        s.color *= mix(1.0, mix(0.42, 1.12, smoothstep(0.34, 0.64, run)), 0.35 + 0.65 * steep);
        if (steep > 0.0 && t.dist < 120.0) {
            let c = vnoise3(t.p * 2.6) * 0.5 + vnoise3(t.p * 6.3) * 0.5;
            let stone = smoothstep(0.6, 0.66, c) * steep * smoothstep(120.0, 80.0, t.dist);
            s.color = mix(s.color, vec3(0.15, 0.138, 0.122) * mix(0.6, 1.3, vnoise3(t.p * 9.0)), stone * 0.8);
            s.ao *= 1.0 - smoothstep(0.52, 0.6, c) * (1.0 - stone) * steep * 0.6;
        }
    }
    if (kind == 8u) {
        if (st.rock == 2u) { s.rough = max(s.rough, 0.55); }
        // 岩の絵を、手のひら大と、身の丈より大きい尺度でも重ねる。遠くでも近くでも、割れ目と欠けが見える
        let close = 1.0 - smoothstep(9.0, 18.0, t.dist);
        if (close > 0.0) {
            let q = fine(select(st.rock, 0u, st.rock == 1u), t, 0.62);
            s.color *= mix(1.0, pow(q.k, 1.6), close);
            s.normal += q.n * 0.75 * close;
            s.ao *= 1.0 - saturate(-q.h * 1.6) * 0.5 * close;
        }
        let wide_ = smoothstep(9.0, 18.0, t.dist) * (1.0 - smoothstep(110.0, 190.0, t.dist));
        if (wide_ > 0.0) {
            let q = fine(1u, t, 7.4);
            s.color *= mix(1.0, pow(q.k, 1.5), 0.85 * wide_);
            s.normal += q.n * 0.9 * wide_;
            s.ao *= 1.0 - saturate(-q.h * 2.0) * 0.55 * wide_;
        }
        s.color *= mix(0.76, 1.44, smoothstep(0.15, 0.65, s.height));
        // 大小のかたまりに割れた、角のある面
        let far = 1.0 - smoothstep(60.0, 130.0, t.dist);
        if (far > 0.0) {
            let soft = select(1.0, 0.55, st.rock == 3u) * far;
            let big = joints(t.p, 1.7, 3.0, t.dist < 45.0);
            let near = 1.0 - smoothstep(14.0, 32.0, t.dist);
            var small = Block(vec3(0.0), 1.0, 0.5);
            if (near > 0.0) { small = joints(t.p, 0.46, 19.0, true); }
            // 風化した面では角が丸く、苔の下では割れ目が見えない
            let worn = mix(0.42, 1.0, fresh) * mix(0.45, 1.0, smoothstep(75.0, 20.0, t.dist));
            // かたまりの縁は割れ目へ向かって丸い。丸めないと、面の境目が切り貼りに見える
            s.normal += (big.tilt * 0.55 * smoothstep(0.0, 0.3, big.edge) + small.tilt * 0.4 * near * smoothstep(0.0, 0.09, small.edge)) * soft * worn;
            // 大きなえぐれと張り出し
            // 地層に沿って横に長い棚と、縦の割れ
            // むらの格子が世界の軸とそろうと、点が縦横に並んで見える。軸を傾けておく
            let o = vec3(dot(t.p, vec3(0.8, 0.36, 0.48)), dot(t.p, vec3(-0.6, 0.48, 0.64)), dot(t.p, vec3(0.0, -0.8, 0.6)));
            let bulge = fbm3(o * vec3(0.33, 0.47, 0.4)) * 1.3 + vnoise3(o * 0.21 + 5.0) * 0.4;
            let macro_ = mix(0.25, 0.42, smoothstep(12.0, 45.0, t.dist));
            s.normal += clamp(relief(t.p, t.n, bulge), vec3(-0.6), vec3(0.6)) * soft * macro_;
            s.color *= mix(1.0, mix(0.62, 1.12, smoothstep(0.5, 1.2, bulge)), macro_);
            s.color *= mix(1.0, (0.84 + big.tone * 0.28) * mix(1.0, 0.88 + small.tone * 0.24, near), worn);
            // 割れ目が開いて見えるのは一部で、遠くでは見えない
            var open_ = smoothstep(45.0, 14.0, t.dist);
            if (open_ > 0.0) { open_ *= smoothstep(0.42, 0.72, vnoise3(t.p * 1.1 + 13.0)); }
            let gap = open_ * max(smoothstep(0.06, 0.0, big.edge), smoothstep(0.022, 0.004, small.edge) * 0.65 * near) * soft;
            s.color *= 1.0 - gap * 0.55;
            s.ao *= 1.0 - gap * 0.7;
            s.sun *= 1.0 - gap * 0.6;
        }
        s.color *= 1.0 - st.seam * 0.45;
        s.ao *= 1.0 - st.seam * 0.3;
        // 掘りたての面は明るく、古い面は苔と汚れで暗い
        let old = 1.0 - fresh;
        if (old > 0.01) {
            // 長く雨風にさらされた面は、どの地層も灰色の汚れをかぶって、層の色のちがいが薄れる
            s.color = mix(s.color, vec3(0.13, 0.122, 0.108) * (0.45 + 1.1 * s.height), old * 0.5);
            s.color *= mix(1.0, mix(0.5, 0.95, fbm3(vec3(dot(t.p, vec3(0.8, 0.12, 0.48)), t.p.y * 0.3 + t.p.x * 0.17, dot(t.p, vec3(-0.5, 0.2, 0.7))) * 0.8)), old);
            // 雨水の通り道は、黒い筋になって残る
            let steep = smoothstep(0.8, 0.45, t.n.y);
            if (steep > 0.0) {
                let run = fbm3(t.p * vec3(0.9, 0.09, 0.9) + 7.0) * 0.62 + vnoise3(t.p * vec3(5.0, 0.35, 5.0)) * 0.38;
                s.color *= 1.0 - 0.5 * old * steep * smoothstep(0.5, 0.68, run);
            }
            let moss = old * smoothstep(0.5, 0.72, fbm3(t.p * 0.45 + 40.0) * 0.75 + vnoise3(t.p * 5.0) * 0.14 + t.n.y * 0.32);
            // 苔は岩のくぼみから広がり、縁は絵の凹凸に沿ってぎざぎざになる
            // 粒の間から点々と広がるので、広い苔でも、すき間に岩が見える
            var clump = 0.5;
            if (moss > 0.0) { clump = vnoise3(t.p * 5.3) * 0.42 + mix(0.5, vnoise3(t.p * 15.0), smoothstep(90.0, 50.0, t.dist)) * 0.33 + mix(0.5, vnoise3(t.p * 43.0), smoothstep(34.0, 16.0, t.dist)) * 0.25; }
            let crisp = smoothstep(0.52, 0.6, clump + (moss - 0.62) * 0.42 - (s.height - 0.45) * 0.45) * smoothstep(0.0, 0.25, moss);
            if (crisp > 0.0) {
                s.color = mix(s.color, mix(vec3(0.02, 0.028, 0.009), vec3(0.075, 0.08, 0.024), clump) * (0.5 + s.height), crisp * 0.8);
            }
        }
    }
    return s;
}

fn in_pave(kinds: array<u32, 4>, part: array<f32, 4>) -> f32 {
    return select(0.0, part[3], kinds[3] == 10u);
}

// 履帯の跡。まわりの4マスがそれぞれ描く板の模様を混ぜる。
const SHOE = 0.172;
fn paint_tracks(s0: Surface, p: vec3<f32>, soft: f32, fw: f32) -> Surface {
    var s = s0;
    let g = p.xz * CELLS_PER_M;
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    let m = vec2<i32>(textureDimensions(tracks)) - 1;
    var dip = 0.0;
    var on = 0.0;
    var tilt = vec2(0.0);
    for (var j = 0; j < 4; j++) {
        let o = vec2(j % 2, j / 2);
        let c = textureLoad(tracks, clamp(i + o, vec2(0), m), 0);
        if (c.a < 0.5) { continue; }
        let w = mix(1.0 - f.x, f.x, f32(o.x)) * mix(1.0 - f.y, f.y, f32(o.y));
        let a = (c.r * 255.0 + 0.5) / 256.0 * 6.28319;
        let dir = vec2(cos(a), sin(a));
        let d = (g - vec2<f32>(i + o)) / CELLS_PER_M;
        let lat = (c.b * 2.0 - 1.0) * 0.5 + dot(d, vec2(-dir.y, dir.x));
        let at = fract(c.g * 255.0 / 256.0 + dot(d, dir) / SHOE) - 0.5;
        let k = w * smoothstep(0.29, 0.25, abs(lat) + (s0.height - 0.5) * 0.04);
        on += k;
        // 板の爪が食い込んだ細い溝と、その手前の盛り上がり
        let q = at * SHOE;
        dip += k * (smoothstep(0.034, 0.012, abs(q)) - 0.35 * smoothstep(0.03, 0.0, abs(abs(q) - 0.05)));
        tilt += dir * k * sign(q) * smoothstep(0.012, 0.022, abs(q)) * smoothstep(0.042, 0.03, abs(q));
        tilt += vec2(-dir.y, dir.x) * w * sign(lat) * smoothstep(0.05, 0.0, abs(abs(lat) - 0.265)) * 0.8;
    }
    let near = (1.0 - smoothstep(0.02, 0.07, fw)) * soft;
    s.normal = s.normal * (1.0 - on * 0.45 * soft) - vec3(tilt.x, 0.0, tilt.y) * 0.75 * near;
    s.color *= mix(1.0, 0.86, on * soft) * (1.0 - max(dip, 0.0) * 0.42 * near);
    s.ao *= 1.0 - max(dip, 0.0) * 0.5 * near;
    return s;
}

// 日に焼けた舗装の色
const DULL = vec3(0.5, 0.535, 0.59);

// 路面の線。25cmごとの表を補間するので、マスの形は見えない。
fn paint_lines(s0: Surface, p: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>) -> Surface {
    var s = s0;
    let g = p.xz * CELLS_PER_M;
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    let m = vec2<i32>(textureDimensions(lines)) - 1;
    let a = textureLoad(lines, clamp(i, vec2(0), m), 0);
    let b = textureLoad(lines, clamp(i + vec2(1, 0), vec2(0), m), 0);
    let c = textureLoad(lines, clamp(i + vec2(0, 1), vec2(0), m), 0);
    let d = textureLoad(lines, clamp(i + vec2(1, 1), vec2(0), m), 0);
    let how = floor(a.b / 16.0);
    let away = max(length(dx.xz), length(dy.xz));
    // 線の種類や道が変わる境目では引かない
    if (how < 0.5 || min(b.b, min(c.b, d.b)) < 16.0 || max(max(abs(a.g - b.g), abs(a.g - c.g)), abs(a.g - d.g)) > 1.5) {
        // 線の表がない所も、同じ色あせた舗装にする。そのままだと、そこだけ明るい
        s.color *= DULL;
        return s;
    }
    let wide = fbm2(p.xz * 0.35);
    let near = 1.0 - smoothstep(0.012, 0.05, away);
    let v = mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
    let edge = v.b - how * 16.0;
    // 塗ったかどうかは、いちばん近いマスで決める
    let paint = textureLoad(lines, clamp(vec2<i32>(round(g)), vec2(0), m), 0).a;
    let done = u32(floor(paint));
    // 古び具合。0 = 敷きたて
    let age = saturate((1.0 - saturate(fract(paint) / 0.98)) * 2.6);
    {
        // 傷んでいるのは一部の区間だけ。田舎の道でも、多くは色あせただけのきれいな舗装
        let part_ = v.g / 48.0;
        let worn_out = how > 3.5;
        let bad = select(0.0, smoothstep(0.18, 0.5, fbm2(p.xz * 0.16 + 40.0)) * 0.6 + 0.4, worn_out) + select(1.0, 0.0, worn_out) * step(0.8, hash21(vec2(floor(part_), 21.0))) * smoothstep(0.0, 0.12, fract(part_)) * smoothstep(1.0, 0.88, fract(part_)) * age;
        // 敷きたては黒く、日に焼けて灰色になる
        s.color *= mix(vec3(0.42, 0.435, 0.46), DULL, age) * mix(0.93, 1.06, wide);
        s.normal *= mix(0.45, 1.0, age);
        // わだち：車輪の通るところは骨材がすり減ってなめらかになり、まん中には油のしみが残る
        let mid = select(0.0, edge * 0.5 * sign(v.r), how > 1.5 && how < 3.5);
        let in_lane = abs(v.r - mid) + (wide - 0.5) * 0.3;
        let rut = smoothstep(0.42, 0.12, abs(in_lane - 0.82));
        s.color *= mix(1.0, 1.07, rut * age) * (1.0 - smoothstep(0.35, 0.0, in_lane) * 0.08 * age);
        s.normal *= 1.0 - rut * 0.35;
        // 補修のあと：四角く敷き直した、色の濃い所
        let cell = floor(v.g / 17.0);
        let r1 = hash21(vec2(cell, 5.0));
        let patchy = step(mix(0.93, 0.5, step(0.01, bad)), fract(r1 * 13.7)) * age;
        if (patchy > 0.0) {
            let box = vec2(v.r - (r1 * 2.0 - 1.0) * edge * 0.6, (fract(v.g / 17.0) - 0.5) * 17.0);
            let half_ = vec2(0.6 + r1 * 0.7, 1.2 + fract(r1 * 7.3) * 2.2);
            let inside = max(abs(box.x) - half_.x, abs(box.y) - half_.y) + (vnoise2(p.xz * 5.0) - 0.5) * 0.05;
            s.color *= 1.0 - smoothstep(0.02, -0.02, inside) * 0.3 * patchy;
            s.color *= 1.0 - smoothstep(0.03 + away, 0.0, abs(inside)) * 0.5 * patchy * near;
        }
        // ひび：縦に走るもの、横に渡るもの、わだちの上の細かい網目
        if (bad > 0.01) {
        let wob = (fbm2(p.xz * 1.1) - 0.5) * 1.3 + (vnoise2(p.xz * 7.0) - 0.5) * 0.12;
        let long_ = abs(v.r - mid - 1.45 * sign(hash21(vec2(floor(v.g / 23.0), 3.0)) - 0.5) + wob * 0.6);
        let along = abs((fract(v.g / 11.0 + 0.3) - 0.5) * 11.0 + wob * 1.5 + v.r * 0.2);
        var crack = smoothstep(0.011 + away, 0.002, long_) * smoothstep(0.45, 0.6, vnoise2(vec2(v.g * 0.21, 8.0)));
        crack = max(crack, smoothstep(0.012 + away, 0.002, along) * step(0.45, hash21(vec2(floor(v.g / 11.0 + 0.3), 9.0))));
        let tired = smoothstep(0.5, 0.68, fbm2(p.xz * 0.42 + 70.0)) * smoothstep(0.3, 0.75, rut + 0.2);
        if (tired * bad * near > 0.02) {
            let q = p.xz * 5.2 + vec2(vnoise2(p.xz * 6.0), vnoise2(p.xz * 6.0 + 9.0)) * 0.9;
            let i2 = floor(q);
            var a1 = 9.0;
            var a2 = 9.0;
            for (var k = 0; k < 9; k++) {
                let o = vec2(f32(k % 3 - 1), f32(k / 3 - 1));
                let d2 = length(o + vec2(hash21(i2 + o), hash21(i2 + o + 51.0)) - fract(q));
                if (d2 < a1) { a2 = a1; a1 = d2; } else { a2 = min(a2, d2); }
            }
            crack = max(crack, smoothstep(0.07 + away * 5.0, 0.0, a2 - a1) * tired);
        }
        let split = crack * bad * min(1.0, 0.012 / (away + 0.004));
        s.color *= 1.0 - split * 0.72;
        s.ao *= 1.0 - split * 0.5;
        }
        // 使われなくなった旧道：わだちのほかはコケと落ち葉に覆われ、ひびから草が出る
        if (worn_out) {
            let wide2 = fbm2(p.xz * 1.7 + 13.0);
            let off = saturate(abs(abs(v.r) - 0.72) * 1.9 - 0.35);
            let near_edge = smoothstep(0.75, 0.05, edge + 0.24 - abs(v.r));
            let moss = smoothstep(0.42, 0.62, wide2 * 0.7 + fbm2(p.xz * 7.0) * 0.3 + off * 0.16 + near_edge * 0.2 - rut * 0.14);
            let nap = vnoise2(p.xz * 60.0) * 0.5 + vnoise2(p.xz * 23.0) * 0.5;
            s.color = mix(s.color, vec3(0.055, 0.075, 0.022) * (0.55 + nap * 0.9), moss * 0.85);
            s.rough = mix(s.rough, 0.96, moss);
            // 落ち葉と土の吹きだまり
            let drift = smoothstep(0.5, 0.75, fbm2(p.xz * 0.9 + 91.0) + near_edge * 0.34 - rut * 0.1);
            let leaf = vnoise2(p.xz * 27.0 + 5.0);
            s.color = mix(s.color, mix(vec3(0.075, 0.045, 0.024), vec3(0.17, 0.1, 0.045), leaf) * (0.7 + nap * 0.5), drift * 0.8);
            s.color *= mix(0.72, 1.0, smoothstep(0.3, 0.6, fbm2(p.xz * 0.5 + 7.0)));
        }
        // 道の端の土ぼこり
        let rim = edge + 0.24 - abs(v.r);
        let sand = smoothstep(0.7, 0.0, rim + (wide - 0.5) * 0.9 + (vnoise2(p.xz * 9.0) - 0.5) * 0.25) * age;
        s.color = mix(s.color, vec3(0.2, 0.165, 0.12) * (0.6 + s.height * 0.6), sand * 0.6);
    }
    // 遠くでは細い線をぼかして、ちらつきを防ぐ
    let w = 0.075;
    let fw = max(max(length(dx.xz), length(dy.xz)) * 0.6, 0.006);
    let thin = min(1.0, w / fw);
    let side = abs(abs(v.r) - edge);
    let sided = f32((done & select(4u, 1u, v.r < 0.0)) != 0u);
    let mided = f32((done & 2u) != 0u);
    // まだ引いていない所には、墨出しの細い線を点々と見せる
    let guide = max(step(side, 0.4) * (1.0 - sided) * (1.0 - smoothstep(0.008, 0.008 + fw, side)), select(0.0, (1.0 - mided) * (1.0 - smoothstep(0.008, 0.008 + fw, abs(v.r))), how > 1.5))
        * step(0.4, fract(v.g * 1.0)) * min(1.0, 0.012 / fw) * step(fract(paint / 8.0) * 8.0, 6.99);
    // 締め固める前の舗装は、粒が立って黒くつやがある。ローラーが通ると、なめらかになる
    let loose_ = (1.0 - f32((done & 8u) != 0u)) * (1.0 - smoothstep(edge + 0.2, edge + 0.6, abs(v.r)));
    if (loose_ > 0.0) {
        let grit = fbm2(p.xz * 19.0);
        s.color = mix(s.color, vec3(0.018, 0.018, 0.019) + grit * grit * 0.05, loose_ * 0.85 * (1.0 - age));
        s.rough = mix(s.rough, 0.5 + grit * 0.35, loose_);
        s.normal += vec3(grit - 0.5, 0.0, fbm2(p.xz * 19.0 + 31.0) - 0.5) * loose_ * 0.55 * (1.0 - smoothstep(0.02, 0.09, fw));
    }
    s.color = mix(s.color, vec3(0.62, 0.16, 0.1), guide * 0.85);
    // 線の縁は、骨材の凹凸でわずかにぎざぎざになる
    var nib = 0.0;
    if (near > 0.0 && sided > 0.0 && abs(side - w) < fw + 0.04) {
        nib = ((vnoise2(p.xz * 46.0) - 0.5) * 0.022 + (vnoise2(p.xz * 11.0) - 0.5) * 0.012) * near;
    }
    var k = select(sided, 0.0, how > 3.5) * (1.0 - smoothstep(max(w - fw, 0.0), w + fw, side + nib)) * mix(thin, 1.0, 0.25);
    var color = vec3(0.7, 0.7, 0.67);
    if (how > 1.5 && how < 3.5) {
        var mid = mided * (1.0 - smoothstep(max(w - fw, 0.0), w + fw, abs(v.r))) * mix(thin, 1.0, 0.25);
        if (how < 2.5) {
            let t = abs(fract(v.g / 10.0) - 0.5) * 10.0;
            mid *= smoothstep(2.5 - fw, 2.5 + fw, t);
        } else {
            color = mix(color, vec3(0.72, 0.3, 0.03), step(abs(v.r), side));
        }
        k = max(k, mid);
    }
    // 古い線は、車に踏まれてかすれる
    // はげるのは、石の角と、よく踏まれる所から
    if (k > 0.0) {
        if (age > 0.0) {
            let grain = vnoise2(p.xz * 95.0) * 0.6 + vnoise2(p.xz * 38.0) * 0.4;
            let worn = fbm2(p.xz * 2.3) * 0.62 + grain * mix(0.2, 0.5, near) + fbm2(p.xz * 9.0) * 0.2;
            k *= mix(1.0, smoothstep(0.2, 0.48, worn), age);
        }
        s.color = mix(s.color, color * mix(vec3(1.0), vec3(0.86, 0.85, 0.82) * mix(0.85, 1.08, wide), age), k * 0.95);
        s.rough = mix(s.rough, 0.55, k);
        s.normal *= 1.0 - k * 0.4;
    }
    return s;
}

// 道の端までの距離と、古び具合
fn road_edge(xz: vec2<f32>) -> vec2<f32> {
    let g = xz * CELLS_PER_M;
    let i = vec2<i32>(floor(g));
    let f = g - floor(g);
    let m = vec2<i32>(textureDimensions(lines)) - 1;
    let a = textureLoad(lines, clamp(i, vec2(0), m), 0);
    let b = textureLoad(lines, clamp(i + vec2(1, 0), vec2(0), m), 0);
    let c = textureLoad(lines, clamp(i + vec2(0, 1), vec2(0), m), 0);
    let d = textureLoad(lines, clamp(i + vec2(1, 1), vec2(0), m), 0);
    if (min(min(a.b, b.b), min(c.b, d.b)) < 16.0) { return vec2(9.0, 0.0); }
    let v = mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
    return vec2(v.b - floor(a.b / 16.0) * 16.0 + 0.24 - abs(v.r), saturate((1.0 - saturate(fract(a.a) / 0.98)) * 2.6));
}

// 覆工と法枠のコンクリート。`uv` = 進んだ距離と、床から測った長さ、`tone` = 0 覆工、0.5 監査廊、1 法枠
fn concrete(s0: Surface, uv: vec2<f32>, tone: f32, born: f32, p: vec3<f32>, near: f32) -> Surface {
    var s = s0;
    let dx = vec2(dpdx(uv.x), -dpdx(uv.y)) / 2.71 * exp2(view.mip_bias);
    let dy = vec2(dpdy(uv.x), -dpdy(uv.y)) / 2.71 * exp2(view.mip_bias);
    // 流したばかりのコンクリートは、暗くつやがある。むらになりながら、上から乾いていく
    var damp = 0.0;
    if (born < -1.5) { damp = 1.0; }
    else if (born >= 0.0 && globals.time >= born) {
        let age = (globals.time - born) / 70.0;
        // 大きな面ごとに、ゆっくり色が抜ける。足元ほど遅い
        damp = 1.0 - smoothstep(-0.3, 0.3, age * 1.3 - 0.3 - 0.45 * fbm3(p * vec3(0.16, 0.1, 0.16)) - saturate(1.0 - uv.y * 0.3) * 0.2);
    }
    if (tone > 0.75) {
        // 打ち継ぎの目地（およそ3mごと）と、型枠の板の筋
        let j = abs(fract(uv.x / 3.2 + 0.5) - 0.5) * 3.2;
        s.color *= 1.0 - smoothstep(0.022, 0.008, j) * 0.8 * near;
        s.ao *= 1.0 - smoothstep(0.03, 0.008, j) * 0.6 * near;
        // 雨だれの黒い筋。上の端と目地から始まり、下へ細くなる
        let side = p.x * 0.83 + p.z * 1.13;
        let streak = fbm2(vec2(side * 3.4, p.y * 0.35)) * 0.65 + vnoise2(vec2(side * 13.0, p.y * 0.8)) * 0.35;
        s.color *= mix(1.0, 0.33, smoothstep(0.42, 0.68, streak + smoothstep(0.35, 0.0, j) * 0.14));
        s.color *= mix(vec3(1.0), vec3(0.95, 0.87, 0.75), smoothstep(0.35, 0.65, fbm3(p * 1.1 + 8.0)));
        // 苔と地衣は、まだらに広がる
        let damp_ = fbm3(p * 0.8 + 3.0) * 0.6 + fbm3(p * 4.5) * 0.4;
        s.color = mix(s.color, vec3(0.062, 0.078, 0.03) * (0.5 + s.height), smoothstep(0.5, 0.64, damp_) * 0.75);
        return s;
    }
    if (tone > 0.35 && tone < 0.45) {
        // 天井の配線を通す、亜鉛めっきの管
        s.color = vec3(0.075, 0.07, 0.064) * mix(0.55, 1.1, fbm2(vec2(uv.x * 3.0, uv.y * 20.0)));
        // 1.5mごとの留め金と、そこから出た錆
        s.color = mix(s.color, vec3(0.05, 0.024, 0.012), smoothstep(0.09, 0.03, abs(fract(uv.x / 1.5) - 0.5) * 1.5));
        s.normal = vec3(0.0);
        s.rough = 0.55;
        s.ao = 1.0;
        return s;
    }
    if (tone > 0.25) {
        // わきの段とふた。1mごとのふたの継ぎ目と、壁ぎわにたまった砂ぼこり
        let u = uv / 1.9;
        let a = textureSampleGrad(tex_a, tex_samp, u, 18u, dx * vec2(1.43, -1.43), dy * vec2(1.43, -1.43));
        let b = textureSampleGrad(tex_b, tex_samp, u, 18u, dx * vec2(1.43, -1.43), dy * vec2(1.43, -1.43));
        let lid = abs(fract(uv.x) - 0.5);
        let dust = smoothstep(0.35, 0.7, fbm2(p.xz * 1.7)) * 0.6 + vnoise2(p.xz * 31.0) * 0.4;
        s.color = a.rgb * mix(0.72, 1.08, hash21(vec2(floor(uv.x + 0.5), 4.0)) * 0.5 + 0.5 * dust);
        s.color = mix(s.color, vec3(0.105, 0.085, 0.06) * (0.6 + a.a * 0.8), smoothstep(0.45, 0.85, dust) * 0.55);
        s.color *= 1.0 - smoothstep(0.488, 0.496, lid) * 0.75 * near;
        s.height = a.a;
        s.rough = 0.85;
        s.ao = 1.0;
        s.sun = 1.0;
        s.normal = (b.rgr * 2.0 - 1.0) * 0.12;
        return soak(s, damp);
    }
    // 型枠1つ（10.5m）ごとに打ち継ぐ。絵の始まりも型枠ごとにずらすので、同じ模様が並ばない
    let span = floor(uv.x / 10.5 + 0.5);
    let q0 = vec2(uv.x, -uv.y) / 2.71 + vec2(hash21(vec2(span, 3.0)), hash21(vec2(span, 8.0)));
    let a = textureSampleGrad(tex_a, tex_samp, q0, 18u, dx, dy);
    let b = textureSampleGrad(tex_b, tex_samp, q0, 18u, dx, dy);
    s.color = mix(vec3(0.235, 0.22, 0.178), a.rgb, 1.15) * vec3(1.06, 1.04, 1.07);
    s.height = a.a;
    s.rough = max(b.b, 0.6);
    s.ao = mix(1.0, b.a, 0.8);
    s.sun = 1.0;
    // 板の継ぎ目の、わずかな段
    let bump = b.rg * 2.0 - 1.0;
    s.normal = vec3(bump.x * 0.25, bump.y * 0.35, bump.x * 0.25);
    // 打ち継ぎの目地と、板のつなぎ目
    let j = abs(fract(uv.x / 10.5 + 0.5) - 0.5) * 10.5;
    let q = abs(fract(uv.x / 1.5 + 0.5) - 0.5) * 1.5;
    let r = abs(fract((uv.y - 2.1) / 1.355 + 0.5) - 0.5) * 1.355;
    s.color *= 1.0 - smoothstep(0.035, 0.012, j) * 0.8;
    s.color *= 1.0 - max(smoothstep(0.012, 0.004, q), smoothstep(0.012, 0.004, r)) * 0.35 * near;
    s.color *= mix(0.86, 1.08, hash21(floor(vec2(uv.x / 1.5, (uv.y - 2.1) / 1.355 + 9.0) + 0.5)));
    // 水は目地と天井のひびからしみ出し、壁を伝って落ちる。通り道は黒く、乾いた縁には石灰が白く残る
    let h = min(uv.y, 2.0 * 2.1 + 3.45 * 3.1416 - uv.y);
    let sway = (fbm2(uv * vec2(0.8, 0.55) + 61.0) - 0.5) * 0.9;
    let run = fbm2(vec2((uv.x + sway) * 2.3, uv.y * 0.24)) * 0.52 + vnoise2(vec2((uv.x + sway * 0.4) * 11.0, uv.y * 0.7)) * 0.26 + fbm2(uv * vec2(1.1, 0.9) + 29.0) * 0.22;
    let begin = smoothstep(1.1, 0.0, j) * 0.17 + smoothstep(0.55, 0.75, fbm2(vec2(uv.x * 0.31 + 5.0, span))) * 0.08;
    let wet_ = smoothstep(0.55, 0.74, run + begin) * mix(0.45, 1.0, hash21(vec2(span, 31.0)));
    s.color *= mix(vec3(1.0), vec3(0.4, 0.375, 0.33), wet_);
    s.rough = mix(s.rough, 0.42, wet_);
    let lime = smoothstep(0.5, 0.56, run + begin) * (1.0 - smoothstep(0.56, 0.62, run + begin)) * smoothstep(0.45, 0.7, fbm2(vec2(uv.x * 0.9 + 40.0, uv.y * 0.4)));
    s.color = mix(s.color, vec3(0.5, 0.485, 0.44), lime * 0.22);
    // 型枠の真ん中あたりを横切る、細い収縮ひび。ないところも多い
    let crack = abs(uv.x - (span + (hash21(vec2(span, 12.0)) - 0.5) * 0.4) * 10.5 + (fbm2(vec2(uv.y * 0.7, span)) - 0.5) * 1.6 + (vnoise2(vec2(uv.y * 6.0, span)) - 0.5) * 0.09);
    let split = step(0.45, hash21(vec2(span, 44.0))) * smoothstep(0.4, 0.55, vnoise2(vec2(uv.y * 0.45, span + 5.0)));
    s.color *= 1.0 - (smoothstep(0.009, 0.002, crack) * 0.7 * near + smoothstep(0.16, 0.0, crack) * 0.2) * split;
    // 広い範囲の、乾きむら
    s.color *= mix(0.7, 1.14, smoothstep(0.3, 0.68, fbm2(uv * vec2(0.42, 0.5) + 17.0)));
    // 足元のはねた汚れと、天井の排気の黒ずみ
    s.color *= mix(vec3(0.5, 0.47, 0.41), vec3(1.0), smoothstep(0.05, 1.1, h + (fbm2(uv * 2.0) - 0.5) * 0.9));
    s.color *= mix(1.0, 0.72, smoothstep(4.6, 7.4, h + (fbm2(uv * 0.6 + 3.0) - 0.5) * 1.6));
    return soak(s, damp);
}
fn soak(s0: Surface, damp: f32) -> Surface {
    var s = s0;
    s.color *= mix(vec3(1.0), vec3(0.5, 0.51, 0.53), damp);
    s.rough = mix(s.rough, 0.24, damp * 0.85);
    return s;
}

// 切羽に映す、トンネルの形の光の線。壁では、削り足りない所を朱色、掘りすぎた所を青の点で知らせる。
fn laser(p: vec3<f32>, n: vec3<f32>, fw: f32) -> vec3<f32> {
    let f = P.laser_dir.xyz;
    let v = p - P.laser.xyz;
    let z = dot(v, f);
    if (P.laser.w < 0.5 || z < -1.0 || z > P.laser_dir.w) { return vec3(0.0); }
    let r = normalize(cross(f, vec3(0.0, 1.0, 0.0)));
    let up = cross(r, f);
    let x = dot(v, r);
    let y = dot(v, up);
    if (P.laser.w > 1.5) {
        // 崖の道：床の幅と、山側の斜面の線。まだ切れていない所を朱色の点で示す
        let wall = x - 3.35 - max(y, 0.0) * 0.32;
        let w = max(0.02, fw * 0.9);
        let fade = 1.0 - smoothstep(P.laser_dir.w * 0.55, P.laser_dir.w, z);
        let face = smoothstep(w * 1.6, w * 0.5, abs(wall)) * step(-0.2, y) * step(y, 9.0);
        let ends = smoothstep(w * 1.6, w * 0.5, abs(x + 2.9)) * step(abs(y), 1.2);
        let floor_ = smoothstep(w * 1.6, w * 0.5, abs(y)) * step(-2.9, x) * step(wall, 0.0) * step(n.y, 0.93);
        var k = vec3(0.12, 1.0, 0.35) * min(face + ends + floor_, 1.0) * min(1.0, 0.03 / w + 0.35);
        let q = abs(fract(vec2(z, y) * 2.0) - 0.5) / 2.0;
        k += vec3(1.0, 0.25, 0.05) * smoothstep(0.05 + fw, 0.03, length(q)) * step(0.35, y) * step(wall, -0.25) * step(-2.9, x) * step(z, 8.0) * min(1.0, 0.05 / (fw + 0.02));
        return k * fade;
    }
    // 型枠より 35cm 外側
    let R = 3.8;
    let S = 2.1;
    let d = select(abs(x) - R, length(vec2(x, y - S)) - R, y > S);
    if (y < 0.12 || abs(d) > 2.6) { return vec3(0.0); }
    let facing = abs(dot(n, f));
    let fade = 1.0 - smoothstep(P.laser_dir.w * 0.6, P.laser_dir.w, z);
    let w = max(0.016, fw * 0.9);
    // 正面の岩に映る線と、真ん中の印
    let line = smoothstep(w * 1.6, w * 0.5, abs(d)) + smoothstep(w * 1.6, w * 0.5, abs(x)) * step(abs(y - S), 0.35) + smoothstep(w * 1.6, w * 0.5, abs(y - S)) * step(abs(x), 0.35);
    var c = vec3(0.12, 1.0, 0.35) * min(line, 1.0) * smoothstep(0.15, 0.4, facing) * min(1.0, 0.03 / w + 0.35);
    // 横の壁。測った点が並ぶ
    let round = select(y, S + atan2(y - S, abs(x)) * R, y > S);
    let q = abs(fract(vec2(z, round) * 3.0) - 0.5) / 3.0;
    let dot_ = smoothstep(0.034 + fw, 0.02, length(q)) * smoothstep(0.75, 0.5, facing) * min(1.0, 0.05 / (fw + 0.02));
    c += vec3(1.0, 0.25, 0.05) * dot_ * smoothstep(-0.12, -0.3, d) * step(z, 6.0);
    c += vec3(0.1, 0.45, 1.0) * dot_ * smoothstep(0.55, 0.85, d) * step(z, 6.0) * 0.7;
    return c * fade;
}

@if(!PREPASS_PIPELINE && !MACRO)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // 深さプリパスで穴の画素はすでに落ちているので、メインパスでは discard を省いて Early-Z を効かせる
@if(HOLED && !DEPTH_PREPASS)
    cut_hole(in.world_position.xz);
    let p = in.world_position.xyz;
    var t: Tri;
    t.p = p;
    // 低い解像度で描いて拡大するので、その分だけ細かい絵を読む
    let finer = exp2(view.mip_bias);
    t.dx = dpdx(p) * finer;
    t.dy = dpdy(p) * finer;
    t.dist = distance(p, view.world_position.xyz);
    t.v = normalize(view.world_position.xyz - p);
    t.l = lights.directional_lights[0].direction_to_light;
    t.deep = 1.0 - smoothstep(9.0, 20.0, t.dist);
    let grain = in.position.xy + 5.588238 * f32(globals.frame_count % 64u);
    t.jit = fract(52.9829189 * fract(dot(grain, vec2(0.06711056, 0.00583715))));

    var geo = normalize(in.world_normal);
    var is_top = 1.0;
@if(!HEIGHTMAP) {
    is_top = smoothstep(0.35, 0.65, in.color.a);
    // 急な斜面では、格子の点が地表の点かどうかが1つおきに変わり、菱形の模様になる。地表からの距離でも確かめる
    if (is_top < 1.0) {
        let gap = abs(p.y - height_lerp(p.xz)) * max(ground_normal(p.xz).y, 0.12);
        is_top = max(is_top, smoothstep(0.34, 0.2, gap) * f32(geo.y > -0.05));
    }
}
@if(LINING) {
    is_top = 0.0;
}
    if (is_top > 0.5) {
        let g = ground_normal(p.xz);
        geo = normalize(mix(geo, g, smoothstep(0.5, 0.9, is_top)));
    }
    t.n = geo;
    // 格子の外では、地表からの深さで空の見え方を見積もる（地表では height_lerp を省略）
    var outside = 1.0;
    if (is_top <= 0.5) {
        outside = 1.0 - smoothstep(0.3, 4.0, height_lerp(p.xz) - p.y);
    }
    let light = cave_light(light_vol, vol_samp, p, geo, P.vol_origin, P.vol_size, outside);
    // 空がまったく見えない坑内では、粒どうしの影を調べない（向きを 0 にすると、影の長さも 0 になる）
    if (light.a < 0.004) { t.l = vec3(0.0); }
    // 絵を貼る向きは、急なところでは三角形そのものの向きで決める。なめらかにした向きのままだと、絵が縦に伸びる
    var face = cross(dpdx(p), dpdy(p));
    face = select(geo, normalize(face + vec3(0.0, 1e-9, 0.0)), dot(face, face) > 1e-16);
    face *= sign(dot(face, geo) + 1e-6);
    var w = pow(abs(normalize(mix(geo, face, smoothstep(0.88, 0.65, face.y) * is_top) + vec3(1e-5))), vec3(5.0));
    t.w = w / (w.x + w.y + w.z);

    var moisture = 0.3;
    var fresh = 1.0;
    var firm = 0.0;
    // 描く種類と、手前のものに重ねる割合
    var kinds = array<u32, 4>(8u, 8u, 8u, 8u);
    var part = array<f32, 4>(1.0, 0.0, 0.0, 0.0);
    var sharp = 0.3;
    if (is_top > 0.5) {
        // まわりの9マスをなめらかな重みで混ぜ、重みの大きい2種類を描く。境目がマスの形にならない
        let g = p.xz * CELLS_PER_M + (vec2(vnoise2(p.xz * 2.3), vnoise2(p.xz * 2.3 + 31.0)) - 0.5) * 1.1
            + (vec2(vnoise2(p.xz * 9.0), vnoise2(p.xz * 9.0 + 17.0)) - 0.5) * 0.5;
        let i = vec2<i32>(round(g));
        let m = vec2<i32>(textureDimensions(cells)) - 1;
        let ic = clamp(i, vec2(0), m);
        let aux_i = textureLoad(cell_aux, ic, 0);
        if (aux_i.g > 0.5) {
            // 周囲3x3全9マスが完全同一かつ吹き付け境界外：1タップで確定（9+33タップを丸ごと省略）
            let c = textureLoad(cells, ic, 0);
            let k0 = select(select(min(c.r, 8u), 9u, c.r == 7u && c.b > 200u), 10u, c.r == 9u);
            kinds[0] = select(k0, 19u - k0, k0 >= 9u);
            kinds[1] = kinds[0];
            part[1] = 0.0;
            moisture = f32(c.g) / 255.0;
            firm = f32(c.b) / 255.0;
            fresh = f32(c.a) / 255.0;
            sharp = 0.22;
        } else {
            let f = g - round(g);
            let wx = vec3(0.5 * (0.5 - f.x) * (0.5 - f.x), 0.75 - f.x * f.x, 0.5 * (0.5 + f.x) * (0.5 + f.x));
            let wz = vec3(0.5 * (0.5 - f.y) * (0.5 - f.y), 0.75 - f.y * f.y, 0.5 * (0.5 + f.y) * (0.5 + f.y));
            var sum = array<f32, 11>();
            moisture = 0.0;
            fresh = 0.0;
            for (var j = 0; j < 9; j++) {
                let c = textureLoad(cells, clamp(i + vec2(j % 3 - 1, j / 3 - 1), vec2(0), m), 0);
                let q = wx[j % 3] * wz[j / 3];
                // 舗装は、敷いた時期で描き分ける
                sum[select(select(min(c.r, 8u), 9u, c.r == 7u && c.b > 200u), 10u, c.r == 9u)] += q;
                moisture += f32(c.g) / 255.0 * q;
                firm += f32(c.b) / 255.0 * q;
                fresh += f32(c.a) / 255.0 * q;
            }
            // 吹き付けた範囲の縁は、事前計算した5x5ガウスぼかしを1タップで読む
            let sp = textureSampleLevel(cell_aux, vol_samp, (g + 0.5) / vec2<f32>(textureDimensions(cell_aux)), 0.0).r;
            if ((sum[10] > 0.001 && sum[10] < 0.999) || (t.dist < 160.0 && sp > 0.002 && sp < 0.998)) {
                let edge = smoothstep(0.0, 0.25, sp) * smoothstep(1.0, 0.75, sp);
                let near = sp + ((fbm3(p * 2.7) - 0.5) * 0.8 + (vnoise3(p * 15.0) - 0.5) * 0.22) * edge;
                let to = smoothstep(0.38, 0.62, near);
                // 吹き付けしかないマスの間では、下の岩が見える
                let had = 1.0 - sum[10];
                for (var k = 0u; k < 10u; k++) { sum[k] *= (1.0 - to) / max(had, 0.001); }
                if (had < 0.001) { sum[8] = 1.0 - to; }
                sum[10] = to;
            }
            var k0 = 0u;
            for (var k = 1u; k < 11u; k++) { if (sum[k] > sum[k0]) { k0 = k; } }
            var k1 = select(0u, 1u, k0 == 0u);
            for (var k = 0u; k < 11u; k++) { if (k != k0 && sum[k] > sum[k1]) { k1 = k; } }
            kinds[0] = select(k0, 19u - k0, k0 >= 9u);
            kinds[1] = select(k1, 19u - k1, k1 >= 9u);
            part[1] = sum[k1] / (sum[k0] + sum[k1]);
            sharp = 0.22;
        }
    } else {
@if(!HEIGHTMAP) {
        // 床は、踏みくだかれたずりと泥でおおわれている
        let bed = smoothstep(0.72, 0.93, geo.y + (fbm3(p * 1.4) - 0.5) * 0.3) * (1.0 - in.color.b);
        kinds[1] = 3u;
        part[1] = max(in.color.g, bed * 0.95);
        kinds[2] = 9u;
        // 吹き付けた範囲の縁は、飛び散った粒でまだらになる
        let raw = in.color.r + ((fbm3(p * 3.1) - 0.5) * 0.7 + (vnoise3(p * 17.0) - 0.5) * 0.3) * smoothstep(0.0, 0.3, in.color.r) * smoothstep(1.0, 0.7, in.color.r);
        part[2] = smoothstep(0.42, 0.58, raw) * (1.0 - bed * 0.9);
        kinds[3] = 10u;
        part[3] = in.color.b;
}
@if(LINING) {
        kinds[0] = 9u;
        part[1] = 0.0;
        part[2] = 0.0;
        part[3] = 0.0;
}
    }
    let loose = select(0.0, smoothstep(0.3, 0.7, fresh), is_top > 0.5);
    // 上の層にすっかり隠れる層と、下の層に負けて見えない層は、絵を読まない（轍の深さ 0.2 の分、高さの差は 1.2 まである）
    let least = max(unseen(sharp, 1.2), select(0.0, 0.3, t.dist > 150.0));
    var first = 0;
    for (var j = 1; j < 4; j++) { if (part[j] >= 1.0 - unseen(sharp, 1.2)) { first = j; } }
    var st: Strata;
    if ((kinds[0] == 8u && first == 0) || (kinds[1] == 8u && first <= 1 && part[1] >= least)) { st = strata(p, t.dist); }
    var s: Surface;
    for (var j = first; j < 4; j++) {
        if (j > 0 && part[j] < least) { continue; }
        let r = recipe(kinds[j], p, st, loose, geo.y);
        // 遠くでは2枚を混ぜても見分けがつかないので、多いほうだけを貼る
        // 草地と林の地面だけは混ぜる。片方だけにすると、上から見たとき、縁のくっきりしたしみになる
        let single = t.dist > 90.0 && kinds[j] > 1u;
        var one: Surface;
        let lost = unseen(r.sharp, 1.0);
        let only_b = (single && r.k > 0.5) || r.k > 1.0 - lost;
        for (var i = 0; i < 2; i++) {
            if (i == 1 && (r.k < lost || only_b || single)) { break; }
            var lay = r.a;
            if (i == 1 || only_b) { lay = r.b; }
            var q = sample_layer(lay.id, t, lay.scale);
            q.color = mix(vec3(dot(q.color, vec3(0.2126, 0.7152, 0.0722))), q.color, lay.sat) * lay.tint;
            if (i == 0) { one = q; } else { one = blend(one, q, r.k, r.sharp); }
        }
        one = finish(kinds[j], one, t, st, fresh);
@if(!HEIGHTMAP) {
        if (j == 0 && kinds[0] == 8u && is_top <= 0.5) {
            // 刃の跡。切った方向の細い溝を重ねる
            let q = dot(p, vec3(0.31, 1.0, 0.17)) * 9.0 + vnoise3(p * 2.1) * 2.4;
            let groove = sin(q * 6.283) * 0.5 + 0.5;
            let near = 1.0 - smoothstep(12.0, 30.0, t.dist);
            one.normal += normalize(vec3(0.31, 1.0, 0.17)) * cos(q * 6.283) * 0.09 * near * (1.0 - in.color.r);
            one.color *= mix(1.0, 0.95 + groove * 0.07, near);
        }
}
        if (j == first) { s = one; } else { s = blend(s, one, part[j], sharp); }
    }
    if (is_top > 0.5) {
        // 踏み固めた土は平らで、わずかに明るい
        let track = firm * f32(kinds[0] >= 2u && kinds[0] <= 5u);
        s.normal *= 1.0 - track * 0.3;
        s.color *= 1.0 + track * 0.12;
        // やわらかい土ほど、履帯の跡がはっきり残る
        let soft = array<f32, 11>(0.35, 0.45, 1.0, 0.55, 0.6, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0)[kinds[0]];
        if (soft > 0.0 && t.dist < 140.0) { s = paint_tracks(s, p, soft, max(length(t.dx.xz), length(t.dy.xz))); }
    } else {
@if(!HEIGHTMAP) {
        // 湧水の筋。割れ目から染み出し、壁を伝って床にたまる
        let seep = smoothstep(0.5, 0.68, fbm3(vec3(p.x * 0.5, p.y * 0.06, p.z * 0.5))) * smoothstep(0.3, 0.55, fbm3(vec3(p.x * 2.6, p.y * 0.3, p.z * 2.6)));
        moisture = 0.35 + seep * 0.65 * (1.0 - in.color.b);
}
    }

    // 葉の1本ずつが見えない距離：葉の流れと、草の種類のまとまり、ゆるやかな起伏を描く
    var relief = vec3(0.0);
    var shade = 1.0;
    let away = smoothstep(35.0, 100.0, t.dist) * f32(is_top > 0.5 && kinds[0] <= 1u) * (1.0 - smoothstep(0.25, 0.5, max(firm, fresh)));
    if (away > 0.0) {
        let k = blades(p.xz, max(length(t.dx), length(t.dy)));
        let mottle = fbm2(p.xz * 0.21 + 60.0);
        var c = s.color * mix(0.72, 1.28, smoothstep(0.25, 0.75, k)) * mix(vec3(0.8, 0.9, 0.86), vec3(1.2, 1.1, 0.96), smoothstep(0.3, 0.7, mottle));
        if (kinds[0] == 1u) {
            let h = swell(p.xz);
            relief = vec3(h - swell(p.xz + vec2(0.5, 0.0)), 0.0, h - swell(p.xz + vec2(0.0, 0.5))) * 2.0;
            // 丈の高い草は葉先が枯れて明るい。太陽と反対の側には、やわらかい影が落ちる
            let tall = tall_grass(p.xz);
            c *= mix(vec3(1.0), vec3(1.22, 1.08, 0.88), tall * 0.7);
            if (tall < 1.0) { shade = 1.0 - 0.45 * saturate(tall_grass(p.xz + normalize(t.l.xz + vec2(1e-5)) * 1.6) - tall); }
        } else {
            // 林の地面には、下草と低い木が茂る。土の色がそのまま見えると、山に茶色い穴があいて見える
            c = mix(c, vec3(0.032, 0.05, 0.016) * mix(0.45, 1.6, k), 0.75 * smoothstep(0.35, 0.6, mottle));
        }
        s.color = mix(s.color, c, away);
    }

    // 舗装の上の線
    let road = select(in_pave(kinds, part), 1.0, kinds[0] == 7u || kinds[0] == 10u);
    if (road > 0.5 && t.dist < 260.0) {
        s = paint_lines(s, p, t.dx, t.dy);
        // 坑内の舗装は雨に洗われず、土ぼこりとタイヤの粉をかぶって灰色になる
        let dust = (1.0 - smoothstep(0.3, 0.9, light.a)) * mix(0.35, 0.75, fbm2(p.xz * vec2(0.9, 0.9)));
        s.color = mix(s.color, max(s.color, vec3(0.27, 0.268, 0.265)), dust);
        // 路肩に吹き寄せられた落ち葉
        let e = road_edge(p.xz);
        if (e.x < 1.0 && e.y > 0.0) {
            let k = smoothstep(0.42, 0.02, e.x + (fbm2(p.xz * 0.6 + 12.0) - 0.42) * 0.9) * e.y;
            if (k > 0.01 && t.dist < 90.0) {
                var leaf = sample_layer(19u, t, 0.85);
                leaf.color = mix(vec3(dot(leaf.color, vec3(0.33))), leaf.color, 0.42) * vec3(0.66, 0.57, 0.44);
                s = blend(s, leaf, saturate(k * (0.35 + 0.9 * vnoise2(p.xz * 7.0))), 0.25);
            } else if (k > 0.01) { s.color = mix(s.color, vec3(0.13, 0.085, 0.05), k * 0.6); }
        }
    }
@if(LINING && VERTEX_UVS_A) {
    s = concrete(s, in.uv, in.color.r, in.color.g, p, 1.0 - smoothstep(20.0, 45.0, t.dist));
    moisture = 0.3;
}

    // 細かな凹凸を遠くで消し、ちらつきを防ぐ
    let detail = 1.0 - smoothstep(60.0, 220.0, t.dist) * 0.7;
    let n0 = normalize(geo + (s.normal - geo * dot(s.normal, geo)) * 1.25 * detail + relief * away);

    // 水たまり：踏まれた土や砂利の、わずかに低い所（斜面・壁では geo.y <= 0.95 のため必ず 0）
    var pool = 0.0;
    if (geo.y > 0.95 && (kinds[0] == 2u || kinds[0] == 3u || kinds[0] == 4u || (is_top <= 0.5 && part[1] > 0.5 && part[3] < 0.5))) {
        let low = fbm2(p.xz * 0.16 + 5.0) * 0.8 + fbm2(p.xz * 0.9) * 0.2 - s.height * 0.05;
        pool = smoothstep(0.67, 0.7, low - 0.05 * f32(kinds[0] == 4u) + P.strata.w * 0.12) * smoothstep(0.985, 0.996, geo.y) * f32(t.dist < 200.0);
        // ふちの泥
        moisture = max(moisture, smoothstep(0.49, 0.57, low - 0.09 * f32(kinds[0] == 4u)) * 0.95 * smoothstep(0.95, 0.99, geo.y));
    }
    let wet = saturate(smoothstep(0.55, 1.0, moisture) + P.strata.w * 0.8);
    let porous = saturate(s.rough * 1.3 - 0.3);
    s.color *= mix(1.0, mix(0.75, 0.38, porous), wet);
    s.rough = mix(s.rough, 0.22 + s.rough * 0.25, wet);
    let n = normalize(mix(n0, geo, pool));
    // 重機が走る所の水は、細かい土が混じって底が見えない。澄んだ水は、深い色に沈む
    s.color = mix(s.color, mix(s.color * vec3(0.34, 0.31, 0.26), vec3(0.082, 0.058, 0.03), f32(is_top > 0.5) * 0.92), pool);
    s.rough = mix(s.rough, 0.04, pool);
    // 広い範囲の色むら
    s.color *= mix(0.82, 1.15, fbm2(p.xz * 0.035));

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = vec4(s.color, 1.0);
    pbr.material.perceptual_roughness = clamp(s.rough, 0.06, 1.0);
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3(mix(0.4, 0.5, wet));
    pbr.world_normal = geo;
    pbr.N = n;
    let ao = mix(min(s.ao, mix(0.45, 1.0, s.height)), 1.0, pool);
    // 日光は粒の影でさえぎられる。まわりの空の光は残るので、真っ暗にはしない
    let sunny = (1.0 - 0.62 * (1.0 - s.sun) * light.a * t.deep) * mix(1.0, shade, away);
    // 坑内では向きのある空の光をやめ、坑口から回り込む光（無彩色）に置き換える
    let cave = 1.0 - smoothstep(0.8, 0.98, light.a);
    pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(ao)) * (1.0 - cave);
    // 水たまりに映るのは空だけではない。まわりの崖と木が、低い空をふさいでいる
    pbr.specular_occlusion *= light.a * ao * (1.0 - cave * 0.8) * (1.0 - pool * 0.5);
    let sky_in = vec3(0.86, 0.95, 1.06) * light.a * P.vol_size.w * cave;
    var inner = (light.rgb + sky_in) * s.color * ao;
    if (cave > 0.01) {
        // 坑内の照り返し。浅い角度で見る路面や、ぬれた床に、先の壁や坑口の明るさがうっすら映る
        let ray = reflect(normalize(p - view.world_position.xyz), n);
        let ahead = cave_light(light_vol, vol_samp, p + ray * 3.5, geo, P.vol_origin, P.vol_size, outside);
        let graze = pow(1.0 - saturate(dot(ray, n)), 5.0);
        let gloss = 1.0 - pbr.material.perceptual_roughness;
        inner += (ahead.rgb + vec3(0.86, 0.95, 1.06) * ahead.a * P.vol_size.w) * 0.22 * (0.04 + max(gloss - 0.04, 0.12) * graze) * ao * cave;
    }
    pbr.material.emissive = vec4(inner * 0.3183 * view.exposure, 0.0);

    pbr.material.base_color = vec4(s.color * sunny, 1.0);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    // 照準の輪
    let cd = abs(distance(p, P.cursor.xyz) - P.cursor.w);
    if (P.cursor.w > 0.0) {
        out.color = vec4(out.color.rgb + vec3(1.0, 0.72, 0.3) * smoothstep(0.045, 0.015, cd) * 0.5, out.color.a);
    }
@if(!LINING) {
    out.color = vec4(out.color.rgb + laser(p, geo, max(length(t.dx), length(t.dy))) * 0.9, out.color.a);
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
    // 梢1つが数画素より小さくなるところでは、粒々を消す
    let near = (1.0 - smoothstep(450.0, 1300.0, dist)) * (1.0 - floor_k);
    var gx = 0.0;
    var gz = 0.0;
    var cx = 0.0;
    let big = fbm2(p.xz * 0.011);
    var forest = vec3(0.0);
    if (floor_k < 1.0) {
        let c = canopy(p.xz);
        cx = c.x;
        let e = 0.6;
        if (near > 0.0) {
            gx = canopy(p.xz + vec2(e, 0.0)).x - c.x;
            gz = canopy(p.xz + vec2(0.0, e)).x - c.x;
        }
        let broad = smoothstep(0.5, 0.62, fbm2(p.xz * 0.006 + 50.0));
        let cedar = mix(vec3(0.012, 0.028, 0.012), vec3(0.022, 0.042, 0.016), c.y);
        let leaf = mix(vec3(0.026, 0.05, 0.014), vec3(0.045, 0.066, 0.018), c.y);
        // 谷筋や尾根にそった、林の濃淡
        let stand = fbm2(p.xz * 0.028 + 11.0);
        forest = mix(cedar, leaf, broad * smoothstep(0.35, 0.6, stand)) * mix(0.7, 1.25, big) * mix(0.82, 1.15, stand);
        forest *= mix(0.72, mix(0.3, 1.2, c.x), near);
    }
    let bump = vec3(-gx, 0.0, -gz) / 0.6 * 2.0 * near;
    let k = smoothstep(0.35, 0.65, in.color.r + (big - 0.5) * 0.5);
    let px = max(length(dpdx(p)), length(dpdy(p))) * exp2(view.mip_bias);
    if (floor_k > 0.0) {
        // 林床：落ち葉の茶色と、下草の緑がまだらに入り交じる
        let under = smoothstep(0.42, 0.6, fbm2(p.xz * 0.17 + 30.0) + (vnoise2(p.xz * 1.3) - 0.5) * 0.3);
        let speck = smoothstep(0.2, 0.8, tufts(p.xz, px));
        let bed = mix(vec3(0.036, 0.027, 0.014), vec3(0.03, 0.047, 0.013), under) * mix(0.45, 1.5, speck) * mix(0.7, 1.25, fbm2(p.xz * 0.4));
        forest = mix(forest, bed, floor_k);
    }
    var field = vec3(0.0);
    if (k < 1.0) {
        // 田畑：四角い区切り
        let f = p.xz / vec2(34.0, 22.0);
        let id = floor(f);
        let q = abs(fract(f) - 0.5);
        let ridge = smoothstep(0.455, 0.485, max(q.x, q.y));
        // 穂の実り具合は、田ごとにちがう。植えた条の向きに、細い筋が通る
        let ripe = hash21(id);
        field = mix(vec3(0.05, 0.082, 0.018), vec3(0.135, 0.108, 0.032), smoothstep(0.25, 0.8, ripe));
        let row = tufts(p.xz * vec2(0.3, 1.0), px);
        field *= mix(0.62, 1.32, smoothstep(0.2, 0.8, row)) * mix(0.8, 1.15, fbm2(p.xz * 0.09 + ripe * 50.0));
        // 畔には青い草が茂る
        field = mix(field, vec3(0.05, 0.068, 0.02) * mix(0.6, 1.4, tufts(p.xz, px)), ridge);
    }

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = vec4(mix(field, forest, k), 1.0);
    pbr.material.perceptual_roughness = 0.95;
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3(0.25);
    pbr.world_normal = geo;
    pbr.N = normalize(geo + bump * k);
    pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(mix(1.0, mix(0.35, 1.0, cx), k * near)));
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
