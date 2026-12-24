// FSR が画面の細かさで組み直した絵に、光のにじみを重ねて、階調を付ける。

import super::tone::grade;
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var full: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var samp: sampler;
// にじみを掛けたあとと、掛ける前の、小さい絵
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var lit: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var keep: texture_2d<f32>;
// x = にじみの強さ、y = 鮮鋭化の強さ（DLSS は自分で締めるので 0）
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> look: vec4<f32>;

// 画面の細かさの絵。目で見た明るさに近く、あとで元へ戻せる尺度にする（upscale.wesl と同じ）
fn at(p: vec2<i32>) -> vec3<f32> {
    let c = max(textureLoad(full, clamp(p, vec2(0), vec2<i32>(textureDimensions(full)) - 1), 0).rgb, vec3(0.0));
    return sqrt(c / (0.6 + max(c.r, max(c.g, c.b))));
}
fn back(v: vec3<f32>) -> vec3<f32> {
    let c = v * v;
    return c * 0.6 / max(1.0 - max(c.r, max(c.g, c.b)), 1e-3);
}
// 輪郭を締める。AMD FidelityFX の RCAS と同じ考え方で、上下左右の4点の範囲からはみ出さない強さに抑える。
// FSR の部品に任せると、画面の大きさの段が1つ増える
fn sharpen(p: vec2<i32>) -> vec3<f32> {
    let e = at(p);
    let b = at(p + vec2(0, -1)); let d = at(p + vec2(-1, 0)); let f = at(p + vec2(1, 0)); let h = at(p + vec2(0, 1));
    let lo = min(min(b, d), min(f, h));
    let hi = max(max(b, d), max(f, h));
    let k = max(-min(lo, e) / (4.0 * hi + 1e-4), (1.0 - max(hi, e)) / (4.0 * lo - 4.0 - 1e-4));
    let w = max(-0.1875, min(max(k.r, max(k.g, k.b)), 0.0)) * look.y;
    return back(saturate((w * (b + d + f + h) + e) / (4.0 * w + 1.0)));
}

// Bevy のにじみは「元の絵 ×(1 − 強さ)＋ ぼかした絵 × 強さ」。ぼかした絵の分だけを取り出す
fn blur_from(uv: vec2<f32>, k: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(lit, samp, uv, 0.0).rgb - k * (1.0 - look.x);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = vec2<i32>(in.uv * vec2<f32>(textureDimensions(full)));
    var c: vec3<f32>;
    if (look.y > 0.0) { c = sharpen(p); } else { c = textureLoad(full, clamp(p, vec2(0), vec2<i32>(textureDimensions(full)) - 1), 0).rgb; }
    let soft = textureSampleLevel(keep, samp, in.uv, 0.0).rgb;
    var glow = blur_from(in.uv, soft);
    // 電球のように明るすぎる所では、16bit 小数の刻みが粗く、引き算の答えがずれて、縁に点が出る。
    // 明るさだけを使って、色合いは元の絵からとる。まわりの8点の平均（刻みの細かい、暗い所ほど重い）を下回らせない
    let hot = smoothstep(4.0, 20.0, max(soft.r, max(soft.g, soft.b)));
    if (hot > 0.0) {
        const LUMA = vec3(0.2126, 0.7152, 0.0722);
        const DIRS = array<vec2<f32>, 8>(
            vec2(1.0, 0.0), vec2(0.70710678, 0.70710678), vec2(0.0, 1.0), vec2(-0.70710678, 0.70710678),
            vec2(-1.0, 0.0), vec2(-0.70710678, -0.70710678), vec2(0.0, -1.0), vec2(0.70710678, -0.70710678),
        );
        let d = 3.0 / vec2<f32>(textureDimensions(keep));
        var sum = vec4(0.0);
        for (var i = 0; i < 8; i++) {
            let uv = in.uv + DIRS[i] * d;
            let k = textureSampleLevel(keep, samp, uv, 0.0).rgb;
            let w = 1.0 / (0.1 + dot(k, k));
            sum += vec4(blur_from(uv, k) * w, w);
        }
        let y = max(dot(glow, LUMA), dot(sum.rgb / sum.w, LUMA));
        glow = mix(glow, soft / max(dot(soft, LUMA), 1e-4) * y, hot);
    }
    return vec4(grade(c * (1.0 - look.x) + max(glow, vec3(0.0))), 1.0);
}
