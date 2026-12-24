// FSR が画面の細かさで組み直した絵に、光のにじみを重ねて、階調を付ける。

import super::tone::grade;
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var full: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var samp: sampler;
// にじみを掛けたあとと、掛ける前の、小さい絵
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var lit: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var keep: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> bloom: f32;

// Bevy のにじみは「元の絵 ×(1 − 強さ)＋ ぼかした絵 × 強さ」。ぼかした絵の分だけを取り出す
fn blur(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(lit, samp, uv, 0.0).rgb - textureSampleLevel(keep, samp, uv, 0.0).rgb * (1.0 - bloom);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let c = textureLoad(full, clamp(vec2<i32>(in.uv * vec2<f32>(textureDimensions(full))), vec2(0), vec2<i32>(textureDimensions(full)) - 1), 0).rgb;
    let soft = textureSampleLevel(keep, samp, in.uv, 0.0).rgb;
    var glow = blur(in.uv);
    // 電球のように明るすぎる所では、16bit 小数の刻みが粗く、引き算の答えがずれて、縁に点が出る。
    // 明るさだけを使って、色合いは元の絵からとる。まわりの8点の平均（刻みの細かい、暗い所ほど重い）を下回らせない
    let hot = smoothstep(4.0, 20.0, max(soft.r, max(soft.g, soft.b)));
    if (hot > 0.0) {
        const LUMA = vec3(0.2126, 0.7152, 0.0722);
        let d = 3.0 / vec2<f32>(textureDimensions(keep));
        var sum = vec4(0.0);
        for (var i = 0; i < 8; i++) {
            let a = f32(i) * 0.7853982;
            let uv = in.uv + vec2(cos(a), sin(a)) * d;
            let k = textureSampleLevel(keep, samp, uv, 0.0).rgb;
            let w = 1.0 / (0.1 + dot(k, k));
            sum += vec4(blur(uv) * w, w);
        }
        let y = max(dot(glow, LUMA), dot(sum.rgb / sum.w, LUMA));
        glow = mix(glow, soft / max(dot(soft, LUMA), 1e-4) * y, hot);
    }
    return vec4(grade(c * (1.0 - bloom) + max(glow, vec3(0.0))), 1.0);
}
