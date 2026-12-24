"""葉の絵を作る。枝を立体で作って正面から描き、色・法線・透明の3枚を assets_src/foliage/ に出す。
続けて tools/pack_foliage.py で assets/foliage/ にまとめる。"""
exec(compile(open(__file__.replace("foliage.py", "kit.py"), encoding="utf8").read(), "kit.py", "exec"))
import numpy as np
home = bpy.context.scene
DST = os.path.join(ROOT, "assets_src", "foliage"); os.makedirs(DST, exist_ok=True)
rnd = random.Random(7)

class Soup:
    """三角形と四角形をためて、頂点色つきのメッシュにする。"""
    def __init__(s): s.v, s.f, s.c = [], [], []
    def add(s, pts, col): b = len(s.v); s.v += [tuple(p) for p in pts]; s.f.append(tuple(range(b, b + len(pts)))); s.c.append(col)
    def obj(s, name, sc):
        me = bpy.data.meshes.new(name); me.from_pydata(s.v, [], s.f); a = me.color_attributes.new("Col", "FLOAT_COLOR", "CORNER")
        buf = np.empty((len(me.loops), 4), np.float32); i = 0
        for f, c in zip(s.f, s.c): buf[i:i + len(f)] = (*c, 1); i += len(f)
        a.data.foreach_set("color", buf.ravel()); o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); return o

def jit(c, k): q = 1 + rnd.uniform(-k, k); return tuple(max(0, v * q * (1 + rnd.uniform(-k, k) * 0.4)) for v in c)
def stick(S, a, b, r0, r1, col):
    a, b = Vector(a), Vector(b); d = (b - a).normalized(); x = d.cross(Vector((0, 0, 1)) if abs(d.z) < 0.9 else Vector((1, 0, 0))).normalized(); y = d.cross(x)
    for k in range(5):
        t0, t1 = k * math.tau / 5, (k + 1) * math.tau / 5
        S.add([a + (x * math.cos(t0) + y * math.sin(t0)) * r0, a + (x * math.cos(t1) + y * math.sin(t1)) * r0, b + (x * math.cos(t1) + y * math.sin(t1)) * r1, b + (x * math.cos(t0) + y * math.sin(t0)) * r1], col)

def needles(S, a, b, n, L, w, green):
    """杉の小枝。鎌のように曲がった短い針葉が、らせん状に付く。"""
    a, b = Vector(a), Vector(b); d = (b - a).normalized(); x = d.cross(Vector((0.1, 0.2, 1))).normalized(); y = d.cross(x)
    for i in range(n):
        t = i / n; p = a.lerp(b, t); ang = i * 2.39996 + rnd.uniform(-0.3, 0.3); o = x * math.cos(ang) + y * math.sin(ang); l = L * (1.05 - 0.55 * t ** 3) * rnd.uniform(0.85, 1.15)
        q = p + o * l * 0.55 + d * l * 0.45; e = p + o * l * 0.72 + d * l * 1.05; s = d.cross(o) * w
        c = jit([v * (0.75 + 0.75 * t) for v in green], 0.18)
        S.add([p - s, p + s, q + s * 0.8, q - s * 0.8], c); S.add([q - s * 0.8, q + s * 0.8, e], c)

def cedar_frond(S, seed, tips=1.0):
    """長さ 1 の杉の枝（根元が下）。先が少し持ち上がり、小枝が房になって垂れる。"""
    rnd.seed(seed); bark = (0.14, 0.075, 0.04); green = (0.052, 0.098, 0.03)
    def branch(p, ang, L, r, depth, z):
        n = max(3, int(L / 0.03)); pts = [Vector(p)]; a = ang; bend = rnd.uniform(-0.5, 0.5)
        for i in range(n): a += bend / n + rnd.uniform(-0.05, 0.05) + (0.02 if a > math.pi / 2 else -0.02) * (depth > 0); pts.append(pts[-1] + Vector((math.cos(a), math.sin(a), 0)) * L / n + Vector((0, 0, z / n)))
        for i, (q, w) in enumerate(zip(pts, pts[1:])): stick(S, q, w, r * (1 - i / n * 0.8), r * (1 - (i + 1) / n * 0.8), jit(bark if depth < 2 else (0.06, 0.09, 0.03), 0.15))
        for i, (q, w) in enumerate(zip(pts, pts[1:])):
            if depth > 0 or i > n * 0.5: needles(S, q, w, 15, 0.034, 0.0032, green)
        if depth < 2:
            step = 0.042 if depth == 0 else 0.04; k = int(L / step); side = 1
            for i in range(2 if depth == 0 else 1, k):
                t = i / k; q = pts[min(int(t * n), n)]; side = -side
                l = (0.42 * (1 - t) ** 0.75 * min(1, 0.45 + t * 4) + 0.03 if depth == 0 else 0.15 * (1 - t * 0.7)) * rnd.uniform(0.75, 1.15) * (1 if depth else tips)
                if l > 0.03: branch(q, ang + side * rnd.uniform(0.55, 0.95), l, r * 0.45, depth + 1, rnd.uniform(-0.07, 0.07))
    branch((0, 0, 0), math.pi / 2, 0.93, 0.011, 0, 0)

