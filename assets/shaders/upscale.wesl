// 小さく描いた画面を、輪郭に沿って拡大する。
// AMD FidelityFX Super Resolution 1（MIT）の EASU と同じ考え方で書き直したもの：
// まわりの明るさの変わり方から輪郭の向きを求め、輪郭に沿って長く、直角には短い窓で12点を混ぜる。

import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var screen: texture_2d<f32>;

struct Dir { d: vec2<f32>, len: f32 }

// ---- 階調。写真のフィルムに合わせた曲線で、光の強さを画面の明るさへ移す ----

// 内田の曲線（Gran Turismo Sport、CEDEC 2017）：足、まっすぐな中間、肩をなめらかにつなぐ
fn film(x: vec3<f32>) -> vec3<f32> {
    const P = 1.0;
    const A = 1.0;
    const M = 0.2;
    const L = 0.32;
    const C = 1.36;
    const L0 = (P - M) * L / A;
    const S0 = M + L0;
    const S1 = M + A * L0;
    const C2 = A * P / (P - S1);
    let w0 = 1.0 - smoothstep(vec3(0.0), vec3(M), x);
    let w2 = step(vec3(M + L0), x);
    let toe = M * pow(max(x, vec3(0.0)) / M, vec3(C));
    let shoulder = P - (P - S1) * exp(-C2 * (x - S0) / P);
    return toe * w0 + (M + A * (x - M)) * (1.0 - w0 - w2) + shoulder * w2;
}
// 明暗の差を、中間の明るさを軸に広げてから曲線を掛ける。色ごとに掛けると鮮やかに、明るさだけに掛けると色が保たれるので、混ぜる
fn grade(light: vec3<f32>) -> vec3<f32> {
    const MID = 0.17;
    const GAIN = 0.8;
    const CONTRAST = 1.17;
    const KEEP = 0.35;
    const VIVID = 1.0;
    // 夕空のように、まわりより何倍も明るい所は、白く飛ぶ前になだらかに抑える
    const TOP = 0.5;
    const SOFT = 0.17;
    let y0 = max(dot(light, vec3(0.2126, 0.7152, 0.0722)), 1e-6);
    let y = select(y0, TOP + SOFT * log(1.0 + (y0 - TOP) / SOFT), y0 > TOP);
    // 坑内から見た外のように、けた違いに明るい所は、色が抜けて白へ近づく
    let c = mix(light, vec3(y0), 0.75 * smoothstep(1.2, 6.0, y0)) * (y / y0);
    // 日陰は、まっ黒な所を残したまま、中が見えるところまで起こす
    let lift = 1.0 + 0.75 * smoothstep(0.002, 0.012, y) * (1.0 - smoothstep(0.03, 0.12, y));
    let x = c * lift * (GAIN * pow(max(y, 0.034) / MID, CONTRAST - 1.0));
    let l = max(dot(x, vec3(0.2126, 0.7152, 0.0722)), 1e-6);
    let whole = film(vec3(l)).x;
    let o = mix(film(x), min(x * (whole / l), vec3(1.0)), mix(KEEP * (1.0 - whole), 0.6, smoothstep(0.55, 0.85, whole)) * (1.0 - smoothstep(1.2, 4.0, y0)));
    let g = dot(o, vec3(0.2126, 0.7152, 0.0722));
    return saturate(mix(vec3(g), o, VIVID));
}

fn at(p: vec2<i32>) -> vec3<f32> {
    let m = vec2<i32>(textureDimensions(screen)) - 1;
    // 目で見た明るさに近く、あとで元へ戻せる尺度で混ぜる。階調の曲線は重いので、混ぜたあとに1回だけ掛ける
    let c = max(textureLoad(screen, clamp(p, vec2(0), m), 0).rgb, vec3(0.0));
    return sqrt(c / (0.6 + max(c.r, max(c.g, c.b))));
}
fn back(v: vec3<f32>) -> vec3<f32> {
    let c = v * v;
    return c * 0.6 / max(1.0 - max(c.r, max(c.g, c.b)), 1e-3);
}
fn luma(c: vec3<f32>) -> f32 { return c.g + 0.5 * (c.r + c.b); }

