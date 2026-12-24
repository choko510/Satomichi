// 水面。画面に描いた絵を使い、川底を屈折させて透かし、山や木や空を映す。
// 映り込みは画面の奥行きをたどって探し、画面の外に出たぶんは地形の高さと空で補う。

import super::common::{hash21, vnoise2, fbm2};
import bevy_pbr::render::{
    mesh_view_bindings as view_bindings,
    mesh_view_bindings::{view, globals},
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    view_transformations::{position_world_to_clip, position_ndc_to_world, depth_ndc_to_view_z, ndc_to_uv, uv_to_ndc},
};
import bevy_pbr::prepass::utils::prepass_depth;
import bevy_render::maths::quat_rotate;

@group(constants::MATERIAL_BIND_GROUP) @binding(101) var heights: texture_2d<f32>;

fn ground(xz: vec2<f32>) -> f32 {
    let g = xz * 4.0;
    let i = clamp(vec2<i32>(floor(g)), vec2(0), vec2<i32>(textureDimensions(heights)) - 2);
    let f = saturate(g - vec2<f32>(i));
    let a = mix(textureLoad(heights, i, 0).r, textureLoad(heights, i + vec2(1, 0), 0).r, f.x);
    let b = mix(textureLoad(heights, i + vec2(0, 1), 0).r, textureLoad(heights, i + vec2(1, 1), 0).r, f.x);
    return mix(a, b, f.y);
}

// 流れの模様。2枚の模様を時間をずらして重ね、引き伸ばされる前に入れ替える（Valve の flow map と同じ考え方）。
// q は「流れに沿った距離、流れの中心からの横の距離」。曲がるところでも模様がゆがまない
fn ripples(q: vec2<f32>, run: f32, t: f32, fine: f32) -> f32 {
    var h = 0.0;
    for (var k = 0; k < 2; k++) {
        let c = t * 0.45 + f32(k) * 0.5;
        let f = fract(c);
        let o = q - vec2(f * run * 2.2, 0.0) + vec2(floor(c) * 7.31, f32(k) * 3.7);
        let w = 1.0 - abs(f * 2.0 - 1.0);
        var n = vnoise2(o * vec2(0.8, 1.7)) * 0.52 + vnoise2(o * vec2(2.1, 3.9) + 9.0) * 0.27;
        if (fine > 0.0) { n += (vnoise2(o * vec2(5.3, 8.1) + 3.0) * 0.14 + vnoise2(o * vec2(12.0, 17.0)) * 0.05) * fine; }
        h += n * w;
    }
    return h;
}
fn spin(p: vec2<f32>, a: f32) -> vec2<f32> { return vec2(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a)); }
// 用水路のさざ波。流れの向きに細長く、まっすぐ下流へ運ばれる。格子の向きを層ごとに回し、升目の形を見せない
fn runnel(q: vec2<f32>, t: f32, fine: f32) -> f32 {
    var n = vnoise2(spin((q - vec2(t * 0.62, 0.0)) * vec2(0.9, 2.3), 0.5)) * 0.5
        + vnoise2(spin((q - vec2(t * 0.78, 0.0)) * vec2(2.3, 4.9), 1.2)) * 0.28;
    if (fine > 0.0) {
        n += (vnoise2(spin((q - vec2(t * 0.7, 0.0)) * vec2(6.1, 10.0), 0.8)) * 0.13 + vnoise2(spin((q - vec2(t * 0.85, 0.0)) * vec2(14.0, 19.0), 0.3)) * 0.05) * fine;
    }
    return n;
}
// 気泡の集まり。0（すき間）〜1（気泡のまん中）
fn froth(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var best = 9.0;
    for (var k = 0; k < 9; k++) {
        let c = i + vec2(f32(k % 3), f32(k / 3)) - 1.0;
        let d = p - c - vec2(hash21(c + 0.5), hash21(c + 17.5));
        best = min(best, dot(d, d) * mix(0.8, 2.4, hash21(c + 41.5)));
    }
    return saturate(1.0 - sqrt(best));
}
// 風のさざ波（田）
fn breeze(p: vec2<f32>, t: f32) -> f32 {
    let gust = smoothstep(0.45, 0.75, vnoise2(p * 0.07 - vec2(t * 0.21, t * 0.16)));
    return (vnoise2(p * 4.6 + vec2(t * 0.9, t * 0.7)) + vnoise2(p * 9.1 - vec2(t * 0.8, t * 1.3)) * 0.5) * mix(0.004, 0.028, gust);
}