def leaf(S, p, ang, L, W, col, tilt, fold=0.25):
    """広葉。中央の脈で少し折れる。"""
    p = Vector(p); d = Vector((math.cos(ang), math.sin(ang), math.sin(tilt) * 0.5)).normalized(); s = Vector((-math.sin(ang), math.cos(ang), rnd.uniform(-0.5, 0.5))).normalized(); up = d.cross(s)
    prof = [(0, 0.02), (0.12, 0.55), (0.32, 0.98), (0.55, 0.92), (0.78, 0.55), (0.93, 0.18), (1, 0.0)]
    for sg in (-1, 1):
        c = jit(col, 0.1)
        for (t0, w0), (t1, w1) in zip(prof, prof[1:]):
            m0, m1 = p + d * L * t0 - up * t0 * t0 * L * 0.12, p + d * L * t1 - up * t1 * t1 * L * 0.12
            e0, e1 = m0 + (s * sg + up * fold) * W * w0 / 2, m1 + (s * sg + up * fold) * W * w1 / 2
            q = [m0, m1, e1, e0] if sg > 0 else [m0, e0, e1, m1]
            S.add(q, tuple(v * (1.0 if t0 > 0.1 else 1.2) for v in c))

def broad_branch(S, seed, col, L=0.11, W=0.055, dense=1.0):
    rnd.seed(seed); bark = (0.13, 0.1, 0.07)
    def branch(p, ang, Lb, r, depth):
        n = max(4, int(Lb / 0.05)); pts = [Vector(p)]; a = ang
        for i in range(n): a += rnd.uniform(-0.14, 0.14); pts.append(pts[-1] + Vector((math.cos(a), math.sin(a), 0)) * Lb / n + Vector((0, 0, rnd.uniform(-0.02, 0.02))))
        for i, (q, w) in enumerate(zip(pts, pts[1:])): stick(S, q, w, r * (1 - i / n * 0.75), r * (1 - (i + 1) / n * 0.75), jit(bark, 0.15))
        if depth < 2:
            for i in range(1 if depth else 2, n):
                for sg in (-1, 1):
                    if rnd.random() < (0.62 if depth == 0 else 0.42): branch(pts[i], a + sg * rnd.uniform(0.55, 1.05), Lb * rnd.uniform(0.3, 0.55) * (1 - 0.45 * i / n), r * 0.5, depth + 1)
        if depth > 0:
            m = max(5, int(Lb / 0.017 * dense))
            for i in range(m):
                # 枝に沿って左右交互に付き、先端では扇のように開く
                t = (i + 1) / m; q = pts[0].lerp(pts[-1], t) if n < 2 else pts[min(int(t * n), n)]; old = rnd.random(); sg = -1 if i % 2 else 1
                leaf(S, q + Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-1, 1))) * 0.008, a + sg * rnd.uniform(0.5, 1.15) * (1.15 - 0.6 * t), L * rnd.uniform(0.7, 1.15), W * rnd.uniform(0.8, 1.1), jit([v * (0.7 + old * 0.6) for v in col], 0.15), rnd.uniform(-0.9, 0.9))
    branch((0, 0, 0), math.pi / 2, 0.78, 0.012, 0)

def fern(S, seed):
    """シダの葉。左右に羽片が並び、先へ行くほど短い。"""
    rnd.seed(seed); n = 27
    for i in range(n):
        t = i / n; y = 0.06 + t * 0.9; stick(S, (0, y, 0), (0, y + 0.95 / n, 0), 0.005 * (1 - t * 0.8), 0.005 * (1 - t * 0.8), (0.09, 0.1, 0.03))
        L = (0.24 * math.sin(min(1, t * 2.2 + 0.3) * math.pi * 0.5) * (1 - t) ** 0.85 + 0.012) * rnd.uniform(0.92, 1.06)
        for sg in (-1, 1):
            m = max(5, int(L / 0.0085))
            for j in range(m):
                u = j / m; p = Vector((sg * L * u, y + L * u * 0.28, 0)); l = 0.021 * (1 - u * 0.85) * (L / 0.24) ** 0.35 + 0.004
                for k in (-1, 1): leaf(S, p, (0 if sg > 0 else math.pi) + k * sg * 1.05, l, 0.011, (0.075 * (1 + t * 0.4), 0.15, 0.03), rnd.uniform(-0.5, 0.5), 0.15)

