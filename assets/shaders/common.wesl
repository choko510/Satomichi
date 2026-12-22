// 共通の道具：ノイズ、坑内の光。

fn hash31(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}
fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn vnoise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash31(i), hash31(i + vec3(1.0, 0.0, 0.0)), u.x);
    let b = mix(hash31(i + vec3(0.0, 1.0, 0.0)), hash31(i + vec3(1.0, 1.0, 0.0)), u.x);
    let c = mix(hash31(i + vec3(0.0, 0.0, 1.0)), hash31(i + vec3(1.0, 0.0, 1.0)), u.x);
    let d = mix(hash31(i + vec3(0.0, 1.0, 1.0)), hash31(i + vec3(1.0, 1.0, 1.0)), u.x);
    return mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}
fn vnoise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash21(i), hash21(i + vec2(1.0, 0.0)), u.x), mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), u.x), u.y);
}
fn fbm3(p: vec3<f32>) -> f32 {
    return vnoise3(p) * 0.53 + vnoise3(p * 2.03 + 17.1) * 0.27 + vnoise3(p * 4.11 + 5.3) * 0.2;
}
fn fbm2(p: vec2<f32>) -> f32 {
    return vnoise2(p) * 0.53 + vnoise2(p * 2.03 + 17.1) * 0.27 + vnoise2(p * 4.11 + 5.3) * 0.2;
}

// 坑内の光。CPU で岩の形をたどって作った格子を読む。
// rgb = 照明の1回反射（照度 lux）、a = 空がどれだけ見えるか
fn cave_light(vol: texture_3d<f32>, samp: sampler, p: vec3<f32>, n: vec3<f32>, origin: vec4<f32>, size: vec4<f32>, outside: f32) -> vec4<f32> {
    let uvw = (p + n * origin.w - origin.xyz) / size.xyz;
    let edge = min(min(uvw, 1.0 - uvw), vec3(0.5));
    let inside = smoothstep(0.0, 0.04, min(edge.x, min(edge.y, edge.z)));
    let v = textureSampleLevel(vol, samp, uvw, 0.0);
    return mix(vec4(0.0, 0.0, 0.0, outside), v, inside);
}