fn sky_at(d0: vec3<f32>) -> vec3<f32> {
    var d = quat_rotate(view_bindings::light_probes.view_rotation, d0);
    d.z = -d.z;
    let i = view_bindings::light_probes.view_cubemap_index;
    if (i < 0) { return vec3(0.0); }
@if(MULTIPLE_LIGHT_PROBES_IN_ARRAY)
    let c = textureSampleLevel(view_bindings::specular_environment_maps[i], view_bindings::environment_map_sampler, d, 0.0).rgb;
@else
    let c = textureSampleLevel(view_bindings::specular_environment_map, view_bindings::environment_map_sampler, d, 0.0).rgb;
    return c * view_bindings::light_probes.intensity_for_view * view.exposure;
}
fn scene(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(view_bindings::view_transmission_texture, view_bindings::view_transmission_sampler, uv, 0.0).rgb;
}
fn deep_at(uv: vec2<f32>) -> f32 {
    return prepass_depth(vec4(uv * view.viewport.zw + view.viewport.xy, 0.0, 1.0), 0u);
}

// 画面の奥行きをたどって、映るものを探す。w は見つかった確かさ
fn mirror(p: vec3<f32>, r: vec3<f32>, dist: f32, jit: f32) -> vec4<f32> {
    var step = 0.25 + dist * 0.035;
    var at = step * (0.4 + jit * 0.6);
    var last = 0.0;
    // まっすぐ進むので、画面の座標も同じ割合で進む。行列を掛けるのは1回だけ
    let c0 = position_world_to_clip(p);
    let cr = position_world_to_clip(p + r) - c0;
    for (var k = 0; k < 30; k++) {
        let c = c0 + cr * at;
        if (c.w < 0.05) { break; }
        let ndc = c.xyz / c.w;
        if (any(abs(ndc.xy) > vec2(1.0))) { break; }
        let d = deep_at(ndc_to_uv(ndc.xy));
        if (d > ndc.z && d > 0.0) {
            // 奥行きの差が大きすぎるときは、手前の物の裏を通っただけ
            let gap = -depth_ndc_to_view_z(ndc.z) + depth_ndc_to_view_z(d);
            if (gap < step * 2.0 + 0.6) {
                var lo = last;
                var hi = at;
                for (var j = 0; j < 5; j++) {
                    let m = (lo + hi) * 0.5;
                    let q = c0 + cr * m;
                    let e = q.xyz / q.w;
                    if (deep_at(ndc_to_uv(e.xy)) > e.z) { hi = m; } else { lo = m; }
                }
                let q = c0 + cr * hi;
                let uv = ndc_to_uv(q.xy / q.w);
                let edge = min(uv, 1.0 - uv);
                return vec4(min(scene(uv), vec3(20.0)), smoothstep(0.0, 0.06, min(edge.x, edge.y)));
            }
        }
        last = at;
        at += step;
        step *= 1.24;
    }
    return vec4(0.0);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let p = in.world_position.xyz;
    let v = normalize(view.world_position.xyz - p);
    // 頂点：uv = 流れに沿った距離と横の距離（m）、色 = 流れの向きと速さ
    let q0 = in.uv;
    let speed = in.color.b;
    let dir = normalize(select(vec2(1.0, 0.0), in.color.rg * 2.0 - 1.0, speed > 0.5));
    let side = vec2(-dir.y, dir.x);
    let bed = ground(p.xz);
    // 用水路：荒れ方は頂点色の A で決まる。fall は、段を落ちる水の幕
    let canal = in.color.a < 0.75;
    let fall = canal && speed > 0.75;
    let depth = select(p.y - bed, 0.05, fall);
    if (p.y < bed) { discard; }
    let t = globals.time;
    // 模様の座標が大きくなりすぎないように、ときどき巻き戻す
    let flow_t = fract(t / 512.0) * 512.0;
    let dist = distance(p, view.world_position.xyz);
    let grain = in.position.xy + 5.588238 * f32(globals.frame_count % 64u);
    let jit = fract(52.9829189 * fract(dot(grain, vec2(0.06711056, 0.00583715))));

    // 川底の盛り上がりや浅瀬では、水面が荒れて白く泡立つ
    let uv0 = (in.position.xy - view.viewport.xy) / view.viewport.zw;
    var upset = 0.0;
    if (canal) {
        upset = in.color.a * 2.0;
    } else if (speed > 0.0) {
        let ahead = ground(p.xz + dir * 0.9) - ground(p.xz - dir * 0.9);
        let shallow = 1.0 - smoothstep(0.08, 0.5, depth);
        // 石や岸のきわ：水面のすぐ下に、画面に見えている物がある
        let seen = position_ndc_to_world(vec3(uv_to_ndc(uv0), max(deep_at(uv0), 1e-6)));
        let brim = 1.0 - smoothstep(0.0, 0.3, p.y - seen.y);
        upset = saturate(smoothstep(0.05, 0.4, abs(ahead)) * 0.7 + shallow * 0.12 + brim * 0.42) * speed;
    }

    // 傾きは流れの座標で求め、あとで世界の向きに直す
    let fine = 1.0 - smoothstep(18.0, 70.0, dist);
    let e = 0.05 + dist * 0.0025;
    var g = vec2(0.0);
    var amp = 1.0;
    if (speed > 0.5) {
        var h = 0.0;
        var ds = 0.0;
        var dl = 0.0;
        if (canal) {
            h = runnel(q0, flow_t, fine);
            ds = (runnel(q0 + vec2(e, 0.0), flow_t, fine) - h) / e;
            dl = (runnel(q0 + vec2(0.0, e), flow_t, fine) - h) / e;
        } else {
            h = ripples(q0, 1.0, t, fine);
            ds = (ripples(q0 + vec2(e, 0.0), 1.0, t, fine) - h) / e;
            dl = (ripples(q0 + vec2(0.0, e), 1.0, t, fine) - h) / e;
        }
        g = dir * ds + side * dl;
        amp = mix(0.055, 0.2, upset) / (1.0 + dist * 0.012);
    } else {
        let h = breeze(p.xz, t);
        g = vec2(breeze(p.xz + vec2(e, 0.0), t) - h, breeze(p.xz + vec2(0.0, e), t) - h) / e;
        amp = 0.8 / (1.0 + dist * 0.05);
    }
    var n = normalize(vec3(-g.x * amp, 1.0, -g.y * amp));
    // 落ちる幕：縦の筋が走る。模様は、落ちる速さで下へ流れる
    var strands = 0.0;
    if (fall) {
        let y = q0.y + (vnoise2(vec2(q0.x * 3.0 - flow_t * 4.0, q0.y * 4.0)) - 0.5) * 0.02;
        let a = vec2(y * 33.0, q0.x * 2.2 - flow_t * 4.4);
        let b = vec2(y * 83.0, q0.x * 5.0 - flow_t * 10.0);
        strands = vnoise2(a) * 0.6 + vnoise2(b) * 0.4;
        let next = vnoise2(a + vec2(0.25, 0.0)) * 0.6 + vnoise2(b + vec2(0.68, 0.0)) * 0.4;
        let sw = vec3(side.x, 0.0, side.y);
        n = normalize(normalize(in.world_normal) - sw * (next - strands) * mix(0.5, 1.3, upset));
    }

    // 屈折：水面の傾きの分だけ、底の見える位置がずれる
    let bend = n.xz * min(depth, 0.8) * 0.55;
    var uv1 = uv0;
    let c1 = position_world_to_clip(vec3(p.x + bend.x, p.y, p.z + bend.y));
    uv1 = ndc_to_uv(c1.xy / c1.w);
    // ずらした先が水面より手前の物なら、ずらさない
    if (deep_at(uv1) > in.position.z) { uv1 = uv0; }
    let under = min(scene(uv1), vec3(20.0));
    // 水の中を通る光。赤から先に消えるので、深いほど青緑に沈む。田は泥で濁る
    let path = depth * (1.0 / max(v.y, 0.18) * 0.72 + 1.1);
    // 泡を巻き込んだ水は、白く濁って底が見えない
    let milk = select(0.0, upset * upset, canal && !fall);
    let clear = (1.0 - milk * 0.8) * exp(-path * mix(vec3(3.4, 4.2, 6.5), vec3(1.05, 0.56, 0.72), speed));
    var body = mix(vec3(0.05, 0.036, 0.018), vec3(0.011, 0.026, 0.02), speed);

    // 泡：荒れた所で生まれ、流れに沿って細い筋になって消える
    var foam = 0.0;
    if (fall) {
        // 落ちるほど空気を巻き込んで白くなる
        foam = smoothstep(0.42, 0.8, strands + upset * 0.26) * mix(0.12, 0.8, upset);
    } else if (canal) {
        // 泡は、流れと同じ速さで下流へ運ばれながら、すき間が広がって消える
        let q = q0 - vec2(flow_t * 0.7, 0.0);
        let cover = saturate(upset * 1.02 + (fbm2(spin(q * vec2(1.6, 5.2), 0.35)) - 0.5) * mix(0.35, 1.5, upset) - 0.1);
        if (cover > 0.02) {
            let blur = smoothstep(3.0, 14.0, dist);
            if (blur < 1.0) {
                let cells = froth(q * vec2(27.0, 37.0)) * 0.55 + froth(spin(q * 83.0, 0.7)) * 0.45;
                foam = mix(smoothstep(1.0 - cover, 1.4 - cover * 0.75, cells + 0.1), cover * cover * 0.7, blur) * 0.8;
            } else {
                foam = cover * cover * 0.56;
            }
        }
        // 水面に浮いた、小さな気泡
        if (dist < 9.0) {
            let s = floor(q * 34.0);
            let one = q * 34.0 - s - vec2(hash21(s + 3.5), hash21(s + 9.5)) * 0.6 - 0.2;
            foam = max(foam, step(hash21(s + 71.5), 0.05 * smoothstep(0.45, 0.65, fbm2(spin(q * vec2(0.5, 3.0), 0.3)))) * smoothstep(0.2, 0.12, length(one)) * 0.45 * smoothstep(9.0, 3.0, dist));
        }
    } else if (speed > 0.0) {
        let streak = fbm2(vec2(q0.x * 0.55 - t * 1.1, q0.y * 2.3)) * 0.6 + upset * 0.62;
        if (streak > 0.58) {
            let lace = fbm2(vec2(q0.x * 3.3 - t * 2.3, q0.y * 5.6)) * 0.55 + vnoise2(vec2(q0.x * 12.0 - t * 5.5, q0.y * 17.0)) * 0.45;
            foam = speed * smoothstep(0.58, 0.95, streak) * smoothstep(0.34, 0.7, lace + upset * 0.12) * smoothstep(0.01, 0.06, depth);
        }
    }

    body = mix(body, vec3(0.15, 0.18, 0.155), milk * 0.75);
    let white = select(vec3(0.72, 0.76, 0.76), vec3(0.5, 0.53, 0.51), canal);
    let nv = saturate(dot(n, v));
    let fresnel = 0.02 + 0.98 * pow(1.0 - nv, 5.0);

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = vec4(mix(body * (1.0 - clear), white, foam), 1.0);
    pbr.material.perceptual_roughness = mix(0.09, 0.8, foam);
    pbr.material.metallic = 0.0;
    pbr.material.specular_transmission = 0.0;
    pbr.world_normal = select(vec3(0.0, 1.0, 0.0), normalize(in.world_normal), fall);
    pbr.N = n;
    // 空の映り込みは、下で自分で足す。太陽のきらめきだけを任せる
    pbr.specular_occlusion = 0.0;

    // 水面に映るもの
    var r = reflect(-v, n);
    r.y = max(r.y, 0.015);
    r = normalize(r);
    let m = mirror(p, r, dist, jit);
    var back = vec3(0.0);
    if (m.w < 1.0) {
        // 画面の外：低い角度では、空でなく山と森が映る
        var open = 1.0;
        var q = p;
        for (var k = 1; k < 12; k++) {
            q += r * f32(k) * 1.7;
            let gh = ground(q.xz);
            let canopy = select(0.0, 9.0, gh > p.y + 5.0 && fbm2(q.xz * 0.03) > 0.42);
            open = min(open, saturate((q.y - gh - canopy) * 0.6 + 0.5));
            if (open <= 0.0) { break; }
        }
        if (open > 0.0) {
            open = min(open, smoothstep(0.1, 0.28, r.y + (fbm2(r.xz * 5.0) - 0.5) * 0.12));
        }
        if (open >= 1.0) {
            back = sky_at(r);
        } else if (open <= 0.0) {
            back = sky_at(vec3(0.0, 1.0, 0.0)) * vec3(0.12, 0.17, 0.075) * mix(0.6, 1.4, fbm2(r.xz * 14.0));
        } else {
            let sky = sky_at(r);
            let woods = sky_at(vec3(0.0, 1.0, 0.0)) * vec3(0.12, 0.17, 0.075) * mix(0.6, 1.4, fbm2(r.xz * 14.0));
            back = mix(woods, sky, open);
        }
    }
    let shine = mix(back, m.rgb, m.w);

    var c = apply_pbr_lighting(pbr).rgb;
    c += under * clear * (1.0 - foam) * (1.0 - fresnel);
    c += shine * fresnel * (1.0 - foam * 0.85);
    // 岸のきわは、ぬれた土へなじむ
    c = mix(under * mix(1.0, 0.62, speed), c, smoothstep(0.0, 0.035, depth));
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, vec4(c, 1.0));
    return out;
}