def blades(S, seed):
    """左半分：笹の葉（ふちが白い）。右半分：草の葉。"""
    rnd.seed(seed)
    for t0 in [i / 30 for i in range(30)]:
        t1 = t0 + 1 / 30; w = lambda t: 0.2 * min(1, t * 6 + 0.06) ** 0.6 * (1 - t ** 2.6)
        for x0, x1, c in ((-1, -0.8, (0.085, 0.14, 0.038)), (-0.8, -0.05, (0.05, 0.115, 0.024)), (-0.05, 0.05, (0.12, 0.19, 0.05)), (0.05, 0.8, (0.056, 0.125, 0.026)), (0.8, 1, (0.085, 0.14, 0.038))):
            S.add([(-0.25 + x0 * w(t0), t0, 0), (-0.25 + x1 * w(t0), t0, 0), (-0.25 + x1 * w(t1), t1, 0), (-0.25 + x0 * w(t1), t1, 0)], jit(c, 0.06))
        g = lambda t: 0.16 * (1 - t ** 3) + 0.003
        for x0, x1, k in ((-1, -0.1, 1.0), (-0.1, 0.1, 1.35), (0.1, 1, 0.9)):
            c = tuple(a * (1 - t0) + b * t0 for a, b in zip((0.045, 0.075, 0.018), (0.12, 0.19, 0.045))); S.add([(0.25 + x0 * g(t0), t0, 0), (0.25 + x1 * g(t0), t0, 0), (0.25 + x1 * g(t1), t1, 0), (0.25 + x0 * g(t1), t1, 0)], jit([v * k for v in c], 0.05))

def maple(S, seed):
    """もみじ。細い枝に、5つに裂けた小さな葉が水平に重なる。"""
    rnd.seed(seed); bark = (0.11, 0.06, 0.05)
    def one(p, ang, L, col):
        for k, l in ((-2, 0.5), (-1, 0.85), (0, 1.0), (1, 0.85), (2, 0.5)): leaf(S, p, ang + k * 0.62, L * l, L * 0.27, col, rnd.uniform(-0.4, 0.4), 0.12)
    def branch(p, ang, Lb, r, depth):
        n = max(3, int(Lb / 0.06)); pts = [Vector(p)]; a = ang
        for i in range(n): a += rnd.uniform(-0.2, 0.2); pts.append(pts[-1] + Vector((math.cos(a), math.sin(a), 0)) * Lb / n + Vector((0, 0, rnd.uniform(-0.012, 0.012))))
        for i, (q, w) in enumerate(zip(pts, pts[1:])): stick(S, q, w, r * (1 - i / n * 0.7), r * (1 - (i + 1) / n * 0.7), jit(bark, 0.15))
        if depth < 2:
            for i in range(1, n):
                for sg in (-1, 1):
                    if rnd.random() < 0.7: branch(pts[i], a + sg * rnd.uniform(0.5, 1.0), Lb * rnd.uniform(0.32, 0.55) * (1 - 0.4 * i / n), r * 0.5, depth + 1)
        if depth > 0:
            for i in range(1, n + 1):
                for sg in (-1, 1): q = pts[i] + Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-1, 1))) * 0.012; one(q, a + sg * rnd.uniform(0.3, 1.1), rnd.uniform(0.045, 0.066), jit([v * rnd.uniform(0.75, 1.25) for v in (0.115, 0.165, 0.028)], 0.12))
    branch((0, 0, 0), math.pi / 2, 0.62, 0.01, 0)

