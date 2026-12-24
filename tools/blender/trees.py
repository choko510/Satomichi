"""木と下草。枝の絵を貼った板を組み合わせ、近と中の2段階で作る。遠くは、16方向から撮った絵（imp_*）を1枚の板に貼る。
頂点色：R=内側の暗さ、G=風のゆれやすさ、B=枝ごとの位相。UV1：x=絵の番号（28〜31 は幹の種類）、y=1なら幹。"""
src = open(__file__.replace("trees.py", "foliage.py"), encoding="utf8").read()
_n = __name__; __name__ = "lib"; __file__ = __file__.replace("trees.py", "foliage.py"); exec(compile(src, __file__, "exec")); __name__ = _n
LAYER = dict(cedar_a=0, cedar_b=1, broad_a=2, broad_b=3, bush=4, imp_cedar=5, imp_cedar_tall=6, imp_broad=7, fern=8, blades=9, maple=10, pine=11, bamboo=12, herb=13, susuki=14,
             imp_cedar_old=15, imp_hinoki=16, imp_konara=17, imp_maple=18, imp_pine=19, imp_bamboo=20, imp_shii=21, imp_bush=22, imp_meadow=23, imp_susuki=24, weed_a=25, weed_b=26, weed_c=27)
LEAF = ("cedar_a", "cedar_b", "broad_a", "broad_b", "bush", "maple", "pine", "bamboo", "blades", "susuki", "weed_a", "weed_b", "weed_c")
PINE, BAMBOO, GREY, CEDAR = 28, 29, 30, 31  # 幹の種類

class Tree:
    rough = 0.35  # 板そのものの向きを、面の向きにどれだけ混ぜるか
    def __init__(s): s.v, s.f, s.uv, s.uv1, s.c, s.n = [], [], [], [], [], []
    def quad(s, P, UV, layer, C, N, trunk=0):
        b = len(s.v); s.v += [tuple(p) for p in P]; s.n += [tuple(n) for n in N]; s.uv += UV; s.uv1 += [(layer, trunk)] * len(P); s.c += C; s.f.append(tuple(range(b, b + len(P))))
    def trunk(s, pts, rad, seg=9, vs=0.35, kind=31, flute=0.0):
        """幹。flute > 0 なら、縦のみぞで断面をでこぼこにする。"""
        P = [Vector(p) for p in pts]; acc = 0; ph = rnd.random() * 6; wob = lambda t: 1 + flute * (math.sin(t * 3 + ph) * 0.6 + math.sin(t * 5 + ph * 2.3) * 0.4)
        for i in range(len(P) - 1):
            a, b = P[i], P[i + 1]; L = (b - a).length
            for k in range(seg):
                q = []; n = []
                for (p, r, kk) in ((a, rad[i], k), (a, rad[i], k + 1), (b, rad[i + 1], k + 1), (b, rad[i + 1], k)):
                    t = kk * math.tau / seg; o = Vector((math.cos(t), math.sin(t), 0)); root = max(0.0, 1 - max(p.z, 0) / 0.9) ** 2 * (flute > 0); q.append(p + o * r * (wob(t) + root * (0.2 * math.sin(t * 5 + ph) + 0.12 * math.sin(t * 3 + ph * 1.7)))); n.append(o)
                w0, w1 = (a.z / 20) ** 2, (b.z / 20) ** 2
                s.quad(q, [(k / seg * 2, acc * vs), ((k + 1) / seg * 2, acc * vs), ((k + 1) / seg * 2, (acc + L) * vs), (k / seg * 2, (acc + L) * vs)], kind, [(0.8, w0, 0, 1)] * 2 + [(0.6, w1, 0, 1)] * 2, n, 1)
            acc += L
    def spray(s, p, d, L, W, layer, axis_z, droop=0.25, seg=3, roll=0.0, ao=(0.4, 1.0), flip=False, u0=0.0, u1=1.0, soft=None, wind=None):
        """枝1本分の板。根元 p から d の向きへ、重みで垂れながら伸びる。"""
        p, d = Vector(p), Vector(d).normalized(); side = d.cross(Vector((0, 0, 1)))
        if side.length < 0.05: side = Vector((1, 0, 0))
        side = Matrix.Rotation(roll, 3, d) @ side.normalized(); ph = rnd.random(); up = side.cross(d)
        rows = []
        for i in range(seg + 1):
            t = i / seg; c = p + d * L * t - Vector((0, 0, 1)) * droop * L * t * t
            hang = -up * W * 0.10; rows.append((t, c, hang))
        for (t0, c0, h0), (t1, c1, h1) in zip(rows, rows[1:]):
            P, U, C, N = [], [], [], []
            for t, c, h, sx in ((t0, c0, h0, -1), (t0, c0, h0, 1), (t1, c1, h1, 1), (t1, c1, h1, -1)):
                q = c + side * sx * W / 2 + h; P.append(q); U.append(((u0 if (sx < 0) != flip else u1), t))
                o = (soft(q) if soft else Vector((q.x, q.y, 0)).normalized() * 0.75 + Vector((0, 0, 0.65))); N.append((o * 0.8 + up * s.rough * (1 if up.z >= 0 else -1)).normalized())
                a = ao[0] + (ao[1] - ao[0]) * min(1, t * 1.1); C.append((a, wind(q) if wind else min(1, (q.z / 20) ** 2 + 0.25 * t), ph, 1))
            s.quad(P, U, layer, C, N)
    def obj(s, name, sc):
        me = bpy.data.meshes.new(name); me.from_pydata(s.v, [], s.f)
        for nm, data in (("UVMap", s.uv), ("Layer", s.uv1)):
            l = me.uv_layers.new(name=nm); l.data.foreach_set("uv", np.array(data, np.float32).ravel())
        c = me.color_attributes.new("Color", "FLOAT_COLOR", "CORNER"); c.data.foreach_set("color", np.array(s.c, np.float32).ravel())
        me.normals_split_custom_set_from_vertices(s.n)
        o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); return o

