// 重機、建物、小物。頂点色の遮蔽と角のはげ、場所ごとの汚れ、坑内の光を足す。

import super::common::{fbm2, fbm3, vnoise2, vnoise3, hash21, cave_light};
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
    // 貼る絵の番号（ground.wesl と同じ並び。負なら無し）、1枚の大きさ（m）、
    // 質感（0 そのほか、1 コンクリートや石、2 塗った鉄板、3 地の金属、4 瓦、5 木、6 しっくい、7 ゴム、8 岩、9 トタン、10 看板の色や字、11 塗った板、12 用水路の古いコンクリート、13 ガラス、14 運転席の内張り、15 ガードレール）、色の残し方
    skin: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> prop: Prop;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var light_vol: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var vol_samp: sampler;
// 0 = 光の格子の始まりと空の明るさ、1 = 窓の明かり、雨、光の格子の幅と高さ
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var info: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(104) var tex_a: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var tex_samp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var tex_b: texture_2d_array<f32>;

// 模型ごとに焼いた絵。R 空の見え方、G 出っぱった角、B すき間
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var atlas: texture_2d<f32>;

struct Skin { color: vec3<f32>, height: f32, normal: vec3<f32>, rough: f32, ao: f32 }

// 部品の座標で、3方向から絵を貼る。n は部品の座標での面の向き
fn skin(layer: u32, q: vec3<f32>, n: vec3<f32>) -> Skin {
    var o = Skin(vec3(0.0), 0.0, vec3(0.0), 0.0, 0.0);
    var w = pow(abs(n) + vec3(1e-4), vec3(8.0));
    w /= w.x + w.y + w.z;
    let finer = exp2(view.mip_bias);
    let dx = dpdx(q) * finer;
    let dy = dpdy(q) * finer;
    for (var k = 0; k < 3; k++) {
        if (w[k] < 0.02) { continue; }
        let uv = select(select(vec2(q.x, -q.y), q.xz, k == 1), vec2(q.z, -q.y), k == 0);
        let ux = select(select(vec2(dx.x, -dx.y), dx.xz, k == 1), vec2(dx.z, -dx.y), k == 0);
        let uy = select(select(vec2(dy.x, -dy.y), dy.xz, k == 1), vec2(dy.z, -dy.y), k == 0);
        let a = textureSampleGrad(tex_a, tex_samp, uv, layer, ux, uy);
        let b = textureSampleGrad(tex_b, tex_samp, uv, layer, ux, uy);
        let d = b.rg * 2.0 - 1.0;
        o.color += a.rgb * w[k];
        o.height += a.a * w[k];
        o.rough += b.b * w[k];
        o.ao += b.a * w[k];
        o.normal += select(select(vec3(d.x, d.y, 0.0), vec3(d.x, 0.0, -d.y), k == 1), vec3(0.0, d.y, d.x), k == 0) * w[k];
    }
    return o;
}

// 面にちらばる丸い粒。xy = 粒の中心からの向き（縁で1）、z = 粒の内側か、w = 粒ごとの乱数。q は1マスに1粒
fn dots(q: vec2<f32>, fill: f32, small: f32, big: f32) -> vec4<f32> {
    let i = floor(q);
    let h = hash21(i + 0.5);
    if (h > fill) { return vec4(0.0); }
    let k = fract(h * 91.7 / fill);
    let r = mix(small, big, k * k);
    let c = vec2(hash21(i + 13.5), hash21(i + 31.5)) * (1.0 - 2.0 * r) + r;
    let d = (q - i - c) / r;
    let l = length(d * vec2(1.0, mix(0.75, 1.3, fract(k * 7.3))));
    return vec4(d, 1.0 - smoothstep(0.75, 1.0, l), k);
}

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
    // すき間の深さ。絵がない部品は、頂点の陰から見積もる
    var nook = (1.0 - c.r) * 0.7;
    // 頂点色の「角」は、小さな部品では面いっぱいに広がる。塗装のはげは、ところどころにとどめる
    var corner = c.g * 0.32;