def pine(S, seed):
    """赤松。今年の枝の先ごとに、長い針の葉が扇のように開く。扇と扇のあいだは透けて、枝が見える。"""
    rnd.seed(seed); bark = (0.17, 0.085, 0.045)
    def tuft(p, d0, n, k):
        """枝の先 7cm ほどに付く針葉。根元の古い葉ほど横へ開き、色が濃い。"""
        x = d0.cross(Vector((0, 0, 1))).normalized(); y = d0.cross(x); tone = rnd.uniform(0.8, 1.2)
        for i in range(n):
            t = i / n; c = i * 2.39996; o = x * math.cos(c) + y * math.sin(c); open_ = 1.15 - 0.95 * t; d = (d0 * math.cos(open_) + o * math.sin(open_) + Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-1, 1))) * 0.09).normalized()
            q = p - d0 * 0.075 * (1 - t) * k; L = rnd.uniform(0.088, 0.125) * k; s = d.cross(Vector((0, 0, 1))).normalized() * 0.0021; m = q + d * L * 0.5 + d0 * L * 0.03; e = q + d * L + d0 * L * 0.09
            # 奥の葉と根元は暗く、手前の葉先は明るい。1枚の板でも厚みが見える
            lit = tone * (0.6 + 0.55 * t) * (0.8 + 3.0 * max(-0.1, min(0.1, d.z * 0.1 + p.z))); g = jit((0.07 * lit, 0.115 * lit, 0.034 * lit), 0.12)
            S.add([q - s, q + s, m + s, m - s], [v * 0.62 for v in g]); S.add([m - s, m + s, e + s * 0.35, e - s * 0.35], [v * 1.2 for v in g])
    def branch(p, ang, Lb, r, depth, z):
        n = max(3, int(Lb / 0.06)); pts = [Vector(p)]; a = ang
        for i in range(n): a += rnd.uniform(-0.2, 0.2) + (math.pi / 2 - a) * 0.06; pts.append(pts[-1] + Vector((math.cos(a), math.sin(a), z)) * Lb / n)
        for i, (q, w) in enumerate(zip(pts, pts[1:])): stick(S, q, w, r * (1 - i / n * 0.6), r * (1 - (i + 1) / n * 0.6), jit(bark, 0.2))
        if depth < 2:
            side = 1
            for i in range(1 if depth else 2, n):
                side = -side; branch(pts[i], a + side * rnd.uniform(0.55, 0.95), Lb * rnd.uniform(0.34, 0.48) * (1.25 - 0.5 * i / n), r * 0.55, depth + 1, rnd.uniform(-0.5, 0.5))
        tuft(pts[-1], (pts[-1] - pts[-2]).normalized(), 74 if depth < 2 else 58, 1.0 if depth < 2 else 0.86)
    branch((0, 0, 0), math.pi / 2, 0.72, 0.012, 0, 0)

def bamboo_leaf(S, seed):
    """竹の小枝。細長い葉が、先から房になって垂れる。"""
    rnd.seed(seed)
    def twig(p, ang, L, r, depth):
        n = 7; pts = [Vector(p)]; a = ang
        for i in range(n): a += rnd.uniform(-0.12, 0.12); pts.append(pts[-1] + Vector((math.cos(a), math.sin(a), 0)) * L / n)
        for q, w in zip(pts, pts[1:]): stick(S, q, w, r, r * 0.8, (0.13, 0.17, 0.05))
        if depth < 2:
            for i in range(1, n):
                sg = 1 if i % 2 else -1; twig(pts[i], a + sg * rnd.uniform(0.45, 0.8), L * rnd.uniform(0.4, 0.58), r * 0.6, depth + 1)
        for i in range(2, n + 1):
            for k in range(3 if i == n else 1): leaf(S, pts[i], a + (k - 1) * 0.42 + (rnd.choice((-1, 1)) * rnd.uniform(0.4, 0.8) if i < n else 0), rnd.uniform(0.085, 0.13), 0.0155, jit([v * rnd.uniform(0.75, 1.3) for v in (0.105, 0.17, 0.035)], 0.1), rnd.uniform(-0.7, 0.7), 0.2)
    twig((0, 0, 0), math.pi / 2, 0.62, 0.006, 0)