def cedar(seed, H, base, R, lod, leaf=("cedar_a", "cedar_b"), round_top=0.0, dead=14, dens=1.0):
    rnd.seed(seed); T = Tree(); r0 = H * 0.0125
    bend = Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), 0)) * H * 0.008
    n = 7 if lod == 0 else 3; ax = lambda z: bend * math.sin(z / H * 3)
    # 根元は裾が広がり、根の張りが筋になって出る
    foot = [(-0.6, 2.5), (0.0, 1.9), (0.22, 1.48), (0.55, 1.24), (1.1, 1.1)] if lod == 0 else [(-0.6, 1.75), (0.25, 1.22)]
    zs = [z for z, _ in foot] + [H * i / n for i in range(1, n + 1)]; T.trunk([ax(z) + Vector((0, 0, z)) for z in zs], [r0 * k for _, k in foot] + [r0 * (1 - i / n * 0.93) for i in range(1, n + 1)], 20 if lod == 0 else 6, flute=0.07 if lod == 0 else 0)
    if lod == 0:
        # 枝打ちの跡のこぶと、折れ残った短い枝
        for i in range(16):
            z = H * base * rnd.uniform(0.12, 1.0); a = rnd.uniform(0, math.tau); r = r0 * (1.08 - z / H * 0.93); d = Vector((math.cos(a), math.sin(a), 0.1)); p = ax(z) + Vector((0, 0, z)) + d * r * 0.86; T.trunk([p, p + d * r * 0.2, p + d * r * rnd.uniform(0.28, 0.5)], [r * 0.2, r * 0.15, r * 0.06], 6)
    k = int((190 if lod == 0 else 104) * dens); p0, p1, p2 = (rnd.uniform(0, 6) for _ in range(3))
    lump = lambda a, z: 0.5 + 0.25 * math.sin(a * 2 + z * 7 / H * 2.2 + p0) + 0.25 * math.sin(a * 3 - z * 7 / H * 3.7 + p1) * math.cos(z * 7 / H * 5.1 + p2)
    for i in range(k):
        t = (i + 0.5) / k; z = H * (base + (0.985 - base) * t ** 0.92); f = (z / H - base) / (1 - base)
        L = R * (min(1, f * 5 + 0.45)) * ((1 - f) ** 0.72 * (1 - round_top) + math.sqrt(max(0, 1 - f * f)) * round_top) * rnd.uniform(0.6, 1.2) + H * 0.018
        a = i * 2.39996 + rnd.uniform(-0.4, 0.4); q = lump(a, z); L *= 0.55 + 0.6 * q; el = -0.22 + f * 0.95 + rnd.uniform(-0.2, 0.2); d = Vector((math.cos(a) * math.cos(el), math.sin(a) * math.cos(el), math.sin(el)))
        lay = LAYER[leaf[0] if rnd.random() < 0.6 else leaf[1]]; W = L * (0.82 if lod == 0 else 1.12) + 0.25; p = ax(z) + Vector((0, 0, z)); lo = (0.2 + 0.3 * f) * (0.4 + 0.8 * q); hi = 0.45 + 0.55 * q
        T.spray(p, d, L * 1.08, W, lay, None, 0.18 - f * 0.2, 3 if lod == 0 else 1, rnd.uniform(-0.45, 0.45) if lod == 0 or i % 3 else rnd.uniform(0.9, 1.4), (lo, hi), rnd.random() < 0.5)
        if lod == 0: T.spray(p, d, L * 0.98, W * 0.75, lay, None, 0.2 - f * 0.2, 2, 1.25 + rnd.uniform(-0.3, 0.3), (lo * 0.9, hi * 0.92), rnd.random() < 0.5)
    for i in range(3 if lod == 0 else 2): a = i * 2.1; T.spray(ax(H) + Vector((0, 0, H * 0.94)), (math.cos(a) * 0.12, math.sin(a) * 0.12, 1), H * 0.075, H * 0.05, LAYER[leaf[0]], None, 0, 1, a, (0.8, 1.0))
    # 日の当たらない下枝は枯れて、短い棒になって残る
    if lod == 0:
        for i in range(dead):
            z = H * base * rnd.uniform(0.35, 1.15); a = rnd.uniform(0, math.tau); L = rnd.uniform(0.3, 1.5) * (0.4 + z / H / base * 0.6); p = ax(z) + Vector((0, 0, z)); d = Vector((math.cos(a), math.sin(a), rnd.uniform(-0.35, 0.15)))
            T.trunk([p, p + d * L * 0.6, p + d * L + Vector((0, 0, -0.12 * L))], [0.013, 0.008, 0.002], 4, kind=GREY)
    return T

