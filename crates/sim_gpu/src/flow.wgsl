// 土の流れ。sim_core/src/flow.rs と同じ式を、32bit の整数だけで計算する。
// 「計算」と「反映」を別のパスに分け、処理の順番で結果が変わらないようにしている。

struct Params { size: u32, pad0: u32, pad1: u32, pad2: u32 }

@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read> bedrock: array<i32>;
@group(0) @binding(2) var<storage, read_write> soil: array<u32>;
@group(0) @binding(3) var<storage, read_write> cell_meta: array<u32>;
@group(0) @binding(4) var<storage, read_write> flows: array<array<u32, 8>>;
@group(0) @binding(5) var<storage, read_write> next_meta: array<u32>;
@group(0) @binding(6) var<storage, read> repose: array<i32, 16>;

const LOOSENED = array<u32, 8>(2u, 2u, 2u, 3u, 4u, 5u, 6u, 3u);
const DX = array<i32, 8>(1, -1, 0, 0, 1, -1, 1, -1);
const DZ = array<i32, 8>(0, 0, 1, -1, 1, -1, -1, 1);

fn inside(p: vec2<i32>) -> bool {
    return p.x >= 0 && p.y >= 0 && p.x < i32(P.size) && p.y < i32(P.size);
}
fn index(p: vec2<i32>) -> u32 { return u32(p.y) * P.size + u32(p.x); }

@compute @workgroup_size(8, 8)
fn compute_flow(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec2<i32>(id.xy);
    if (!inside(p)) { return; }
    let i = index(p);
    var f = array<u32, 8>();
    let s = soil[i];
    if (s > 0u) {
        let m = cell_meta[i];
        let kind = min(m & 255u, 7u);
        // 割り算は符号なしのうちに済ませる。`i32(...) / 4` と書くと、m の最上位ビットが立つときに
        // DX12（FXC）が誤った値を返す（RTX・Radeon の両方で確認）
        let firm = 256 + i32(((m >> 16u) & 255u) >> 2u);
        let lim = repose[kind] / 64 * firm / 4;
        let lim_d = repose[kind + 8u] / 64 * firm / 4;
        let h = bedrock[i] + i32(s);
        var sum = 0u;
        for (var k = 0; k < 8; k++) {
            let q = p + vec2(DX[k], DZ[k]);
            if (!inside(q)) { continue; }
            let j = index(q);
            let d = h - (bedrock[j] + i32(soil[j]));
            if (k < 4) {
                let e = d - lim;
                if (e > 0) { f[k] = u32(e) >> 4u; }
            } else {
                let e = d - lim_d;
                if (e > 0) { f[k] = u32(e) >> 5u; }
            }
            sum += f[k];
        }
        if (sum > s) {
            var q = 0u;
            if (s < 16777216u) { q = (s << 8u) / sum; } else { q = s / ((sum >> 8u) + 1u); }
            for (var k = 0; k < 8; k++) { f[k] = (f[k] * q) >> 8u; }
        }
    }
    flows[i] = f;
}

@compute @workgroup_size(8, 8)
fn apply_flow(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec2<i32>(id.xy);
    if (!inside(p)) { return; }
    let i = index(p);
    var out = 0u;
    for (var k = 0; k < 8; k++) { out += flows[i][k]; }
    var total = 0u;
    var best = 0u;
    var best_meta = 0u;
    for (var k = 0; k < 8; k++) {
        let q = p + vec2(DX[k], DZ[k]);
        if (!inside(q)) { continue; }
        let j = index(q);
        let v = flows[j][k ^ 1];
        total += v;
        if (v > best) { best = v; best_meta = cell_meta[j]; }
    }
    let m = cell_meta[i];
    var n = m;
    let remain = soil[i] - out;
    if (total > 0u) {
        var kind = m & 255u;
        var moist = (m >> 8u) & 255u;
        let fresh = min((m >> 24u) + (total >> 5u), 255u);
        if (best > remain || fresh > 160u) {
            kind = LOOSENED[min(best_meta & 255u, 7u)];
            moist = (best_meta >> 8u) & 255u;
        }
        let comp = (m >> 16u) & 255u;
        n = kind | (moist << 8u) | ((comp - min(comp, total >> 4u)) << 16u) | (fresh << 24u);
    }
    next_meta[i] = n;
    soil[i] = remain + total;
}

@compute @workgroup_size(8, 8)
fn commit_meta(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec2<i32>(id.xy);
    if (!inside(p)) { return; }
    let i = index(p);
    cell_meta[i] = next_meta[i];
}