def herb(S, seed):
    """どくだみ。ハート形の葉と、白い4枚の花びら（苞）。"""
    rnd.seed(seed)
    def heart(p, ang, L, col):
        for sg in (-1, 1): leaf(S, p, ang + sg * 0.3, L, L * 0.62, col, rnd.uniform(-0.3, 0.3), 0.1)
        leaf(S, p, ang, L * 1.12, L * 0.6, jit([v * 1.12 for v in col], 0.05), 0, 0.1)
    for i in range(9):
        x = rnd.uniform(-0.2, 0.2); top = Vector((x * 1.9, rnd.uniform(0.55, 0.9), rnd.uniform(-0.05, 0.05))); base = Vector((x * 0.3, 0, 0)); stick(S, base, top, 0.006, 0.004, (0.1, 0.075, 0.03))
        for k in range(5):
            t = 0.3 + k * 0.17; heart(base.lerp(top, t), math.pi / 2 + (1 if k % 2 else -1) * rnd.uniform(0.7, 1.3), rnd.uniform(0.1, 0.155), jit((0.05, 0.105, 0.03), 0.15))
        if i % 2 == 0:
            c = top + Vector((0, 0.03, 0.05))
            for k in range(4): leaf(S, c, k * math.pi / 2 + 0.4 + rnd.uniform(-0.12, 0.12), 0.058 * (1.12 if k % 2 else 0.95), 0.034, jit((0.62, 0.63, 0.55), 0.06), 0, 0.12)
            stick(S, c + Vector((0, -0.004, 0.02)), c + Vector((0.004, 0.034, 0.06)), 0.0085, 0.006, (0.34, 0.33, 0.07))
            for j in range(26): a = rnd.uniform(0, math.tau); q = c + Vector((0.0075 * math.cos(a), rnd.uniform(-0.002, 0.036), 0.07)); S.add([q, q + Vector((0.004, 0, 0)), q + Vector((0.004, 0.004, 0)), q + Vector((0, 0.004, 0))], jit((0.52, 0.48, 0.12), 0.25))

def susuki(S, seed):
    """すすき。左半分は細い葉、右半分は銀色の穂。"""
    rnd.seed(seed)
    for i in range(5):
        x = -0.27 + rnd.uniform(-0.03, 0.03); a = math.pi / 2 + rnd.uniform(-0.14, 0.14); p = Vector((x, 0, i * 0.01)); w = 0.013
        for k in range(24):
            t = k / 24; a += 0.02 * (1 if i % 2 else -1) * t * 1.6; q = p + Vector((math.cos(a), math.sin(a), 0)) * 0.96 / 24; s = Vector((-math.sin(a), math.cos(a), 0)) * w * (1 - t ** 3); c = tuple(u * (1 - t) + v * t for u, v in zip((0.06, 0.105, 0.03), (0.2, 0.2, 0.075)))
            S.add([p - s, p + s, q + s, q - s], jit(c, 0.05)); S.add([p - s * 0.12 + Vector((0, 0, .002)), p + s * 0.12 + Vector((0, 0, .002)), q + s * 0.12 + Vector((0, 0, .002)), q - s * 0.12 + Vector((0, 0, .002))], (0.3, 0.33, 0.17)); p = q
    stick(S, (0.25, 0, 0), (0.25, 0.6, 0), 0.006, 0.004, (0.22, 0.2, 0.08))
    for i in range(17):
        a = math.pi / 2 + rnd.uniform(-0.42, 0.42) + (i / 17 - 0.5) * 0.5; p = Vector((0.25, 0.56 + i * 0.006, rnd.uniform(-0.03, 0.03))); L = rnd.uniform(0.24, 0.38); drift = rnd.uniform(0.0, 0.035)
        for k in range(26):
            q = p + Vector((math.cos(a), math.sin(a), 0)) * L / 26; a -= drift; stick(S, p, q, 0.0016, 0.0014, (0.36, 0.3, 0.19)); p = q
            for h in range(4): b = a + rnd.choice((-1, 1)) * rnd.uniform(0.25, 0.8); l = rnd.uniform(0.014, 0.026); e = p + Vector((math.cos(b), math.sin(b), rnd.uniform(-0.5, 0.5))) * l; s = Vector((-math.sin(b), math.cos(b), 0)) * 0.0013; S.add([p - s, p + s, e + s, e - s], jit((0.5, 0.45, 0.34), 0.15))

def stem(S, x, top, r0, col, lean=0.02):
    """少し曲がった茎。点の列を返す。"""
    pts = [Vector((x + lean * math.sin(i / 8 * 2.4), i / 8 * top, 0)) for i in range(9)]
    for i, (a, b) in enumerate(zip(pts, pts[1:])): stick(S, a, b, r0 * (1 - i / 11), r0 * (1 - (i + 1) / 11), jit(col, 0.06))
    return lambda t: pts[min(7, int(t * 8))].lerp(pts[min(7, int(t * 8)) + 1], t * 8 - min(7, int(t * 8)))