@if(VERTEX_UVS_B) {
    let baked = textureSampleGrad(atlas, tex_samp, in.uv_b, dpdx(in.uv_b), dpdy(in.uv_b));
    if (in.uv_b.x > -0.5) {
        c = vec4(baked.r, smoothstep(0.12, 0.5, baked.g), c.b, 1.0);
        nook = baked.b;
        corner = c.g;
    }
}
    let ao = mix(1.0, c.r, 0.9);
    var base = pbr.material.base_color;
    // 下の計算は色だけを変える。透けぐあいは最後に戻す（ガラスが不透明になると、運転席から何も見えない）
    let alpha = base.a;
    // in.color は標準の処理で色に掛かっているので、いったん戻す
@if(VERTEX_COLORS) {
    base = vec4(prop.base.rgb, base.a);
}
    let kind = u32(prop.kind.x + 0.5);
    let light = cave_light(light_vol, vol_samp, p, pbr.world_normal, vec4(i0.xyz, 0.3), vol_size, 1.0);
    let cave = 1.0 - smoothstep(0.8, 0.98, light.a);
    var glow = vec3(0.0);
    let class_ = u32(prop.skin.z + 0.5);
    // 部品の座標での面の向き
    let gn = normalize(in.world_normal) * select(-1.0, 1.0, is_front);
    let ln = normalize(vec3(dot(gn, m[0].xyz), dot(gn, m[1].xyz), dot(gn, m[2].xyz)));
    let away = distance(p, view.world_position.xyz);
    let close = 1.0 - smoothstep(12.0, 45.0, away);
    // 面に沿った横の位置。立った面を流れる雨だれに使う
    // 動かないコンクリートや石は、世界の座標で模様を付ける。となりの部品との境目で、汚れが切れない
    let fixed_ = class_ == 1u || class_ == 12u;
    let mn = select(ln, gn, fixed_);
    // 座標が大きいと模様の計算が荒れて、四角い段が出る。64m ごとに折り返して小さく保つ（折り返しなので継ぎ目はない）
    let u = select(q, abs(fract(p / 64.0) * 64.0 - 32.0), fixed_);
    // 割り肌の石のように向きが細かく変わる面で、筋が等高線のように曲がらないよう、向きは 45°ごとに丸める
    let turn = round(atan2(mn.x, mn.z) / 0.7853982) * 0.7853982;
    let level = select(vec3(-mn.z, 0.0, mn.x), vec3(-cos(turn), 0.0, sin(turn)), fixed_);
    let across = dot(select(q, p, fixed_), normalize(level + vec3(1e-4, 0.0, 0.0)));
    let run = select(across, abs(fract(across / 64.0) * 64.0 - 32.0), fixed_);
    let steep = 1.0 - up;
    // 雨だれ：細い筋と太い筋。場所ごとに始まる高さが違う
    let own = select(m[3].xz, vec2(0.0), fixed_);
    var drips = 0.0;
    if (kind == 0u && steep > 0.0 && class_ != 3u && class_ != 4u && class_ != 12u && (class_ < 7u || class_ >= 10u)) {
        drips = fbm2(vec2(run * 3.1, u.y * 0.28) + own) * 0.6 + vnoise2(vec2(run * 17.0, u.y * 0.7) + own.yx) * 0.4;
    }
    var bump = vec3(0.0);
    if (prop.skin.x >= 0.0) {
        let s = skin(u32(prop.skin.x + 0.5), q / prop.skin.y, ln);
        let grey = dot(s.color, vec3(0.2126, 0.7152, 0.0722));
        // 絵の明暗だけを使い、色は部品のものを残す
        base = vec4(mix(base.rgb * clamp(grey / 0.22, 0.35, 1.9), s.color, prop.skin.w), 1.0);
        bump = s.normal * 1.1;
        pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(mix(1.0, s.ao, 0.8)));
        pbr.material.perceptual_roughness = clamp(mix(pbr.material.perceptual_roughness, s.rough, 0.7), 0.05, 1.0);
    }
    if (class_ == 1u) {
        // 年を経たコンクリートと石：黒い雨だれ、むら、苔と地衣
        let blot = fbm3(u * 0.9);
        base = vec4(base.rgb * mix(vec3(0.62, 0.58, 0.51), vec3(1.0, 0.98, 0.94), smoothstep(0.3, 0.7, blot)), 1.0);
        base = vec4(base.rgb * mix(1.0, 0.36, smoothstep(0.45, 0.68, drips) * steep), 1.0);
        // すみと下の縁は汚れがたまって暗い
        base = vec4(base.rgb * mix(0.45, 1.0, smoothstep(0.2, 0.9, c.r + (blot - 0.5) * 0.4)), 1.0);
        let moss = smoothstep(0.5, 0.7, fbm3(u * 0.8 + 9.0) * 0.4 + fbm3(u * 2.7 + 19.0) * 0.17 + vnoise3(u * 11.0) * 0.18 + up * 0.22 + smoothstep(1.6, 0.0, q.y) * 0.13);
        base = vec4(mix(base.rgb, vec3(0.058, 0.072, 0.028), moss * 0.78), 1.0);
        pbr.material.perceptual_roughness = 0.93;
    } else if (class_ == 12u) {
        // 用水路：長く水と雨にさらされたコンクリート。頂点色は G 角、B 水ぎわの湿り。UV の y は、壁の上端から下がった長さ（m）
        var fall = saturate(-q.y);
        // 壁に沿った横の位置。面の向きから求めると、角の丸みで筋が曲がるので、壁では UV の x（100 + 距離）を使う
        var side = select(u.x, u.z, abs(mn.x) > abs(mn.z));
@if(VERTEX_UVS_A) {
        if (in.uv.x > 50.0) {
            fall = in.uv.y;
            side = abs(fract(in.uv.x / 64.0) * 64.0 - 32.0);
        }
}
        let drips = fbm2(vec2(side * 3.1, u.y * 0.28)) * 0.6 + vnoise2(vec2(side * 17.0, u.y * 0.7)) * 0.4;
        let big = fbm3(u * 0.7);
        let mid = fbm3(u * 3.1 + 7.0);
        let fine = vnoise3(u * 37.0);
        let clay = prop.base.rgb;
        // 1. セメントの肌が洗われて、砂と砂利が出ている。上を向いた面と角ほど進む
        let worn = smoothstep(0.44, 0.6, mid * 0.62 + big * 0.38 + up * 0.09 + c.g * 0.12);
        if (worn > 0.0) {
            let r = skin(12u, q / 0.62, ln);
            let rg = dot(r.color, vec3(0.2126, 0.7152, 0.0722));
            base = vec4(mix(base.rgb, clay * mix(vec3(1.0), r.color / max(rg, 0.02), 0.45) * clamp(rg / 0.33, 0.3, 1.7), worn * 0.85), 1.0);
            bump = mix(bump, r.normal * 1.5, worn);
            pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(mix(1.0, r.ao, worn)));
        }
        // 面の上の2つの向き（世界の座標）
        let flat_ = up > 0.7;
        let tx = select(normalize(vec3(-mn.z, 0.0, mn.x) + vec3(1e-4, 0.0, 0.0)), vec3(1.0, 0.0, 0.0), flat_);
        let ty = select(vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0), flat_);
        let f2 = select(vec2(side, u.y), u.xz, flat_);
        var tilt = vec2(0.0);
        if (close > 0.0) {
            // 2. 出てきた砂利。色も明るさも1粒ずつ違う
            let g1 = dots(f2 * 47.0, 0.62, 0.2, 0.47);
            let g2 = dots(f2 * 83.0 + 5.3, 0.55, 0.22, 0.46);
            let on = smoothstep(0.35, 0.75, worn) * close;
            let s1 = g1.z * on;
            let s2 = g2.z * on * (1.0 - g1.z);
            base = vec4(mix(base.rgb, clay * mix(vec3(0.34, 0.34, 0.36), vec3(1.5, 1.42, 1.25), g1.w), s1 * 0.75), 1.0);
            base = vec4(mix(base.rgb, clay * mix(vec3(0.42, 0.39, 0.36), vec3(1.35, 1.3, 1.2), g2.w), s2 * 0.6), 1.0);
            tilt += g1.xy * s1 * 0.5 + g2.xy * s2 * 0.4;
            // 3. 型枠の肌に残った気泡の穴
            let hole = dots(f2 * vec2(29.0, 33.0) + 1.7, 0.2, 0.07, 0.24);
            let h = hole.z * (1.0 - worn) * close * steep;
            base = vec4(base.rgb * (1.0 - h * 0.72), 1.0);
            tilt -= hole.xy * h * 0.6;
            // 4. 細いひび
            let way = fbm2(f2 * 0.8 + 40.0) + (vnoise2(f2 * 6.0) - 0.5) * 0.09 + (vnoise2(f2 * 23.0) - 0.5) * 0.03;
            let crack = (1.0 - smoothstep(0.0, 0.004, abs(way - 0.5))) * smoothstep(0.54, 0.62, fbm2(f2 * 0.31 + 9.0)) * close;
            base = vec4(base.rgb * (1.0 - crack * 0.7), 1.0);
        }
        base = vec4(base.rgb * mix(0.78, 1.14, big) * mix(0.9, 1.08, fine), 1.0);
        // 5. 黒い汚れ：上を向いた面はまだらに、壁は上端から筋になって流れる
        let soot = smoothstep(0.38, 0.66, mid * 0.5 + big * 0.3 + fine * 0.22) * smoothstep(0.35, 0.8, up) * 0.72;
        let run_down = smoothstep(0.4, 0.66, drips + 0.1 * exp(-fall * 7.0)) * steep * mix(0.35, 0.86, exp(-fall * 2.2));
        base = vec4(mix(base.rgb, vec3(0.03, 0.028, 0.022) * mix(0.8, 1.5, fine), max(soot, run_down)), 1.0);
        // 6. すみの汚れ
        base = vec4(base.rgb * mix(0.45, 1.0, smoothstep(0.15, 0.9, c.r + (mid - 0.5) * 0.4)), 1.0);
        // 7. 水ぎわ：ぬれて黒く、藻で緑がかる。いちばん上には、水が乾いた白い筋が残る
        let wetline = c.b + (mid - 0.5) * 0.42 + (fine - 0.5) * 0.12;
        let soaked = smoothstep(0.42, 0.6, wetline);
        let scale_band = smoothstep(0.26, 0.38, wetline) * (1.0 - smoothstep(0.4, 0.5, wetline)) * steep;
        if (scale_band > 0.0) {
            let scale_ = scale_band * smoothstep(0.35, 0.6, fbm2(vec2(side * 2.3, 3.0)));
            base = vec4(mix(base.rgb, vec3(0.42, 0.4, 0.34), scale_ * 0.45), 1.0);
        }
        if (soaked > 0.0) {
            let algae = mix(vec3(0.03, 0.027, 0.017), vec3(0.036, 0.052, 0.014), smoothstep(0.35, 0.65, fbm2(vec2(side * 1.7, u.y * 6.0) + 21.0)));
            base = vec4(mix(base.rgb, mix(base.rgb * 0.34, algae, 0.72), soaked), 1.0);
        }
        // 8. 地衣：灰緑と黄土色の、丸い斑点。日の当たる上の面と角に多い
        let shell = max(smoothstep(0.3, 0.9, up), c.g) * (1.0 - soaked);
        if (shell > 0.0) {
            let w2 = f2 + (vec2(vnoise2(f2 * 42.0), vnoise2(f2 * 42.0 + 9.0)) - 0.5) * 0.022;
            let l1 = dots(w2 * 11.0, 0.7, 0.1, 0.46);
            let l2 = dots(w2 * 21.0 + 3.3, 0.55, 0.12, 0.46);
            let where1 = smoothstep(0.47, 0.6, fbm2(f2 * 0.9 + 70.0));
            let where2 = smoothstep(0.45, 0.58, fbm2(f2 * 1.4 + 33.0) + c.g * 0.06);
            let ring = mix(0.72, 1.1, smoothstep(0.4, 0.9, length(l1.xy)));
            base = vec4(mix(base.rgb, mix(vec3(0.18, 0.2, 0.15), vec3(0.28, 0.29, 0.235), l1.w) * ring, l1.z * where1 * shell * 0.75), 1.0);
            base = vec4(mix(base.rgb, mix(vec3(0.17, 0.12, 0.035), vec3(0.24, 0.185, 0.07), l2.w), l2.z * where2 * shell * 0.7), 1.0);
        }
        // 9. 苔：角、継ぎ目、陰に、こんもりと付く
        let tuft = vnoise3(u * 71.0);
        let moss = smoothstep(0.56, 0.66, fbm3(u * 1.6 + 9.0) * 0.52 + vnoise3(u * 8.3) * 0.2 + tuft * 0.08 + c.g * 0.13 + (1.0 - c.r) * 0.22 + up * 0.05) * (1.0 - soaked * 0.7);
        if (moss > 0.0) {
            base = vec4(mix(base.rgb, mix(vec3(0.026, 0.042, 0.009), vec3(0.105, 0.125, 0.026), tuft * 0.75 + fine * 0.25), moss * 0.94), 1.0);
            if (close > 0.0) {
                tilt = tilt * (1.0 - moss) + (vec2(tuft, vnoise3(u.zxy * 71.0 + 5.0)) - 0.5) * moss * 1.6 * close;
            } else {
                tilt *= 1.0 - moss;
            }
        }
        let world_tilt = tx * tilt.x + ty * tilt.y;
        bump = bump * (1.0 - moss * 0.8) + vec3(dot(world_tilt, m[0].xyz), dot(world_tilt, m[1].xyz), dot(world_tilt, m[2].xyz)) / length(m[1].xyz);
        pbr.material.perceptual_roughness = mix(mix(0.9, 0.97, moss), 0.3, soaked * (1.0 - moss));
    } else if (class_ == 4u) {
        // 瓦：1枚ごとに焼き色が違い、重なりの下に影が入る
        let tile = vec2(floor(run / 0.27), floor(q.y / 0.16));
        base = vec4(base.rgb * mix(0.75, 1.55, hash21(tile + floor(m[3].xz))) * mix(0.8, 1.15, fbm3(q * 1.3)), 1.0);
        let moss = smoothstep(0.6, 0.76, fbm3(q * 1.1 + 5.0) * 0.7 + vnoise3(q * 8.0) * 0.25);
        base = vec4(mix(base.rgb, vec3(0.085, 0.09, 0.045), moss * 0.55), 1.0);
        pbr.material.perceptual_roughness = mix(0.34, 0.62, fbm3(q * 2.1));
        pbr.material.reflectance = vec3(0.55);
    } else if (class_ == 5u || class_ == 6u) {
        // 板としっくい：足元のはね泥と、軒からの雨だれ
        base = vec4(base.rgb * mix(1.0, 0.55, smoothstep(0.5, 0.72, drips) * steep) * mix(0.8, 1.1, fbm3(q * 1.5)), 1.0);
        let splash = smoothstep(0.9, 0.0, q.y + (fbm3(q * 3.0) - 0.5) * 0.9) * steep;
        base = vec4(mix(base.rgb, vec3(0.12, 0.095, 0.065), splash * 0.6), 1.0);
    } else if (class_ == 9u) {
        // トタン：色あせ、さび、波の間の汚れ
        base = vec4(base.rgb * mix(0.7, 1.25, fbm3(q * 0.8)), 1.0);
        let rust = smoothstep(0.52, 0.7, fbm3(q * vec3(1.6, 0.6, 1.6) + 3.0) * 0.7 + vnoise3(q * 11.0) * 0.28);
        base = vec4(mix(base.rgb, vec3(0.16, 0.062, 0.025) * mix(0.6, 1.3, vnoise3(q * 23.0)), rust * 0.75), 1.0);
        pbr.material.perceptual_roughness = mix(0.5, 0.9, rust);
    } else if (class_ == 8u) {
        base = vec4(base.rgb * mix(0.62, 1.3, fbm3(q * 1.9 + m[3].y)) * mix(0.8, 1.15, vnoise3(q * 13.0)) * (1.0 + c.g * 0.35), 1.0);
        pbr.material.perceptual_roughness = 0.92;
        // 水ぎわ：ぬれて黒く光り、その上に苔と乾いた水の跡
        let soaked = c.b;
        let moss = smoothstep(0.55, 0.7, fbm3(q * 1.4 + 20.0) + up * 0.12) * step(0.0001, prop.kind.w) * (1.0 - soaked);
        base = vec4(mix(base.rgb, vec3(0.055, 0.07, 0.026), moss * 0.7) * mix(1.0, 0.36, soaked), 1.0);
        pbr.material.perceptual_roughness = mix(0.92, 0.24, soaked);
    }
    if (any(bump != vec3(0.0))) {
        let b = bump - ln * dot(bump, ln);
        let w = m[0].xyz * b.x + m[1].xyz * b.y + m[2].xyz * b.z;
        pbr.N = normalize(pbr.N + w / length(m[1].xyz) * mix(0.35, 1.0, close));
    }
    if (class_ == 10u) {
        // 看板：うすい雨だれと、日焼け
        base = vec4(base.rgb * (1.0 - smoothstep(0.5, 0.75, drips) * steep * 0.1) * mix(0.93, 1.03, fbm3(q * 3.0)), 1.0);
        pbr.material.perceptual_roughness = 0.5;
    } else if (class_ == 11u) {
        // 塗った板（仮囲い、看板の地、柵、標識の柱）：動かないので泥はかぶらない。手入れされた、ほぼきれいな面。
        // 大きな1枚の面では、頂点色の角のはげが面いっぱいに広がるので使わない
        let n = fbm3(q * 1.3);
        base = vec4(base.rgb * mix(0.97, 1.01, n) * (1.0 - smoothstep(0.5, 0.78, drips) * steep * 0.03), 1.0);
        // 地面から20cmほどに、うっすらと土ぼこり
        let film = exp(-max(q.y, 0.0) / 0.08) * steep * mix(0.1, 0.25, n) * prop.kind.y;
        base = vec4(mix(base.rgb, vec3(0.2, 0.165, 0.12), film), 1.0);
        pbr.material.perceptual_roughness *= mix(0.9, 1.15, n);
    }
    if (class_ == 15u) {
        // ガードレール：色あせた塗装と亜鉛めっき。波の谷とふちに黒い汚れ、上の面に土ぼこり、ところどころに錆
        let g = abs(fract(p / 64.0) * 64.0 - 32.0);
        let n = fbm3(g * vec3(1.3, 5.0, 1.3));
        let speck = vnoise3(g * 31.0) * 0.6 + vnoise3(g * 83.0) * 0.4;
        base = vec4(base.rgb * mix(0.7, 1.05, n) * mix(0.86, 1.06, speck), 1.0);
        let under = smoothstep(0.35, -0.5, gn.y);
        let grime = saturate(smoothstep(0.42, 0.7, n * 0.6 + speck * 0.3 + up * 0.35) * 0.7 + under * 0.35 * smoothstep(0.35, 0.6, n));
        base = vec4(mix(base.rgb, vec3(0.075, 0.068, 0.052), grime * 0.75), 1.0);
        let rust = smoothstep(0.66, 0.74, fbm3(g * vec3(0.7, 2.0, 0.7) + 21.0) + (speck - 0.5) * 0.35);
        base = vec4(mix(base.rgb, mix(vec3(0.05, 0.022, 0.011), vec3(0.17, 0.08, 0.035), speck), rust * 0.8), 1.0);
        pbr.material.perceptual_roughness = clamp(mix(0.5, 0.88, max(grime, rust)), 0.3, 1.0);
    }
    if (class_ == 14u) {
        // 運転席の内張り、座席の布：しぼのある細かい面。手や足の触れる所だけ、すれて光る
        let n = fbm3(q * 5.0);
        let pebble = vec3(vnoise3(q * 210.0), vnoise3(q * 210.0 + 17.0), vnoise3(q * 210.0 + 41.0)) - 0.5;
        base = vec4(base.rgb * mix(0.9, 1.06, n) * (1.0 - nook * 0.35), 1.0);
        let film = up * smoothstep(0.35, 0.7, n) * 0.22 * prop.kind.y + smoothstep(0.3, 0.0, q.y) * 0.1;
        base = vec4(mix(base.rgb, vec3(0.2, 0.165, 0.12), film), 1.0);
        pbr.material.perceptual_roughness = clamp(pbr.material.perceptual_roughness * mix(0.88, 1.1, n) - c.g * 0.15, 0.2, 1.0);
        let fine_ = close * (1.0 - smoothstep(1.0, 3.5, away));
        let w = pebble - ln * dot(pebble, ln);
        pbr.N = normalize(pbr.N + (m[0].xyz * w.x + m[1].xyz * w.y + m[2].xyz * w.z) / length(m[1].xyz) * 0.22 * fine_);
    } else if (kind == 0u && (class_ == 0u || class_ == 2u || class_ == 3u || class_ == 7u)) {
        let n = fbm3(q * 2.3);
        let fine = vnoise3(q * 21.0);
        let grain = vnoise3(q * 74.0);
        // 日焼け：上を向いた面ほど、わずかに白っぽくなる
        base = vec4(mix(base.rgb, vec3(dot(base.rgb, vec3(0.3, 0.6, 0.1))) * 1.1, 0.16 * prop.kind.y * mix(0.5, 1.0, up) * smoothstep(0.3, 0.7, n)), 1.0);
        if (class_ == 2u || class_ == 0u) {
            pbr.material.perceptual_roughness *= mix(0.82, 1.12, n);
            // 鉄板はわずかに波打ち、塗装の表面には柚子の皮のような細かい凹凸がある。映り込みがゆがんで、鉄板らしく見える
            if (close > 0.0) {
                let wave = vec3(vnoise3(q * 2.7), vnoise3(q * 2.7 + 31.0), vnoise3(q * 2.7 + 67.0)) - 0.5;
                let peel = (vec3(grain, vnoise3(q * 74.0 + 13.0), vnoise3(q * 74.0 + 29.0)) - 0.5) * (1.0 - smoothstep(4.0, 12.0, away));
                let k = wave * 0.05 + peel * 0.028;
                let w = k - ln * dot(k, ln);
                pbr.N = normalize(pbr.N + (m[0].xyz * w.x + m[1].xyz * w.y + m[2].xyz * w.z) / length(m[1].xyz) * close);
            }
            // 角の塗装のはげ。途切れ途切れに、下塗りの暗い色、その内側に磨かれた鉄が出る。広い面には広げない
            let ragged = (vnoise3(q * 33.0) - 0.5) * 0.7 + (grain - 0.5) * 0.35 + (fbm3(q * 4.1 + 7.0) - 0.5) * 1.3;
            let hit = corner * (1.0 + ragged) * prop.kind.z * 1.5;
            var scrape = 0.0;
            var chip = 0.0;
            if (prop.kind.z * close > 0.0) {
                // 細い引っかき傷と、石が当たった小さな点。使い込んだ所にだけ集まる
                let used = smoothstep(0.55, 0.72, fbm3(q * 1.3 + 31.0));
                let s1 = vnoise3(q * vec3(4.0, 130.0, 9.0) + n * 3.0);
                let s2 = vnoise3(q * vec3(120.0, 5.0, 11.0) + n * 5.0);
                scrape = smoothstep(0.88, 0.95, max(s1, s2)) * used * prop.kind.z * close;
                let flat2 = select(select(q.xy, q.xz, abs(ln.y) > 0.6), q.zy, abs(ln.x) > 0.6);
                chip = dots(flat2 * 23.0, 0.22, 0.03, 0.13).z * smoothstep(0.42, 0.6, n) * prop.kind.z * close;
            }
            let bare = max(max(smoothstep(0.42, 0.52, hit), scrape * 0.7), chip);
            let steel_ = smoothstep(0.62, 0.8, hit);
            // はげた所は塗装の厚みだけ低い。縁に細い影が出る
            base = vec4(base.rgb * (1.0 - 0.25 * smoothstep(0.32, 0.42, hit) * (1.0 - bare)), 1.0);
            base = vec4(mix(base.rgb, mix(vec3(0.085, 0.045, 0.026), vec3(0.05, 0.042, 0.038), fine), bare * 0.92), 1.0);
            base = vec4(mix(base.rgb, vec3(0.42, 0.4, 0.37), steel_), 1.0);
            pbr.material.metallic = mix(pbr.material.metallic, 0.9, steel_);
            pbr.material.perceptual_roughness = mix(mix(pbr.material.perceptual_roughness, 0.8, bare), 0.34, steel_);
            // 継ぎ目から流れたさびと油の細い筋
            let ooze = smoothstep(0.56, 0.74, drips) * steep * smoothstep(0.1, 0.5, nook) * prop.kind.y;
            base = vec4(mix(base.rgb, vec3(0.07, 0.038, 0.02), ooze * 0.6), 1.0);
            // 雨だれの細い筋
            base = vec4(base.rgb * (1.0 - smoothstep(0.52, 0.75, drips) * steep * 0.14 * prop.kind.y), 1.0);
        } else if (class_ == 3u) {
            // 地の金属：細かい傷で光り方が変わり、くぼみにさびが残る
            let brushed = vnoise3(q * vec3(60.0, 7.0, 60.0)) * 0.5 + grain * 0.5;
            pbr.material.perceptual_roughness = clamp(pbr.material.perceptual_roughness * mix(0.65, 1.7, brushed * 0.6 + n * 0.4), 0.08, 0.95);
            let rust = smoothstep(0.5, 0.72, n * 0.7 + (1.0 - c.r) * 0.35 + (fine - 0.5) * 0.25 - c.g * 0.3) * prop.kind.y;
            base = vec4(mix(base.rgb * mix(0.72, 1.12, n), vec3(0.12, 0.052, 0.024) * mix(0.6, 1.4, fine), rust * 0.75), 1.0);
            pbr.material.metallic = mix(pbr.material.metallic, 0.1, rust);
            pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.9, rust);
        } else {
            // ゴム：白っぽくこすれ、溝に粉がたまる
            base = vec4(mix(base.rgb, vec3(0.085, 0.078, 0.068), smoothstep(0.35, 0.75, n) * 0.5 + c.g * 0.2), 1.0);
        }
        // 土ぼこり：上を向いた面にうすく、すき間と足もとに厚く積もる
        let low = smoothstep(1.5, 0.0, q.y + (n - 0.5) * 0.9);
        let settle = up * up * 0.34 + nook * 0.62 + low * 0.34;
        let dust = saturate(settle * smoothstep(0.18, 0.62, n * 0.8 + fine * 0.2)) * prop.kind.y;
        base = vec4(mix(base.rgb, vec3(0.2, 0.165, 0.12) * mix(0.75, 1.15, fine), dust * 0.72), 1.0);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.95, dust);
        // はねた泥。下の縁とすき間に薄くこびりつき、上へいくほど細かい点になって消える
        let reach_ = smoothstep(0.75, 0.0, q.y + (n - 0.5) * 0.5);
        var mud = prop.kind.y * smoothstep(0.02, 0.3, reach_);
        if (mud > 0.0) {
            let clod = fbm3(q * 24.0 + 3.0) * 0.55 + vnoise3(q * 88.0) * 0.45;
            mud *= smoothstep(0.7, 0.78, clod + reach_ * 0.2 + nook * 0.14 - 0.06 - c.g * 0.1);
        }
        base = vec4(mix(base.rgb, vec3(0.095, 0.068, 0.045) * mix(0.7, 1.25, grain), mud * 0.92), 1.0);
        pbr.material.metallic *= 1.0 - max(mud, dust * 0.8);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.97, mud);
        base = vec4(base.rgb * mix(0.93, 1.05, n), 1.0);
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
    var clear = alpha;
    if (kind == 3u) {
        // ガラス：それ自体の色はほとんど見えず、浅い角度で空を映すときだけ白くなる。
        // 面の色を明るくすると、日が当たったとき白い板になって外が見えない
        let v = normalize(view.world_position.xyz - p);
        let edge = pow(1.0 - saturate(abs(dot(v, pbr.N))), 5.0);
        base = vec4(base.rgb * 0.1, 1.0);
        clear = mix(alpha * 0.4, 0.6, edge);
        pbr.material.perceptual_roughness = 0.06;
        if (textureLoad(info, vec2(2, 0), 0).x > 0.5 && distance(view.world_position.xyz, p) < 3.5) {
            // 車内から見るガラスに映るのは、暗い車内だけ。空を映すと、外の景色が水色にかぶる
            pbr.material.reflectance = vec3(0.0);
            pbr.specular_occlusion = 0.0;
            base = vec4(0.0, 0.0, 0.0, 1.0);
            clear = 0.02 + 0.1 * edge;
        }
    }
    // 細かい凹凸が1画素より小さくなる遠くでは、その分だけ粗い面とみなす。屋根や手すりの光のちらつきを防ぐ
    let dn = fwidth(pbr.N);
    pbr.material.perceptual_roughness = sqrt(saturate(pbr.material.perceptual_roughness * pbr.material.perceptual_roughness + min(dot(dn, dn) * 0.7, 0.45)));
    let wet = i1.y * (1.0 - cave);
    pbr.material.perceptual_roughness = clamp(mix(pbr.material.perceptual_roughness, 0.18, wet * 0.7), 0.06, 1.0);
    base = vec4(base.rgb * (1.0 - wet * 0.3), clear);
    pbr.material.base_color = base;
    // 足元の地面との間は、空があまり見えない
    let foot = mix(0.55, 1.0, smoothstep(0.0, 0.45, q.y)) + 0.45 * step(q.y, -0.02);
    pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, vec3(ao * min(foot, 1.0))) * (1.0 - cave);
    pbr.specular_occlusion *= mix(ao, 1.0, 0.3) * mix(1.0, light.a, cave);
    let sky_in = vec3(0.86, 0.95, 1.06) * light.a * i0.w * cave;
    let bounce = (light.rgb + sky_in) * base.rgb * (1.0 - pbr.material.metallic * 0.6) * ao * 0.3183;
    pbr.material.emissive = vec4((bounce + glow) * view.exposure, 0.0);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