def pine_tree(seed, H, lod):
    """赤松。幹が曲がって伸び、上のほうに平らな葉の棚ができる。"""
    rnd.seed(seed); T = Tree(); r0 = H * 0.017; P = [Vector((0, 0, -0.5))]; lean = Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), 0)).normalized()
    m = 7
    for i in range(1, m + 1): t = i / m; P.append(lean * H * (0.10 * t + 0.045 * math.sin(t * 7.0)) + Vector((0, 0, H * 0.93 * t)))
    T.trunk(P, [r0 * 1.5] + [r0 * (1.1 - 0.85 * i / m) for i in range(1, m + 1)], 11 if lod == 0 else 5, kind=PINE, flute=0.05 if lod == 0 else 0)
    at = lambda t: P[min(int(t * m), m - 1)].lerp(P[min(int(t * m), m - 1) + 1], t * m - min(int(t * m), m - 1)); soft = lambda p: Vector((p.x * 0.25, p.y * 0.25, 1)).normalized(); wind = lambda q: min(1, (q.z / 12) ** 1.5 * 0.5)
    for i in range(15):
        t = 0.5 + 0.49 * i / 14; a = i * 2.39996 + rnd.uniform(-0.4, 0.4); L = H * (0.31 * (1 - t) ** 0.55 + 0.05) * rnd.uniform(0.75, 1.2); p = at(t); e = p + Vector((math.cos(a) * L, math.sin(a) * L, L * rnd.uniform(0.0, 0.28)))
        if lod == 0: T.trunk([p, p.lerp(e, 0.5) - Vector((0, 0, L * 0.05)), e], [r0 * 0.32, r0 * 0.2, r0 * 0.07], 5, kind=PINE)
        n = 11 if lod == 0 else 5
        for k in range(n):
            q = p.lerp(e, 0.35 + 0.65 * k / n) + Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-0.1, 0.35))) * L * 0.2; b = a + rnd.uniform(-1.5, 1.5); S0 = H * 0.115 * rnd.uniform(0.8, 1.25) * (1 if lod == 0 else 1.45)
            T.spray(q - Vector((math.cos(b), math.sin(b), 0)) * S0 * 0.35, (math.cos(b), math.sin(b), rnd.uniform(0.1, 0.7)), S0, S0 * 1.1, LAYER["pine"], None, 0.05, 2 if lod == 0 else 1, rnd.uniform(-0.8, 0.8), (0.4, 1.0), rnd.random() < 0.5, soft=soft, wind=wind)
    return T

def bamboo_clump(seed, H, lod):
    """竹の一むら。節のある青い稈が十数本、先はしなって垂れる。"""
    rnd.seed(seed); T = Tree(); soft = lambda p: (Vector((p.x, p.y, 0)).normalized() * 0.5 + Vector((0, 0, 0.8))).normalized()
    for i in range(13):
        r = 0.0 if i == 0 else 0.35 + 1.75 * math.sqrt(rnd.random()); a = i * 2.39996; b = Vector((math.cos(a) * r, math.sin(a) * r, -0.3)); h = H * rnd.uniform(0.75, 1.0); o = Vector((math.cos(a + rnd.uniform(-0.6, 0.6)), math.sin(a + rnd.uniform(-0.6, 0.6)), 0)); m = 6
        pt = lambda t: b + Vector((0, 0, h * (t - 0.13 * t ** 5))) + o * h * (0.03 * t + 0.17 * t ** 4)
        T.trunk([pt(k / m) for k in range(m + 1)], [0.052 * (1 - 0.8 * (k / m) ** 1.5) for k in range(m + 1)], 8 if lod == 0 else 4, vs=1.0, kind=BAMBOO)
        n = 17 if lod == 0 else 8
        for k in range(n):
            t = 0.42 + 0.58 * (k + rnd.random() * 0.8) / n; p = pt(min(t, 1)); c = rnd.uniform(0, math.tau); L = H * 0.115 * rnd.uniform(0.75, 1.25) * (1 if lod == 0 else 1.35)
            T.spray(p, (math.cos(c), math.sin(c), rnd.uniform(-0.25, 0.55)), L, L * 0.95, LAYER["bamboo"], None, 0.55, 2 if lod == 0 else 1, rnd.uniform(-0.7, 0.7), (0.45, 1.0), rnd.random() < 0.5, soft=soft, wind=lambda q: min(1.3, (q.z / 11) ** 2))
    return T