def weed_a(S, seed):
    """左：よもぎ（深く切れ込んだ葉、裏は白い）。右：ひめじょおん（細い葉と、白い小花）。"""
    rnd.seed(seed); at = stem(S, -0.25, 0.9, 0.006, (0.12, 0.1, 0.05))
    for i in range(13):
        t = 0.1 + i * 0.068; p = at(min(1, t)); sg = 1 if i % 2 else -1; a = math.pi / 2 + sg * rnd.uniform(0.7, 1.15) * (1 - t * 0.35); L = 0.235 * (1 - 0.62 * t) * rnd.uniform(0.9, 1.1); d = Vector((math.cos(a), math.sin(a), 0)); c = jit((0.062, 0.115, 0.045), 0.1)
        stick(S, p, p + d * L * 0.8, 0.003, 0.0015, (0.13, 0.17, 0.09))
        for k in range(3):
            q = p + d * L * (0.3 + 0.22 * k)
            for s2 in (-1, 1): leaf(S, q, a + s2 * 0.75, L * (0.52 - 0.1 * k), L * 0.2, c, 0, 0.1); leaf(S, q + d * L * 0.09, a + s2 * 0.5, L * 0.3, L * 0.13, c, 0, 0.1)
        leaf(S, p + d * L * 0.66, a, L * 0.42, L * 0.19, c, 0, 0.1)
    for k in range(5): leaf(S, at(1), math.pi / 2 + (k - 2) * 0.5, 0.075, 0.022, (0.15, 0.2, 0.1), 0)
    g = (0.085, 0.14, 0.04); at = stem(S, 0.25, 0.72, 0.005, (0.1, 0.13, 0.05), -0.015)
    for i in range(9): t = 0.06 + i * 0.1; a = math.pi / 2 + (1 if i % 2 else -1) * rnd.uniform(0.45, 0.9); leaf(S, at(min(1, t)), a, 0.17 * (1 - t * 0.55), 0.034 * (1 - t * 0.4), jit(g, 0.12), 0, 0.15)
    heads = []
    for i in range(15):
        t = 0.58 + i * 0.03; p = at(min(1, t)); a = math.pi / 2 + (1 if i % 2 else -1) * rnd.uniform(0.15, 0.75); q = p + Vector((math.cos(a), math.sin(a), 0)) * rnd.uniform(0.1, 0.24); q.x = min(0.44, max(0.06, q.x)); q.y = min(0.94, q.y); stick(S, p, q, 0.0028, 0.0018, g); heads.append(q)
    for j, q in enumerate(heads):
        if j % 4 == 3: leaf(S, q, math.pi / 2, 0.022, 0.018, (0.32, 0.3, 0.22), 0); continue  # つぼみ
        c = q + Vector((0, 0, 0.03 + j * 0.004)); R = rnd.uniform(0.019, 0.026); sq = rnd.uniform(0.6, 1)
        for k in range(26):
            a = k * math.tau / 26 + rnd.uniform(-0.05, 0.05); d = Vector((math.cos(a), math.sin(a) * sq, 0)); s = Vector((-math.sin(a), math.cos(a) * sq, 0)) * 0.0016; S.add([c + d * R * 0.3 - s, c + d * R * 0.3 + s, c + d * R + s, c + d * R - s], jit((0.6, 0.58, 0.6), 0.06))
        for k in range(12): t0, t1 = k * math.tau / 12, (k + 1) * math.tau / 12; S.add([c + Vector((0, 0, 0.004)), c + Vector((math.cos(t0), math.sin(t0) * sq, 0.12)) * R * 0.4, c + Vector((math.cos(t1), math.sin(t1) * sq, 0.12)) * R * 0.4], jit((0.55, 0.36, 0.035), 0.1))

