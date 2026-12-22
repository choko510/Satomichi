// 工具の形までの距離。sim_core/src/shape.rs と同じ手順。
// 掘った空間（c）との小さい方を取り、1ブロック分をまとめて計算する。

struct Tool {
    center: vec4<i32>,
    ax: vec4<i32>,
    ay: vec4<i32>,
    az: vec4<i32>,
    half: vec4<i32>, // w = 角の丸み
    origin: vec4<i32>, // 計算する範囲の始まり（マス）。w = 1辺のマス数
}

@group(0) @binding(0) var<uniform> T: Tool;
@group(0) @binding(1) var<storage, read_write> dist: array<i32>;

fn isqrt(v: u32) -> u32 {
    var rem = v;
    var res = 0u;
    var bit = 1u << 30u;
    while (bit > rem) { bit = bit >> 2u; }
    while (bit != 0u) {
        if (rem >= res + bit) {
            rem -= res + bit;
            res = (res >> 1u) + bit;
        } else {
            res = res >> 1u;
        }
        bit = bit >> 2u;
    }
    return res;
}

fn along(p: vec3<i32>, a: vec3<i32>) -> i32 {
    return abs((p.x * a.x + p.y * a.y + p.z * a.z) >> 10u);
}

@compute @workgroup_size(4, 4, 4)
fn carve(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = u32(T.origin.w);
    if (any(id >= vec3(n))) { return; }
    let p = (T.origin.xyz + vec3<i32>(id)) * 256 - T.center.xyz;
    let q = vec3(along(p, T.ax.xyz), along(p, T.ay.xyz), along(p, T.az.xyz)) - T.half.xyz;
    let o = vec3<u32>(max(q, vec3(0)));
    let d = i32(isqrt(o.x * o.x + o.y * o.y + o.z * o.z)) + min(max(q.x, max(q.y, q.z)), 0) - T.half.w;
    let i = (id.y * n + id.z) * n + id.x;
    dist[i] = min(dist[i], d / 8);
}
