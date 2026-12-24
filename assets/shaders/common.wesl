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
// 8つの角の乱数は hash31 と同じ値。角どうしで同じ計算をまとめて、手間を半分以下にしてある
fn vnoise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let a = fract(i * 0.1031);
    let b = fract((i + 1.0) * 0.1031);
    let x = vec4(a.x, b.x, a.x, b.x);
    let z = vec4(a.z, a.z, b.z, b.z);
    let xz = 2.0 * x * z + 31.32 * (x + z);
    let d0 = xz + a.y * (a.y + 31.32);
    let d1 = xz + b.y * (b.y + 31.32);
    let h = mix(fract((x + a.y + 2.0 * d0) * (z + d0)), fract((x + b.y + 2.0 * d1) * (z + d1)), u.y);
    let g = mix(h.xz, h.yw, u.x);
    return mix(g.x, g.y, u.z);
}
// 3つの値を1回で作る。座標をゆがめるときに使う
fn vnoise33(p: vec3<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let a = fract(i * 0.1031);
    let b = fract((i + 1.0) * 0.1031);
    let x = vec4(a.x, b.x, a.x, b.x);
    let z = vec4(a.z, a.z, b.z, b.z);
    let xz = 2.0 * x * z + 31.32 * (x + z);
    let d0 = xz + a.y * (a.y + 31.32);
    let d1 = xz + b.y * (b.y + 31.32);
    let h0 = (x + a.y + 2.0 * d0) * (z + d0);
    let h1 = (x + b.y + 2.0 * d1) * (z + d1);
    let w = vec4((1.0 - u.x) * (1.0 - u.z), u.x * (1.0 - u.z), (1.0 - u.x) * u.z, u.x * u.z);
    let w0 = w * (1.0 - u.y);
    let w1 = w * u.y;
    return vec3(dot(fract(h0), w0) + dot(fract(h1), w1), dot(fract(h0 * 1.37), w0) + dot(fract(h1 * 1.37), w1), dot(fract(h0 * 1.91), w0) + dot(fract(h1 * 1.91), w1));
}
fn vnoise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let a = fract(i * 0.1031);
    let b = fract((i + 1.0) * 0.1031);
    let x = vec4(a.x, b.x, a.x, b.x);
    let y = vec4(a.y, a.y, b.y, b.y);
    let d = x * (2.0 * y + x) + 33.33 * (2.0 * x + y);
    let h = fract((x + y + 2.0 * d) * (x + d));
    let g = mix(h.xz, h.yw, u.x);
    return mix(g.x, g.y, u.y);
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
    if (inside <= 0.0) { return vec4(0.0, 0.0, 0.0, outside); }
    let v = textureSampleLevel(vol, samp, uvw, 0.0);
    return mix(vec4(0.0, 0.0, 0.0, outside), v, inside);
}