def weed_b(S, seed):
    """左：すぎな（節ごとに輪になった細い枝）。右：おおばこ（1枚の葉。平行な脈）。"""
    rnd.seed(seed); at = stem(S, -0.25, 0.95, 0.007, (0.11, 0.17, 0.05), 0.012)
    for i in range(17):
        t = 0.1 + i * 0.053; p = at(min(1, t)); L = 0.24 * math.sin(min(1, (1.12 - t) * 1.25) * math.pi / 2) * (0.6 + 0.4 * min(1, t * 4)); stick(S, p, p + Vector((0, 0.012, 0)), 0.008, 0.008, (0.09, 0.09, 0.05))
        for k in range(8):
            sd = 1 if k % 2 else -1; el = 0.25 + 0.22 * (k // 2) + rnd.uniform(-0.06, 0.06); q = p; l = L * (1 - 0.13 * (k // 2)) / 5
            for j in range(5): a = el + j * 0.13; e = q + Vector((sd * math.cos(a), math.sin(a), 0.002 * k)) * l; stick(S, q, e, 0.0032 - j * 0.0004, 0.0028 - j * 0.0004, jit((0.085, 0.165, 0.045), 0.08)); q = e
    c = (0.075, 0.14, 0.035); stick(S, (0.25, 0, 0), (0.25, 0.3, 0), 0.016, 0.012, (0.13, 0.17, 0.06)); prof = [(0.24, 0.0), (0.32, 0.36), (0.45, 0.78), (0.6, 0.98), (0.75, 0.9), (0.88, 0.58), (0.95, 0.25), (0.98, 0.0)]
    for k in range(-5, 5):
        for (t0, w0), (t1, w1) in zip(prof, prof[1:]): f = lambda t, w, u: Vector((0.25 + u / 5 * w * 0.205 + 0.006 * math.sin(t * 40) * (abs(u) > 4), t, 0.012 * abs((u * 1.0) % 2 - 1))); S.add([f(t0, w0, k), f(t0, w0, k + 1), f(t1, w1, k + 1), f(t1, w1, k)], jit([v * (1.0 if k % 2 else 0.82) for v in c], 0.05))
    for k in (-3, -1, 1, 3):
        for (t0, w0), (t1, w1) in zip(prof, prof[1:]): stick(S, (0.25 + k / 5 * w0 * 0.2, t0, 0.014), (0.25 + k / 5 * w1 * 0.2, t1, 0.014), 0.0022, 0.0018, (0.15, 0.21, 0.08))

def weed_c(S, seed):
    """左：しろつめくさ（三つ葉と白い花）。右：せり（水辺の、羽のように分かれた葉）。"""
    rnd.seed(seed)
    for i in range(9):
        top = Vector((-0.25 + rnd.uniform(-0.15, 0.15), rnd.uniform(0.3, 0.8), i * 0.004)); base = Vector((-0.25 + rnd.uniform(-0.05, 0.05), 0, 0)); stick(S, base, top, 0.005, 0.004, (0.1, 0.16, 0.05)); g = jit((0.055, 0.125, 0.03), 0.14)
        for k in range(3):
            a = math.pi / 2 + (k - 1) * 2.05 + rnd.uniform(-0.2, 0.2); d = Vector((math.cos(a), math.sin(a), 0)); s = Vector((-d.y, d.x, 0)); L = rnd.uniform(0.075, 0.095)
            for sg in (-1, 1): leaf(S, top, a + sg * 0.34, L, L * 0.72, g, 0, 0.05)
            for sg in (-1, 1): S.add([top + d * L * 0.42, top + d * L * 0.52, top + d * L * 0.5 + s * sg * L * 0.3 + Vector((0, 0, 0.012)), top + d * L * 0.4 + s * sg * L * 0.28 + Vector((0, 0, 0.012))], (0.16, 0.24, 0.11))
    for x, y in ((-0.33, 0.9), (-0.2, 0.84), (-0.13, 0.7)):
        c = Vector((x, y, 0.05)); stick(S, (-0.25, 0, 0), c, 0.005, 0.004, (0.12, 0.17, 0.06))
        for k in range(60): a = rnd.uniform(-0.5, math.pi + 0.5); r = 0.05 * rnd.uniform(0.35, 1); d = Vector((math.cos(a), math.sin(a), 0)); p = c + d * r * 0.4 + Vector((0, 0, 0.02 * (1 - r / 0.05))); s = Vector((-d.y, d.x, 0)) * 0.0045; S.add([p - s, p + s, p + d * r * 0.65 + s * 0.4, p + d * r * 0.65 - s * 0.4], jit((0.55, 0.52, 0.45) if r > 0.022 else (0.34, 0.33, 0.24), 0.1))
    for i in range(5):
        x = 0.25 + (i - 2) * 0.024; a = math.pi / 2 - (i - 2) * 0.075; L = rnd.uniform(0.7, 0.92); at = lambda t: Vector((x + math.cos(a) * L * t * 0.75, math.sin(a) * L * t, i * 0.004)); stick(S, at(0), at(1), 0.007, 0.004, (0.12, 0.2, 0.06))
        for k in range(5):
            t = 0.42 + k * 0.13; l = 0.115 * (1.25 - t) + 0.028
            for sg in (-1, 1):
                b = a + sg * 0.95; q = at(t) + Vector((math.cos(b), math.sin(b), 0)) * l * 0.45; stick(S, at(t), q, 0.003, 0.002, (0.1, 0.18, 0.05))
                for z in (-0.6, 0, 0.6): leaf(S, q, b + z, l * 0.72, l * 0.36, jit((0.045, 0.092, 0.024), 0.14), 0, 0.12)
        leaf(S, at(1) - Vector((0, 0.03, 0)), a, 0.09, 0.05, jit((0.05, 0.1, 0.027), 0.1), 0, 0.12)

def nodes(kind):
    """kind: 色か法線。陰影を付けず、値をそのまま描く。"""
    m = bpy.data.materials.get("sm_bake_" + kind)
    if m: return m
    m = bpy.data.materials.new("sm_bake_" + kind); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    o = nt.nodes.new("ShaderNodeOutputMaterial"); e = nt.nodes.new("ShaderNodeEmission"); nt.links.new(e.outputs[0], o.inputs[0])
    if kind == "color":
        a = nt.nodes.new("ShaderNodeVertexColor"); a.layer_name = "Col"; nt.links.new(a.outputs[0], e.inputs[0])
    else:
        g = nt.nodes.new("ShaderNodeNewGeometry"); t = nt.nodes.new("ShaderNodeVectorTransform"); t.vector_type = "NORMAL"; t.convert_from = "WORLD"; t.convert_to = "CAMERA"
        k = nt.nodes.new("ShaderNodeVectorMath"); k.operation = "MULTIPLY_ADD"; k.inputs[1].default_value = (0.5, 0.5, -0.5); k.inputs[2].default_value = (0.5, 0.5, 0.5)
        nt.links.new(g.outputs["Normal"], t.inputs[0]); nt.links.new(t.outputs[0], k.inputs[0]); nt.links.new(k.outputs[0], e.inputs[0])
    return m

def shoot(sc, objs, name, center, size, axis=(0, 0, 1), up=(0, 1, 0), res=1024, mats=None):
    """axis の側から平行投影で描く。"""
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); sc.collection.objects.link(cam); sc.camera = cam
    cam.data.type = "ORTHO"; cam.data.ortho_scale = max(size); cam.data.clip_end = 200
    z = Vector(axis).normalized(); x = Vector(up).cross(z).normalized(); y = z.cross(x)
    cam.matrix_world = Matrix.Translation(Vector(center) + z * 50) @ Matrix((x, y, z)).transposed().to_4x4()
    r = sc.render; r.engine = "BLENDER_EEVEE" if any(e.identifier == "BLENDER_EEVEE" for e in r.bl_rna.properties["engine"].enum_items) else "BLENDER_EEVEE_NEXT"
    r.film_transparent = True; r.resolution_x = int(res * size[0] / max(size)); r.resolution_y = int(res * size[1] / max(size)); r.image_settings.file_format = "PNG"; r.image_settings.color_mode = "RGBA"; r.image_settings.color_depth = "8"
    sc.view_settings.view_transform = "Raw"; sc.eevee.taa_render_samples = 24
    for kind in ("color", "normal"):
        for o in objs:
            o.data.materials.clear(); o.data.materials.append((mats or nodes)(kind))
        r.filepath = os.path.join(DST, f"{name}_{kind}.png"); bpy.ops.render.render(write_still=True)
    bpy.data.objects.remove(cam)