def broad(seed, H, lod, leaf=("broad_a", "broad_b"), wide=0.36, low=0.3, tall=0.36, lobes=17, size=0.13, mid=0.6):
    """広葉樹。丸い葉のかたまり（lobes 個）が集まって、もこもこした冠になる。wide と tall は冠の横と縦の半径、mid は中心の高さ（H の割合）。
    かたまりごとに面の向きと奥の暗さを付けるので、遠くから見ても丸みが分かる。lod -1 は遠景の絵を撮るための、葉の詰まったもの。"""
    rnd.seed(seed); T = Tree(); top = Vector((rnd.uniform(-0.4, 0.4), rnd.uniform(-0.4, 0.4), H * low)); r0 = H * 0.017; near = lod <= 0
    T.trunk([(0, 0, -0.5)] + ([(0, 0, 0.0), (0, 0, 0.2), (0, 0, 0.55)] if near else [(0, 0, 0.2)]) + [(top.x * 0.3, top.y * 0.3, H * low * 0.5), top], [r0 * 2.6] + ([r0 * 1.95, r0 * 1.5, r0 * 1.2] if near else [r0 * 1.3]) + [r0, r0 * 0.8], 18 if near else 6, kind=GREY, flute=0.06 if near else 0)
    C = Vector((0, 0, H * mid)); L = []
    for i in range(lobes):
        z = 1 - 1.5 * (i + 0.5) / lobes; a = i * 2.39996 + rnd.uniform(-0.35, 0.35); s = math.sqrt(1 - z * z); u = rnd.uniform(0.66, 1.0)
        # 下のほうの枝は、少し外へ広がる
        L.append((C + Vector((math.cos(a) * s * H * wide * u, math.sin(a) * s * H * wide * u, z * H * tall * u - H * 0.02)), H * size * rnd.uniform(0.75, 1.3)))
    # 幹は冠の中まで伸び、高さを変えて5本の太い枝が出る。葉のかたまりは、いちばん近い太枝から分かれた細い枝に付く
    peak = C + Vector((0, 0, H * tall * 0.45)); T.trunk([top * 0.98, top.lerp(peak, 0.5) + Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), 0)) * H * 0.02, peak], [r0 * 0.78, r0 * 0.45, r0 * 0.12], 8 if near else 4, kind=GREY)
    limbs = [(top.lerp(peak, 0.08 + 0.13 * j), j * 2.39996 + rnd.uniform(-0.3, 0.3)) for j in range(5)] + [(top.lerp(peak, 0.8), None)]; group = [[] for _ in limbs]
    for q, r in L:
        a = math.atan2(q.y, q.x); g = 5 if q.z > C.z + H * tall * 0.5 else min(range(5), key=lambda j: abs((a - limbs[j][1] + math.pi) % math.tau - math.pi)); group[g].append((q, r))
    for (b, _), qs in zip(limbs, group):
        if not qs: continue
        m = sum((q for q, r in qs), Vector()) / len(qs); fork = b.lerp(m, 0.55) - Vector((0, 0, H * 0.015)); T.trunk([b, b.lerp(fork, 0.5) - Vector((0, 0, H * 0.012)), fork], [r0 * 0.5, r0 * 0.4, r0 * 0.3], 6 if near else 3, kind=GREY)
        for q, r in qs:
            T.trunk([fork, fork.lerp(q, 0.55) + Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), -0.5)) * H * 0.012, q], [r0 * 0.24, r0 * 0.16, r0 * 0.05], 5 if near else 3, kind=GREY)
    wind = lambda q: min(1, (q.z / 12) ** 1.5 * 0.7); n = {-1: 170, 0: 54, 1: 15}[lod]; grow = {-1: 0.66, 0: 1.08, 1: 1.6}[lod]
    for i, (q, r) in enumerate(L):
        out = (q - C).normalized(); tone = rnd.uniform(0.82, 1.0)
        soft = lambda p: ((p - q) / r * 0.75 + (p - C) / (H * wide) * 0.5 + Vector((0, 0, 0.3))).normalized()
        for k in range(n):
            z = 1 - 2 * (k + 0.5) / n; a = k * 2.39996 + rnd.random(); o = Vector((math.sqrt(1 - z * z) * math.cos(a), math.sqrt(1 - z * z) * math.sin(a), z * 0.9))
            if o.dot(out) < -0.35: continue  # 冠の内側を向いた葉は見えない
            p = q + o * r * rnd.uniform(0.1 if lod < 0 else 0.35, 0.85); e = q + o * r * 1.15
            # ほかのかたまりに埋もれたところと、下を向いたところは暗い
            deep = min((e - w).length / v for j, (w, v) in enumerate(L) if j != i); lit = max(0.0, min(1.0, (deep - 0.75) / 0.6)) * (0.62 + 0.38 * max(0, min(1, z + 0.75))) * (0.7 + 0.3 * max(0, min(1, (e.z / H - mid + tall) / tall))) * tone
            S0 = r * rnd.uniform(0.62, 0.95) * grow; d = o + Vector((rnd.uniform(-0.45, 0.45), rnd.uniform(-0.45, 0.45), rnd.uniform(-0.15, 0.45)))
            T.spray(p, d, S0, S0 * 1.05, LAYER[leaf[0] if rnd.random() < 0.5 else leaf[1]], None, 0.15, 2 if near else 1, rnd.uniform(-1.4, 1.4), (0.12 + 0.3 * lit, 0.26 + 0.74 * lit), rnd.random() < 0.5, soft=soft, wind=wind)
    return T

def bush(seed, H, lod, leaf=("bush", "broad_b")):
    """低木。根元から何本も細い幹が立ち、その先に小さな枝葉が付く。"""
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x, p.y, 0.5 + p.z * 0.4)).normalized(); wind = lambda q: min(0.5, q.z * 0.18)
    m = 9
    for i in range(m):
        a = i * 2.39996 + rnd.uniform(-0.3, 0.3); el = rnd.uniform(0.7, 1.45); L = H * rnd.uniform(0.55, 0.92); d = Vector((math.cos(a) * math.cos(el), math.sin(a) * math.cos(el), math.sin(el))); e = d * L + Vector((d.x, d.y, 0)) * L * 0.25
        pt = lambda t: Vector((d.x * 0.04, d.y * 0.04, -0.05)).lerp(e, t) + Vector((0, 0, 0.12 * L * math.sin(t * 3.0)))
        if lod == 0: T.trunk([pt(0), pt(0.5), pt(1)], [0.02, 0.013, 0.005], 4, kind=GREY)
        n = 10 if lod == 0 else 4
        for k in range(n):
            t = 0.22 + 0.78 * (k + rnd.random() * 0.6) / n; c = a + rnd.uniform(-1.7, 1.7); w = H * 0.33 * rnd.uniform(0.7, 1.2) * (1 if lod == 0 else 1.5)
            T.spray(pt(min(1, t)), (math.cos(c), math.sin(c), rnd.uniform(-0.1, 1.1)), w, w * 0.95, LAYER[leaf[0] if rnd.random() < 0.65 else leaf[1]], None, 0.22, 2 if lod == 0 else 1, rnd.uniform(-1, 1), (0.3 + 0.35 * t, 1.0), rnd.random() < 0.5, soft=soft, wind=wind)
    return T

def herbs(seed):
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.3, p.y * 0.3, 1)).normalized(); wind = lambda q: q.z * 0.4
    for i in range(8): a = i * 2.39996; r = 0.3 * math.sqrt(rnd.random()); L = rnd.uniform(0.2, 0.36); T.spray((math.cos(a) * r, math.sin(a) * r, -0.02), (math.cos(a) * 0.45, math.sin(a) * 0.45, 1), L, L * 0.95, LAYER["herb"], None, 0.12, 2, rnd.uniform(-0.6, 0.6), (0.4, 1.0), rnd.random() < 0.5, soft=soft, wind=wind)
    return T

