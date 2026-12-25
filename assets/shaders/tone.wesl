// 階調。写真のフィルムに合わせた曲線で、光の強さを画面の明るさへ移す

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
    const CONTRAST = 1.27;
    const KEEP = 0.35;
    // 夕空のように、まわりより何倍も明るい所は、白く飛ぶ前になだらかに抑える
    const TOP = 0.5;
    const SOFT = 0.17;
    let y0 = max(dot(light, vec3(0.2126, 0.7152, 0.0722)), 1e-6);
    let y = select(y0, TOP + SOFT * log(1.0 + (y0 - TOP) / SOFT), y0 > TOP);
    // 坑内から見た外のように、けた違いに明るい所は、色が抜けて白へ近づく
    let c = mix(light, vec3(y0), 0.75 * smoothstep(1.2, 6.0, y0)) * (y / y0);
    // 日陰は、まっ黒な所を残したまま、中が見えるところまで起こす
    let lift = 1.0 + 0.55 * smoothstep(0.002, 0.012, y) * (1.0 - smoothstep(0.03, 0.12, y));
    let x = c * lift * (GAIN * pow(max(y, 0.034) / MID, CONTRAST - 1.0));
    let l = max(dot(x, vec3(0.2126, 0.7152, 0.0722)), 1e-6);
    let whole = film(vec3(l)).x;
    let o = mix(film(x), min(x * (whole / l), vec3(1.0)), mix(KEEP * (1.0 - whole), 0.6, smoothstep(0.55, 0.85, whole)) * (1.0 - smoothstep(1.2, 4.0, y0)));
    let g = dot(o, vec3(0.2126, 0.7152, 0.0722));
    // 日陰は空の青を拾うが、写真ではほとんど色が残らない。暗い所ほど、青みだけを抜く
    let cool = smoothstep(0.0, 0.25, (min(o.g, o.b) - o.r) / max(g, 1e-4)) * smoothstep(-0.1, 0.05, (o.b - o.g) / max(g, 1e-4) + 0.12);
    return saturate(mix(o, vec3(g), 0.6 * cool * (1.0 - smoothstep(0.03, 0.14, g))));
}
