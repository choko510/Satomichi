// 水面。さざ波、深さによる色、浅瀬の白波、山の映り込み。

import super::common::{vnoise2, fbm2};
import bevy_pbr::render::{
    mesh_view_bindings::{view, globals},
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(101) var heights: texture_2d<f32>;

fn ground(xz: vec2<f32>) -> f32 {
    let g = xz * 4.0;
    let i = clamp(vec2<i32>(floor(g)), vec2(0), vec2<i32>(textureDimensions(heights)) - 2);
    let f = saturate(g - vec2<f32>(i));
    let a = mix(textureLoad(heights, i, 0).r, textureLoad(heights, i + vec2(1, 0), 0).r, f.x);
    let b = mix(textureLoad(heights, i + vec2(0, 1), 0).r, textureLoad(heights, i + vec2(1, 1), 0).r, f.x);
    return mix(a, b, f.y);
}

// q は「流れに沿った距離、流れの中心からの横の距離」。曲がるところでも模様がゆがまない。
fn waves(p: vec2<f32>, q: vec2<f32>, speed: f32, t: f32) -> f32 {
    let a = vnoise2(vec2(q.x * 0.9 - t * 1.5 * speed, q.y * 2.0)) * 0.5
        + vnoise2(vec2(q.x * 2.3 - t * 2.6 * speed, q.y * 4.1 + 9.0)) * 0.28
        + vnoise2(vec2(q.x * 5.7 - t * 3.9 * speed, q.y * 8.3 + 3.0)) * 0.14;
    let still = (vnoise2(p * 1.6 + vec2(t * 0.35, t * 0.22)) + vnoise2(p * 3.4 - vec2(t * 0.28, t * 0.4)) * 0.5) * 0.08;
    return mix(still, a, speed);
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
    let depth = p.y - ground(p.xz);
    if (depth < 0.0) { discard; }
    let t = globals.time;
    let dist = distance(p, view.world_position.xyz);
    let e = 0.06 + dist * 0.002;
    // 傾きは流れの座標で求め、あとで世界の向きに直す
    let h = waves(p.xz, q0, speed, t);
    let ds = (waves(p.xz + dir * e, q0 + vec2(e, 0.0), speed, t) - h) / e;
    let dl = (waves(p.xz + side * e, q0 + vec2(0.0, e), speed, t) - h) / e;
    let g = (dir * ds + side * dl);
    let shallow = 1.0 - smoothstep(0.1, 0.55, depth);
    let amp = mix(0.05, 0.2 + shallow * 0.15, speed) / (1.0 + dist * 0.012);
    let n = normalize(vec3(-g.x * amp, 1.0, -g.y * amp));

    // 水の中を通る光。浅いほど川底が見える
    let path = depth / max(v.y, 0.12);
    let clear = exp(-path * mix(2.6, 1.15, speed));
    let body = mix(vec3(0.055, 0.05, 0.028), vec3(0.018, 0.05, 0.043), speed);
    let foam_n = fbm2(vec2(q0.x * 0.8 - t * 1.25, q0.y * 2.6));
    // 白波：流れの筋の中に、細かい泡の網目がある
    let lace = fbm2(vec2(q0.x * 3.1 - t * 2.1, q0.y * 7.0)) * 0.6 + vnoise2(vec2(q0.x * 11.0 - t * 5.0, q0.y * 19.0)) * 0.4;
    let foam = speed * smoothstep(0.52, 0.8, foam_n + shallow * 0.2) * smoothstep(0.36, 0.68, lace) * smoothstep(0.02, 0.12, depth) * 0.7;

    let nv = saturate(dot(n, v));
    let fresnel = 0.02 + 0.98 * pow(1.0 - nv, 5.0);

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = vec4(mix(body, vec3(0.75, 0.8, 0.8), foam), 1.0);
    pbr.material.perceptual_roughness = mix(0.07, 0.6, foam);
    pbr.material.metallic = 0.0;
    pbr.world_normal = vec3(0.0, 1.0, 0.0);
    pbr.N = n;
    // 水面に映るもの：低い角度では空でなく山と森。地形の高さをたどって調べる
    let r = reflect(-v, n);
    var sky = 1.0;
    var q = p;
    for (var k = 1; k < 12; k++) {
        q += r * f32(k) * 1.7;
        let canopy = select(0.0, 9.0, fbm2(q.xz * 0.03) > 0.42 && ground(q.xz) > p.y + 5.0);
        sky = min(sky, saturate((q.y - ground(q.xz) - canopy) * 0.6 + 0.5));
    }
    sky = min(sky, smoothstep(0.1, 0.28, r.y + (fbm2(r.xz * 5.0) - 0.5) * 0.12));
    pbr.specular_occlusion *= mix(0.09, 1.0, sky);
    var out: FragmentOutput;
    var c = apply_pbr_lighting(pbr);
    let a = saturate(1.0 - clear * (1.0 - fresnel)) ;
    c.a = max(a, foam) * smoothstep(0.0, 0.05, depth);
    c = vec4(c.rgb, c.a);
    out.color = main_pass_post_lighting_processing(pbr, c);
    return out;
}