def seedling(seed):
    """林の下に生える、葉の大きい若木"""
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.4, p.y * 0.4, 1)).normalized(); wind = lambda q: q.z * 0.25
    for i in range(3):
        a = i * 2.1 + rnd.random(); b = Vector((math.cos(a) * 0.12, math.sin(a) * 0.12, -0.03)); h = rnd.uniform(0.35, 0.75); t = b + Vector((math.cos(a) * 0.15, math.sin(a) * 0.15, h)); T.trunk([b, b.lerp(t, 0.5), t], [0.008, 0.006, 0.003], 3, kind=GREY)
        for k in range(6): c = k * 1.05 + rnd.uniform(-0.3, 0.3); L = rnd.uniform(0.2, 0.36); T.spray(b.lerp(t, rnd.uniform(0.55, 1)), (math.cos(c), math.sin(c), rnd.uniform(-0.05, 0.5)), L, L * 0.85, LAYER["bush" if k % 2 else "maple"], None, 0.3, 2, rnd.uniform(-0.4, 0.4), (0.5, 1.0), rnd.random() < 0.5, soft=soft, wind=wind)
    return T

def susuki_clump(seed):
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.3, p.y * 0.3, 1)).normalized(); wind = lambda q: q.z * 0.45
    for i in range(16): a = rnd.uniform(0, math.tau); b = rnd.uniform(0, math.tau); el = rnd.uniform(0.75, 1.35); L = rnd.uniform(0.8, 1.35); T.spray((math.cos(a) * 0.1, math.sin(a) * 0.1, -0.03), (math.cos(b) * math.cos(el), math.sin(b) * math.cos(el), math.sin(el)), L, L * 0.3, LAYER["susuki"], None, 0.4, 3, rnd.uniform(-0.8, 0.8), (0.35, 1.0), rnd.random() < 0.5, u0=0.0, u1=0.47, soft=soft, wind=wind)
    for i in range(5): a = rnd.uniform(0, math.tau); b = rnd.uniform(0, math.tau); L = rnd.uniform(1.35, 1.8); T.spray((math.cos(a) * 0.08, math.sin(a) * 0.08, -0.03), (math.cos(b) * 0.2, math.sin(b) * 0.2, 1), L, L * 0.28, LAYER["susuki"], None, 0.08, 3, rnd.uniform(-0.8, 0.8), (0.5, 1.0), rnd.random() < 0.5, u0=0.5, u1=1.0, soft=soft, wind=wind)
    return T

def ferns(seed):
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.4, p.y * 0.4, 1)).normalized(); wind = lambda q: q.z * 0.35
    for i in range(11):
        a = i * 2.39996 + rnd.uniform(-0.2, 0.2); el = rnd.uniform(0.55, 1.15); L = rnd.uniform(0.5, 0.85)
        T.spray((0, 0, -0.02), (math.cos(a) * math.cos(el), math.sin(a) * math.cos(el), math.sin(el)), L, L * 0.62, LAYER["fern"], None, 0.55, 4, rnd.uniform(-0.2, 0.2), (0.3, 1.0), soft=soft, wind=wind)
    return T

def grass(seed, n, h, w, spread, lean):
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.3, p.y * 0.3, 1)).normalized(); wind = lambda q: q.z * 0.6
    for i in range(n):
        a = rnd.uniform(0, math.tau); r = spread * math.sqrt(rnd.random()); el = math.pi / 2 - rnd.uniform(0.05, lean); b = rnd.uniform(0, math.tau); L = h * rnd.uniform(0.55, 1.1)
        T.spray((math.cos(a) * r, math.sin(a) * r, -0.03), (math.cos(b) * math.cos(el), math.sin(b) * math.cos(el), math.sin(el)), L, w * rnd.uniform(0.7, 1.2), LAYER["blades"], None, rnd.uniform(0.1, 0.45), 2, rnd.uniform(-0.5, 0.5), (0.35, 1.0), u0=0.58, u1=0.92, soft=soft, wind=wind)
    return T

def meadow(seed):
    """遠くから見る草むら。葉の1本ずつではなく、ひとかたまり（幅2mほど）で撮る。真ん中ほど丈が高い。"""
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.3, p.y * 0.3, 1)).normalized()
    for i in range(420):
        a = rnd.uniform(0, math.tau); r = 0.85 * math.sqrt(rnd.random()); b = rnd.uniform(0, math.tau); el = math.pi / 2 - rnd.uniform(0.1, 0.75); L = rnd.uniform(0.3, 0.7) * (1.1 - 0.55 * (r / 0.85) ** 2)
        T.spray((math.cos(a) * r, math.sin(a) * r, -0.02), (math.cos(b) * math.cos(el), math.sin(b) * math.cos(el), math.sin(el)), L, rnd.uniform(0.03, 0.05), LAYER["blades"], None, rnd.uniform(0.15, 0.5), 3, rnd.uniform(-0.5, 0.5), (0.35, 1.0), u0=0.58, u1=0.92, soft=soft)
    return T

def sasa(seed):
    """笹。細い茎の先に、大きな葉が手のひら状に付く。"""
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.3, p.y * 0.3, 1)).normalized(); wind = lambda q: q.z * 0.35
    for i in range(15):
        a = rnd.uniform(0, math.tau); r = 0.42 * math.sqrt(rnd.random()); h = rnd.uniform(0.35, 0.8); b = Vector((math.cos(a) * r, math.sin(a) * r, -0.03)); t = b + Vector((rnd.uniform(-0.12, 0.12), rnd.uniform(-0.12, 0.12), h))
        T.spray(b, t - b, (t - b).length, 0.012, LAYER["blades"], None, 0, 1, 0, (0.3, 0.7), u0=0.7, u1=0.8, soft=soft, wind=wind)
        for k in range(5):
            c = k * 1.26 + rnd.uniform(-0.3, 0.3); el = rnd.uniform(-0.1, 0.6); L = rnd.uniform(0.17, 0.27)
            T.spray(t - Vector((0, 0, rnd.uniform(0, 0.1))), (math.cos(c) * math.cos(el), math.sin(c) * math.cos(el), math.sin(el)), L, L * 0.55, LAYER["blades"], None, 0.35, 2, rnd.uniform(-0.3, 0.3), (0.6, 1.0), u0=0.0, u1=0.5, soft=soft, wind=wind)
    return T