// 十字に並んだ5点（上 左 中 右 下）から、向きと輪郭らしさを足し込む
fn edge(o: ptr<function, Dir>, w: f32, u: f32, l: f32, c: f32, r: f32, d: f32) {
    let dx = r - l;
    let dy = d - u;
    let ax = saturate(abs(dx) / max(max(abs(r - c), abs(c - l)), 1e-4));
    let ay = saturate(abs(dy) / max(max(abs(d - c), abs(c - u)), 1e-4));
    (*o).d += vec2(dx, dy) * w;
    (*o).len += (ax * ax + ay * ay) * w;
}

fn tap(sum: ptr<function, vec4<f32>>, off: vec2<f32>, dir: vec2<f32>, len: vec2<f32>, lob: f32, clp: f32, c: vec3<f32>) {
    let v = vec2(dot(off, dir), dot(off, vec2(-dir.y, dir.x))) * len;
    let d2 = min(dot(v, v), clp);
    // ランチョス窓の近似
    let a = 0.4 * d2 - 1.0;
    let b = lob * d2 - 1.0;
    let w = (25.0 / 16.0 * a * a - 9.0 / 16.0) * b * b;
    *sum += vec4(c * w, w);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(screen));
    let p = in.uv * size - 0.5;
    let i = vec2<i32>(floor(p));
    let f = p - floor(p);
    //     b c
    //   e f g h
    //   i j k l
    //     n o
    let b = at(i + vec2(0, -1)); let c = at(i + vec2(1, -1));
    let e = at(i + vec2(-1, 0)); let ff = at(i); let g = at(i + vec2(1, 0)); let h = at(i + vec2(2, 0));
    let ii = at(i + vec2(-1, 1)); let j = at(i + vec2(0, 1)); let k = at(i + vec2(1, 1)); let l = at(i + vec2(2, 1));
    let n = at(i + vec2(0, 2)); let o = at(i + vec2(1, 2));
    let lb = luma(b); let lc = luma(c); let le = luma(e); let lf = luma(ff); let lg = luma(g); let lh = luma(h);
    let li = luma(ii); let lj = luma(j); let lk = luma(k); let ll = luma(l); let ln = luma(n); let lo = luma(o);
    var q = Dir(vec2(0.0), 0.0);
    edge(&q, (1.0 - f.x) * (1.0 - f.y), lb, le, lf, lg, lj);
    edge(&q, f.x * (1.0 - f.y), lc, lf, lg, lh, lk);
    edge(&q, (1.0 - f.x) * f.y, lf, li, lj, lk, ln);
    edge(&q, f.x * f.y, lg, lj, lk, ll, lo);
    let d2 = dot(q.d, q.d);
    let dir = select(q.d / sqrt(max(d2, 1e-9)), vec2(1.0, 0.0), d2 < 1.0 / 32768.0);
    let s = q.len * 0.5;
    let sharp = s * s;
    let stretch = 1.0 / max(abs(dir.x), abs(dir.y));
    let len = vec2(1.0 + (stretch - 1.0) * sharp, 1.0 - 0.5 * sharp);
    let lob = 0.5 + (0.25 - 0.04 - 0.5) * sharp;
    let clp = 1.0 / lob;
    var sum = vec4(0.0);
    tap(&sum, vec2(0.0, -1.0) - f, dir, len, lob, clp, b);
    tap(&sum, vec2(1.0, -1.0) - f, dir, len, lob, clp, c);
    tap(&sum, vec2(-1.0, 1.0) - f, dir, len, lob, clp, ii);
    tap(&sum, vec2(0.0, 1.0) - f, dir, len, lob, clp, j);
    tap(&sum, vec2(0.0, 0.0) - f, dir, len, lob, clp, ff);
    tap(&sum, vec2(-1.0, 0.0) - f, dir, len, lob, clp, e);
    tap(&sum, vec2(1.0, 1.0) - f, dir, len, lob, clp, k);
    tap(&sum, vec2(2.0, 1.0) - f, dir, len, lob, clp, l);
    tap(&sum, vec2(2.0, 0.0) - f, dir, len, lob, clp, h);
    tap(&sum, vec2(1.0, 0.0) - f, dir, len, lob, clp, g);
    tap(&sum, vec2(1.0, 2.0) - f, dir, len, lob, clp, o);
    tap(&sum, vec2(0.0, 2.0) - f, dir, len, lob, clp, n);
    // にじみ（元の4点の範囲を超える値）を抑える
    let lo4 = min(min(ff, g), min(j, k));
    let hi4 = max(max(ff, g), max(j, k));
    let v = clamp(sum.rgb / sum.w, lo4, hi4);
    return vec4(grade(back(v)), 1.0);
}