if __name__ == "__main__":
    JOBS = {
        "cedar_a": lambda S: cedar_frond(S, 11), "cedar_b": lambda S: cedar_frond(S, 29, 0.8),
        "broad_a": lambda S: broad_branch(S, 5, (0.085, 0.15, 0.028), 0.052, 0.025, 1.0), "broad_b": lambda S: broad_branch(S, 17, (0.07, 0.125, 0.03), 0.044, 0.02, 1.1),
        "bush": lambda S: broad_branch(S, 23, (0.06, 0.12, 0.03), 0.058, 0.028, 1.0),
        "fern": lambda S: fern(S, 3), "blades": lambda S: blades(S, 4),
        "maple": lambda S: maple(S, 31), "pine": lambda S: pine(S, 37), "bamboo": lambda S: bamboo_leaf(S, 41), "herb": lambda S: herb(S, 43), "susuki": lambda S: susuki(S, 47),
        "weed_a": lambda S: weed_a(S, 61), "weed_b": lambda S: weed_b(S, 67), "weed_c": lambda S: weed_c(S, 71),
    }
    for n in ARGS or list(JOBS):
        sc = scene("foliage"); S = Soup(); JOBS[n](S); o = S.obj(n, sc)
        shoot(sc, [o], n, (0, 0.5, 0), (1.0, 1.0)); print(n, len(S.f))
    finish(home)