def weed(seed, layer, right, n, r, L0, L1, W, lean, droop=0.12, seg=2, el0=None):
    """小さな草の株。1枚の絵の左半分か右半分を、茎1本ずつに貼る。"""
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.3, p.y * 0.3, 1)).normalized(); wind = lambda q: q.z * 0.5
    for i in range(n):
        a = i * 2.39996 + rnd.uniform(-0.3, 0.3); q = r * math.sqrt((i + 0.5) / n); L = rnd.uniform(L0, L1); el = el0 + rnd.uniform(-0.15, 0.15) if el0 is not None else math.pi / 2 - rnd.uniform(0.04, lean)
        T.spray((math.cos(a) * q, math.sin(a) * q, -0.015), (math.cos(a) * math.cos(el), math.sin(a) * math.cos(el), math.sin(el)), L, L * W, LAYER[layer], None, droop, seg, rnd.uniform(-0.7, 0.7) if el0 is None else rnd.uniform(-0.2, 0.2), (0.45, 1.0), rnd.random() < 0.5, u0=0.505 if right else 0.005, u1=0.995 if right else 0.495, soft=soft, wind=wind)
    return T

def tex_nodes(kind):
    """木を遠景用に描くときの材質。UV1 の番号で絵を切り替える。"""
    m = bpy.data.materials.new("sm_imp_" + kind); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear(); N, K = nt.nodes, nt.links
    out = N.new("ShaderNodeOutputMaterial"); em = N.new("ShaderNodeEmission"); tr = N.new("ShaderNodeBsdfTransparent"); mx = N.new("ShaderNodeMixShader"); K.new(mx.outputs[0], out.inputs[0]); K.new(tr.outputs[0], mx.inputs[1]); K.new(em.outputs[0], mx.inputs[2])
    uv = N.new("ShaderNodeUVMap"); uv.uv_map = "UVMap"; l = N.new("ShaderNodeUVMap"); l.uv_map = "Layer"; sp = N.new("ShaderNodeSeparateXYZ"); K.new(l.outputs[0], sp.inputs[0])
    col = None; al = None
    for name, i in LAYER.items():
        if name not in LEAF: continue
        t = N.new("ShaderNodeTexImage"); t.image = bpy.data.images.load(os.path.join(DST, name + "_color.png")); t.image.colorspace_settings.name = "Non-Color"; t.image.alpha_mode = "CHANNEL_PACKED"; K.new(uv.outputs[0], t.inputs[0])
        c = N.new("ShaderNodeMath"); c.operation = "COMPARE"; c.inputs[1].default_value = i; c.inputs[2].default_value = 0.3; K.new(sp.outputs[0], c.inputs[0])
        a = N.new("ShaderNodeMath"); a.operation = "MULTIPLY"; K.new(c.outputs[0], a.inputs[0]); K.new(t.outputs[1], a.inputs[1])
        v = N.new("ShaderNodeVectorMath"); v.operation = "SCALE"; K.new(t.outputs[0], v.inputs[0]); K.new(c.outputs[0], v.inputs[3])
        if col is None: col, al = v.outputs[0], a.outputs[0]
        else:
            s = N.new("ShaderNodeVectorMath"); K.new(col, s.inputs[0]); K.new(v.outputs[0], s.inputs[1]); col = s.outputs[0]; q = N.new("ShaderNodeMath"); K.new(al, q.inputs[0]); K.new(a.outputs[0], q.inputs[1]); al = q.outputs[0]
    # すすきの穂は、日に焼けた薄茶（foliage.wesl と同じ倍率）
    xy = N.new("ShaderNodeSeparateXYZ"); K.new(uv.outputs[0], xy.inputs[0]); pl = N.new("ShaderNodeMath"); pl.operation = "GREATER_THAN"; pl.inputs[1].default_value = 0.49; K.new(xy.outputs[0], pl.inputs[0])
    cs = N.new("ShaderNodeMath"); cs.operation = "COMPARE"; cs.inputs[1].default_value = LAYER["susuki"]; cs.inputs[2].default_value = 0.3; K.new(sp.outputs[0], cs.inputs[0]); ps = N.new("ShaderNodeMath"); ps.operation = "MULTIPLY"; K.new(pl.outputs[0], ps.inputs[0]); K.new(cs.outputs[0], ps.inputs[1])
    mc = N.new("ShaderNodeMix"); mc.data_type = "VECTOR"; K.new(ps.outputs[0], mc.inputs[0]); mc.inputs[4].default_value = (1, 1, 1); mc.inputs[5].default_value = (0.62, 0.52, 0.38); mv = N.new("ShaderNodeVectorMath"); mv.operation = "MULTIPLY"; K.new(col, mv.inputs[0]); K.new(mc.outputs[1], mv.inputs[1]); col = mv.outputs[0]
    # 幹
    b = N.new("ShaderNodeVectorMath"); b.operation = "SCALE"; b.inputs[0].default_value = (0.05, 0.04, 0.032); K.new(sp.outputs[1], b.inputs[3]); s = N.new("ShaderNodeVectorMath"); K.new(col, s.inputs[0]); K.new(b.outputs[0], s.inputs[1]); col = s.outputs[0]
    q = N.new("ShaderNodeMath"); K.new(al, q.inputs[0]); K.new(sp.outputs[1], q.inputs[1]); g = N.new("ShaderNodeMath"); g.operation = "GREATER_THAN"; g.inputs[1].default_value = 0.4; K.new(q.outputs[0], g.inputs[0]); K.new(g.outputs[0], mx.inputs[0])
    if kind == "color": K.new(col, em.inputs[0])
    elif kind == "light":
        # 白い葉。当たった光の 0.32 は裏へ透ける（foliage.wesl の葉と同じ割合）。幹は透けない
        d = N.new("ShaderNodeBsdfDiffuse"); d.inputs[0].default_value = (1, 1, 1, 1); q = N.new("ShaderNodeBsdfTranslucent"); q.inputs[0].default_value = (1, 1, 1, 1)
        h = N.new("ShaderNodeMath"); h.operation = "MULTIPLY_ADD"; h.inputs[1].default_value = -0.32; h.inputs[2].default_value = 0.32; K.new(sp.outputs[1], h.inputs[0]); m2 = N.new("ShaderNodeMixShader"); K.new(h.outputs[0], m2.inputs[0]); K.new(d.outputs[0], m2.inputs[1]); K.new(q.outputs[0], m2.inputs[2])
        for l in list(mx.inputs[2].links): K.remove(l)
        K.new(m2.outputs[0], mx.inputs[2])
    else:
        ge = N.new("ShaderNodeNewGeometry"); t = N.new("ShaderNodeVectorTransform"); t.vector_type = "NORMAL"; t.convert_from = "WORLD"; t.convert_to = "CAMERA"; k = N.new("ShaderNodeVectorMath"); k.operation = "MULTIPLY_ADD"; k.inputs[1].default_value = (0.5, 0.5, -0.5); k.inputs[2].default_value = (0.5, 0.5, 0.5)
        bf = N.new("ShaderNodeMath"); bf.operation = "MULTIPLY_ADD"; bf.inputs[1].default_value = -2; bf.inputs[2].default_value = 1; K.new(ge.outputs["Backfacing"], bf.inputs[0]); fl = N.new("ShaderNodeVectorMath"); fl.operation = "SCALE"; K.new(ge.outputs["Normal"], fl.inputs[0]); K.new(bf.outputs[0], fl.inputs[3]); K.new(fl.outputs[0], t.inputs[0]); K.new(t.outputs[0], k.inputs[0]); K.new(k.outputs[0], em.inputs[0])
    return m

VIEWS = [(e, a) for e in range(4) for a in range(4)]
def aim(cam, r, H, W, e, a):
    """カメラを、見下ろす角度 e 段目、横 a 番目の向きに置く。"""
    el, az = math.radians(e * 26), a * math.pi / 2; size = (W, H * math.cos(el) + W * math.sin(el)); z = Vector((math.sin(az) * math.cos(el), -math.cos(az) * math.cos(el), math.sin(el))); x = Vector((0, 0, 1)).cross(z).normalized(); y = z.cross(x)
    cam.data.ortho_scale = max(size); cam.matrix_world = Matrix.Translation(Vector((0, 0, H / 2)) + z * 50) @ Matrix((x, y, z)).transposed().to_4x4()
    r.resolution_x = max(4, round(512 * size[0] / max(size))); r.resolution_y = max(4, round(512 * size[1] / max(size))); return True

def shoot_light(sc, o, name, H, W, cam):
    """光の当たり方を、葉どうしの影ごと撮る。太陽はカメラに付いて回る5つ（右、左、上、手前、奥）と、空からの一様な光。
    赤、緑、青は互いに混ざらないので、1回に3つずつ撮る。絵は明るさの平方根。"""
    r = sc.render; r.engine = "CYCLES"; c = sc.cycles; c.samples = 40; c.use_denoising = False; c.max_bounces = 0; c.transparent_max_bounces = 48; r.use_persistent_data = True
    p = bpy.context.preferences.addons["cycles"].preferences
    for kind in ("OPTIX", "CUDA"):
        try: p.compute_device_type = kind; p.get_devices(); c.device = "GPU"; break
        except TypeError: pass
    for d in p.devices: d.use = d.type != "CPU"
    o.data.materials.clear(); o.data.materials.append(tex_nodes("light")); sc.view_settings.view_transform = "Standard"
    w = bpy.data.worlds.new("sky"); sc.world = w; w.use_nodes = True; N, K = w.node_tree.nodes, w.node_tree.links; N.clear()
    ow = N.new("ShaderNodeOutputWorld"); bg = N.new("ShaderNodeBackground"); g = N.new("ShaderNodeNewGeometry"); s = N.new("ShaderNodeSeparateXYZ"); K.new(g.outputs["Incoming"], s.inputs[0])
    k = N.new("ShaderNodeMapRange"); k.inputs[1].default_value = 0.1; k.inputs[2].default_value = -0.1; k.inputs[3].default_value = 0.2; k.inputs[4].default_value = 1.0; K.new(s.outputs[2], k.inputs[0]); K.new(k.outputs[0], bg.inputs[1]); K.new(bg.outputs[0], ow.inputs[0])
    def sun(d, col):
        l = bpy.data.lights.new("s", "SUN"); l.energy = math.pi; l.color = col; l.angle = math.radians(14); q = bpy.data.objects.new("s", l); sc.collection.objects.link(q); q.parent = cam; q.rotation_euler = Vector(d).to_track_quat("Z", "Y").to_euler(); return q
    R, G, B = (1, 0, 0), (0, 1, 0), (0, 0, 1)
    for part, suns, sky in (("light", (((1, 0, 0), R), ((-1, 0, 0), G), ((0, 1, 0), B)), (0, 0, 0, 1)), ("light2", (((0, 0, 1), R), ((0, 0, -1), G)), (0, 0, 1, 1))):
        ls = [sun(d, col) for d, col in suns]; bg.inputs[0].default_value = sky
        for e, a in VIEWS: aim(cam, r, H, W, e, a); r.filepath = os.path.join(DST, "views", f"{name}_{e}{a}_{part}.png"); bpy.ops.render.render(write_still=True)
        for l in ls: bpy.data.objects.remove(l)
    sc.world = None; sc.view_settings.view_transform = "Raw"

def shoot_views(sc, o, name, H, W):
    """遠くの木の絵。横4方向 × 見下ろす角度4段（0、26、52、78度）を、平行投影で撮る。並べて1枚にするのは pack_foliage.py。
    枠は、横が W、縦が H cos + W sin。foliage.wesl の stand() と同じ式で、同じ大きさの板に貼る。"""
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); sc.collection.objects.link(cam); sc.camera = cam; cam.data.type = "ORTHO"; cam.data.clip_end = 200
    r = sc.render; ids = [e.identifier for e in r.bl_rna.properties["engine"].enum_items]; r.engine = "BLENDER_EEVEE" if "BLENDER_EEVEE" in ids else "BLENDER_EEVEE_NEXT"
    fast = r.engine; r.film_transparent = True; r.image_settings.file_format = "PNG"; r.image_settings.color_mode = "RGBA"; r.image_settings.color_depth = "8"; sc.view_settings.view_transform = "Raw"; sc.eevee.taa_render_samples = 16
    for kind in KINDS:
        r.engine = fast
        if kind == "light": shoot_light(sc, o, name, H, W, cam); continue
        o.data.materials.clear(); o.data.materials.append(tex_nodes(kind))
        for e, a in VIEWS: r.filepath = aim(cam, r, H, W, e, a) and os.path.join(DST, "views", f"{name}_{e}{a}_{kind}.png"); bpy.ops.render.render(write_still=True)
    bpy.data.objects.remove(cam)

# 名前: (作り方, 高さ, 絵の枠の幅)
TREES = {
    "cedar": (lambda l: cedar(3, 18.0, 0.18, 3.0, l, round_top=0.25), 18.6, 8.4), "cedar_tall": (lambda l: cedar(8, 24.0, 0.36, 3.2, l, round_top=0.2), 24.6, 9.0),
    "cedar_old": (lambda l: cedar(14, 18.0, 0.42, 2.8, l, dead=26, dens=0.8, round_top=0.35), 18.6, 8.0), "hinoki": (lambda l: cedar(19, 18.0, 0.26, 2.9, l, ("cedar_b", "cedar_a"), 0.8, 10), 18.8, 8.6),
    "broad": (lambda l: broad(5, 10.0, l), 10.8, 10.4), "konara": (lambda l: broad(12, 10.0, l, ("broad_b", "broad_b"), 0.29, 0.34, 0.35, 14, 0.12, 0.64), 11.0, 8.8),
    "maple": (lambda l: broad(23, 10.0, l, ("maple", "maple"), 0.42, 0.24, 0.26, 17, 0.13, 0.54), 9.4, 12.0), "shii": (lambda l: broad(41, 10.0, l, ("broad_a", "bush"), 0.4, 0.2, 0.42, 24, 0.13, 0.52), 10.8, 11.4),
    "pine": (lambda l: pine_tree(33, 10.0, l), 10.6, 9.0), "bamboo": (lambda l: bamboo_clump(27, 10.0, l), 10.4, 9.8), "bush": (lambda l: bush(4, 1.7, l), 2.2, 3.0)}
KINDS = [a for a in ARGS if a in ("color", "light")] or ["color", "light"]; ARGS = [a for a in ARGS if a not in ("color", "light")]
# 草むら：絵だけを使う
CARDS = {"meadow": (lambda l: meadow(61), 0.8, 2.4), "susuki": (lambda l: susuki_clump(55), 2.0, 2.6)}
only = [a for a in ARGS if a != "mesh"]; mesh = "mesh" in ARGS or not ARGS  # mesh だけを渡すと、絵は描かずに立体だけ作る
# 1. 遠景用の絵
for name, (f, H, W) in {**TREES, **CARDS}.items():
    if ARGS and name not in only: continue
    os.makedirs(os.path.join(DST, "views"), exist_ok=True)
    sc = scene("imp"); Tree.rough = 0.6; T = f(-1 if name in ("broad", "konara", "maple", "shii") else 0); r = sorted(math.hypot(v[0], v[1]) for v in T.v); print(name, "半径", round(r[-1], 2), "高さ", round(max(v[2] for v in T.v), 2))
    shoot_views(sc, T.obj(name, sc), "imp_" + name, H, W)
# 2. 立体
if mesh:
    Tree.rough = 0.35
    sc = scene("trees"); objs = []
    def add(name, T): o = T.obj(name, sc); o.data.materials.append(mat("foliage", (1, 1, 1), 0.8, double=True) if "foliage" not in MATS else MATS["foliage"]); objs.append(o); print(name, sum(len(p.vertices) - 2 for p in o.data.polygons), end="  ")
    for name, (f, H, W) in TREES.items(): add(name + "_0", f(0)); add(name + "_1", f(1))
    for l in (0, 1): add(f"bush2_{l}", bush(17, 1.5, l, ("maple", "broad_a")))
    add("fern_0", ferns(6)); add("grass_0", grass(9, 46, 0.42, 0.016, 0.34, 0.6)); add("grass_1", grass(12, 34, 0.75, 0.02, 0.3, 0.45)); add("rice_0", grass(15, 30, 0.6, 0.02, 0.13, 0.35)); add("sasa_0", sasa(21)); add("herb_0", herbs(51)); add("seedling_0", seedling(53)); add("susuki_0", susuki_clump(55))
    add("mugwort_0", weed(71, "weed_a", 0, 9, 0.16, 0.32, 0.58, 0.5, 0.45)); add("fleabane_0", weed(73, "weed_a", 1, 6, 0.13, 0.5, 0.88, 0.48, 0.22, 0.05)); add("horsetail_0", weed(75, "weed_b", 0, 15, 0.26, 0.17, 0.32, 0.5, 0.3, 0.04))
    add("plantain_0", weed(77, "weed_b", 1, 9, 0.02, 0.12, 0.2, 0.5, 0, 0.16, 3, 0.5)); add("clover_0", weed(79, "weed_c", 0, 16, 0.3, 0.12, 0.2, 0.62, 0.6)); add("seri_0", weed(81, "weed_c", 1, 10, 0.12, 0.24, 0.44, 0.5, 0.6))
    export("plants", objs)
finish(None)
