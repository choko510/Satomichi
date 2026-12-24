"""工事現場の看板と柵。よくある実物の寸法で作る（site.py から読む）。"""
import json
ROUND = json.load(open(os.path.join(ROOT, "tools", "blender", "round.json"), encoding="utf8"))  # 丸ゴシックの輪郭（tools/roundfont.py）

def poly(p, F, pts, m, c):
    """面の上の多角形。pts は (横, 縦)。"""
    if sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(pts, pts[1:] + pts[:1])) < 0: pts = pts[::-1]
    t = bmesh.new(); t.faces.new([t.verts.new((x, y, 0)) for x, y in pts]); t.normal_update(); bmesh.ops.triangulate(t, faces=t.faces, ngon_method="EAR_CLIP"); p.f._take(t, m, mtx=F.m(0, 0, c))
def rounded_(pts, r, n=5):
    """多角形の角を丸める。r は数か、角ごとの並び。"""
    out = []
    for i, q in enumerate(pts):
        k = r[i] if isinstance(r, (list, tuple)) else r; q = Vector(q); a, b = Vector(pts[i - 1]) - q, Vector(pts[(i + 1) % len(pts)]) - q; k = min(k, a.length / 2, b.length / 2)
        if k <= 0: out.append(tuple(q)); continue
        s, e = q + a.normalized() * k, q + b.normalized() * k
        out += [tuple(s.lerp(q, j / n).lerp(q.lerp(e, j / n), j / n)) for j in range(n + 1)]
    return out
def disc(a, b, r, n=24, r2=None): return [(a + r * math.cos(i * math.tau / n), b + (r2 or r) * math.sin(i * math.tau / n)) for i in range(n)]
def bar(p, F, x0, y0, x1, y1, m, c): poly(p, F, [(x0, y0), (x1, y0), (x1, y1), (x0, y1)], m, c)
def ring(p, F, x0, y0, x1, y1, t, m, c):
    for q in ((x0, y0, x1, y0 + t), (x0, y1 - t, x1, y1), (x0, y0 + t, x0 + t, y1 - t), (x1 - t, y0 + t, x1, y1 - t)): bar(p, F, *q, m, c)
def glyph(p, F, ch, a, b, w, h, m, c):
    """丸ゴシックの1字。a と b は字の枠の中心、w と h は枠の大きさ。"""
    u = bpy.data.curves.new("g", "CURVE"); u.dimensions = "2D"; u.fill_mode = "BOTH"
    for line in ROUND[ch]:
        s = u.splines.new("POLY"); s.points.add(len(line) - 1); s.use_cyclic_u = True
        for q, (x, y) in zip(s.points, line): q.co = (x, y, 0, 1)
    o = bpy.data.objects.new("g", u); bpy.context.scene.collection.objects.link(o); bpy.context.view_layer.update()
    t = bmesh.new(); t.from_mesh(o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()); o.to_mesh_clear(); bpy.data.objects.remove(o); bpy.data.curves.remove(u)
    bmesh.ops.scale(t, vec=(w, h, 1), verts=t.verts); t.normal_update()
    if sum(f.normal.z * f.calc_area() for f in t.faces) < 0: bmesh.ops.reverse_faces(t, faces=t.faces)
    p.f._take(t, m, mtx=F.m(a, b, c))
def stripes(p, F, x0, y0, x1, y1, step, lean, m, c, start=0.0, duty=0.5):
    """斜めの縞。step は縞の間隔、lean は上へ行くと右へずれる量。"""
    k = -int((lean + step) / step) - 1
    while x0 + start + k * step < x1:
        s = x0 + start + k * step; q = [(s, y0), (s + step * duty, y0), (s + step * duty + lean, y1), (s + lean, y1)]; k += 1
        for lim, keep in ((x0, 1), (x1, -1)):  # 左右のふちで切る
            r = []
            for a, b in zip(q, q[1:] + q[:1]):
                ia, ib = (a[0] - lim) * keep >= 0, (b[0] - lim) * keep >= 0
                if ia: r.append(a)
                if ia != ib: f = (lim - a[0]) / (b[0] - a[0]); r.append((lim, a[1] + (b[1] - a[1]) * f))
            q = r
            if len(q) < 3: break
        if len(q) >= 3: poly(p, F, q, m, c)

# ---------------------------------------------------------------- 立て看板 550×1400
def stand(name, plate):
    """後ろへ少し倒れた板と、紺色の山形鋼の脚。返す面の座標は mm で、左上が 0。"""
    p = new(name); s, k = math.sin(math.radians(12)), math.cos(math.radians(12)); F = Face((0, 0.25, 0), (-1, 0, 0), (0, -s, k)); B = 0.22
    fbox(p, F, 0, B + 0.7, 0.0, (0.55, 1.4, 0.004), plate, 0); G = Face(F.at(-0.275, B + 1.4, 0.0022), F.u, F.v)
    for a in (-0.258, 0.258):
        fbox(p, F, a, 0.8, -0.0045, (0.03, 1.6, 0.004), "navy", 0); fbox(p, F, a + (0.0145 if a > 0 else -0.0145), 0.8, -0.018, (0.004, 1.6, 0.03), "navy", 0)
        q = F.at(a, 0.9, -0.03); e = Vector((q.x, -0.27, 0.0)); p.cyl(q, e, 0.011, "navy", n=10); p.cyl(q - Vector((0.02, 0, 0)), q + Vector((0.02, 0, 0)), 0.014, "navy", n=10); p.f.lathe([(-0.002, 0.014), (0.02, 0.013)], e, q - e, "rubber", 10)
        p.f.tube([F.at(a, 0.34, -0.03), q.lerp(e, 0.62)], 0.005, "navy", 6, False)
    for b in (B + 0.02, B + 0.68, B + 1.38): fbox(p, F, 0, b, -0.0045, (0.49, 0.03, 0.004), "navy", 0)
    a, b = (F.at(x, 0.9, -0.03).lerp(Vector((F.at(x, 0, 0).x, -0.27, 0.0)), 0.72) for x in (-0.258, 0.258)); p.cyl(a, b, 0.008, "navy", n=8)
    p.bolts([F.at(x, B + y, 0.002) for x in (-0.258, 0.258) for y in (0.05, 0.7, 1.35)], F.n, 0.005, "steel")
    X = lambda x: x / 1000; Y = lambda y: -y / 1000
    def col(text, x, y, step, w, h, m, c=0.0012):
        for i, ch in enumerate(text): glyph(p, G, ch, X(x), Y(y + i * step), w / 1000, h / 1000, m, c)
    return p, G, col, lambda pts: [(X(x), Y(y)) for x, y in pts]

def stands():
    def edge(p, G, m, t): ring(p, G, 0.03, -1.37, 0.52, -0.03, t, m, 0.0006); bar(p, G, 0.03, -1.235, 0.52, -1.235 + t, m, 0.0006)
    p, G, col, P = stand("sign_keepout", "white"); edge(p, G, "notice", 0.009)
    col("立入禁止", 215, 190, 268, 250, 245, "signred"); col("工事関係者以外", 435, 125, 116, 100, 104, "notice")
    p, G, col, P = stand("sign_vehicle", "yellow"); edge(p, G, "signred", 0.012)
    col("工事用車両", 388, 135, 150, 170, 150, "signred"); col("出入口", 165, 435, 150, 170, 150, "signred")
    # 正面から見た車の絵
    poly(p, G, P(rounded_([(168, 848), (382, 848), (412, 1000), (138, 1000)], [34, 34, 0, 0])), "ink", 0.0006); poly(p, G, P(rounded_([(184, 866), (366, 866), (387, 975), (163, 975)], [22, 22, 6, 6])), "yellow", 0.0012)
    for x in (228, 322): poly(p, G, P(disc(x, 915, 20)), "ink", 0.0018); poly(p, G, P(rounded_([(x - 34, 975), (x - 30, 938), (x + 30, 938), (x + 34, 975)], [0, 18, 18, 0])), "ink", 0.0018)
    poly(p, G, P(rounded_([(142, 985), (408, 985), (438, 1025), (438, 1112), (112, 1112), (112, 1025)], [0, 0, 26, 0, 0, 26])), "ink", 0.0009)
    for x in (156, 394): poly(p, G, P(disc(x, 1050, 25)), "yellow", 0.0018)
    poly(p, G, P(rounded_([(96, 1108), (454, 1108), (454, 1158), (96, 1158)], 10)), "ink", 0.0012); poly(p, G, P(rounded_([(106, 1118), (444, 1118), (444, 1148), (106, 1148)], 5)), "yellow", 0.0018)
    for x in (140, 356): poly(p, G, P(rounded_([(x, 1156), (x + 54, 1156), (x + 54, 1192), (x, 1192)], [0, 0, 8, 8])), "ink", 0.0006)
    p, G, col, P = stand("sign_slow", "white"); edge(p, G, "notice", 0.009)
    poly(p, G, P(rounded_([(80, 72), (470, 72), (275, 425)], 26)), "signred", 0.0006); poly(p, G, P(rounded_([(142, 108), (408, 108), (275, 350)], 10)), "white", 0.0012)
    glyph(p, G, "徐", 0.235, -0.16, 0.078, 0.078, "notice", 0.0018); glyph(p, G, "行", 0.315, -0.16, 0.078, 0.078, "notice", 0.0018)
    col("徐行", 275, 625, 320, 235, 250, "signred"); col("工事中につき", 445, 470, 122, 88, 98, "notice"); col("ご協力ください", 106, 480, 110, 86, 92, "notice")

# ---------------------------------------------------------------- 柵
def fences():
    p = new("fence_safety")  # 金網のガードフェンス 1.8×1.8m。下に、橙と黒の縞の板
    for s in (-0.873, 0.873): pipe(p, (s, 0, 0.08), (s, 0, 1.8), r=0.0165); p.f.lathe([(0, 0.0165), (0.004, 0.014), (0.006, 0.002)], (s, 0, 1.8), (0, 0, 1), "galva", 12)
    for z in (1.765, 0.745, 0.145): pipe(p, (-0.873, 0, z), (0.873, 0, z), r=0.0135)
    # ひし形の金網
    x0, x1, z0, z1, w, h = -0.855, 0.855, 0.762, 1.748, 0.092, 0.088
    for d in (1, -1):
        k = -40
        while k < 60:
            a = x0 + k * w; k += 1; lo, hi = z0, z1; sl = d * (w / h); xa, xb = a, a + sl * (z1 - z0)
            if d < 0: xa, xb = a + (z1 - z0) * (w / h), a
            q, r = Vector((xa, 0.002 * d, z0)), Vector((xb, 0.002 * d, z1))
            for lim, keep in ((x0, 1), (x1, -1)):
                iq, ir = (q.x - lim) * keep >= 0, (r.x - lim) * keep >= 0
                if not iq and not ir: q = None; break
                if iq != ir:
                    m = q.lerp(r, (lim - q.x) / (r.x - q.x))
                    if iq: r = m
                    else: q = m
            if q and (q - r).length > 0.02: p.cyl(q, r, 0.0021, "galva", n=4, caps=False)
    for z in (z0, z1): p.cyl((x0, 0, z), (x1, 0, z), 0.0022, "galva", n=4, caps=False)
    for s in (-1, 1): p.cyl((s * 0.853, 0, z0), (s * 0.853, 0, z1), 0.0022, "galva", n=4, caps=False)
    # 板
    p.box((0, 0.004, 0.445), (1.7, 0.004, 0.545), "safety", 0)
    for s in (1, -1):
        F = front(0.004 + s * 0.0022, s, 0, 0.445); stripes(p, F, -0.838, -0.258, 0.838, 0.258, 0.262, 0.33, "ink", 0.0006, 0.13)
        for i, ch in enumerate("安全"): glyph(p, F, ch, -0.21 + i * 0.106, 0.085, 0.108, 0.108, "white", 0.0014)
        for i, ch in enumerate("第一"): glyph(p, F, ch, 0.106 + i * 0.106, 0.085, 0.108, 0.108, "white", 0.0014)
        bar(p, F, -0.042, 0.071, 0.042, 0.099, "white", 0.0014); bar(p, F, -0.014, 0.043, 0.014, 0.071, "white", 0.0014); bar(p, F, -0.014, 0.099, 0.014, 0.127, "white", 0.0014)
    # 板を留める金具と、となりとつなぐ金具
    for x in (-0.815, -0.265, 0.265, 0.815):
        for z, e in ((0.72, 1), (0.17, -1)): p.box((x, 0.009, z), (0.026, 0.003, 0.05), "galva", 0.001); p.bolts([(x, 0.0105, z - e * 0.01)], (0, 1, 0), 0.0055, "galva"); p.f.lathe([(-0.013, 0.0135), (-0.013, 0.0165), (0.013, 0.0165), (0.013, 0.0135)], (x, 0, 0.745 if e > 0 else 0.145), (1, 0, 0), "galva", 12)
    for s in (-0.873, 0.873): p.box((s * 0.985, 0.019, 0.46), (0.07, 0.004, 0.022), "galva", 0.002); p.bolts([(s * 0.985 + q * 0.024, 0.021, 0.46) for q in (-1, 1)], (0, 1, 0), 0.006, "galva"); p.f.lathe([(-0.018, 0.0165), (-0.018, 0.0215), (0.018, 0.0215), (0.018, 0.0165)], (s, 0, 1.3), (0, 0, 1), "galva", 14)
    for s in (-0.88, 0.88): p.prism([(-0.3, 0), (0.3, 0), (0.27, 0.07), (0.1, 0.11), (-0.1, 0.11), (-0.27, 0.07)], s - 0.075, s + 0.075, "concrete", bevel=0.012); p.f.tube([(s, -0.16, 0.1), (s, -0.15, 0.15), (s, -0.08, 0.15), (s, -0.07, 0.11)], 0.006, "galva", 5)

    p = new("barricade")  # A型バリケード 1.2×0.8m。黄色い鋼管の枠に、上だけ縞の板
    T, L = 0.8, 0.25
    for s in (1, -1):
        v = Vector((0, -s * (L - 0.012), T)); n_ = v.length; F = Face((0, s * L, 0), (-s, 0, 0), v)
        for a in (-0.585, 0.585): p.cyl(F.at(a, 0.0), F.at(a, n_), 0.0135, "yellow", n=14); p.f.lathe([(-0.002, 0.0165), (0.03, 0.0155), (0.032, 0.013)], F.at(a, 0), v, "rubber", 12)
        p.cyl(F.at(-0.585, n_), F.at(0.585, n_), 0.0135, "yellow", n=14); p.cyl(F.at(-0.585, 0.21), F.at(0.585, 0.21), 0.0065, "yellow", n=8)
        # 板：鋼管のすぐ下から 15cm
        y0, y1 = n_ - 0.18, n_ - 0.018; fbox(p, F, 0, (y0 + y1) / 2, 0.0, (1.146, y1 - y0, 0.0025), "yellow", 0)
        for e in (1, -1): Q = Face(F.at(0, 0, e * 0.0013), F.u * e, F.v); stripes(p, Q, -0.573, y0, 0.573, y1, 0.225, 0.15, "ink", 0.0006, 0.11)
        if s > 0:
            for i, ch in enumerate("安全第一"): glyph(p, F, ch, (i - 1.5) * 0.15, (y0 + y1) / 2, 0.112, 0.112, "white", 0.0028)
        for a in (-0.585, 0.585): p.f.tube([F.at(a, y0 + 0.02), F.at(a * 0.975, y0 + 0.02)], 0.004, "yellow", 6, False)
    for a in (-0.585, 0.585):  # 開きすぎを止める鎖と、上のちょうつがい
        p.f.tube([(a, L - 0.35 * (L - 0.012), T * 0.35), (a, 0, T * 0.29), (a, -L + 0.35 * (L - 0.012), T * 0.35)], 0.0028, "steel", 5); p.box((a, 0, T + 0.004), (0.022, 0.05, 0.012), "yellow", 0.003)

    p = new("pipe_guard")  # 緑の樹脂の台に、単管を2本渡した柵 1.8m
    def slot(y, z, ly, lz, r):  # 台の側面の長い穴
        for e in (1, -1):
            for x in (-0.7, 0.7): F = Face((x + e * 0.0262, y, z), (0, e, 0), (0, 0, 1)); poly(p, F, [(a * math.cos(r * e) - b * math.sin(r * e), a * math.sin(r * e) + b * math.cos(r * e)) for a, b in rounded_([(-ly / 2, -lz / 2), (ly / 2, -lz / 2), (ly / 2, lz / 2), (-ly / 2, lz / 2)], min(ly, lz) / 2 - 0.0005)], "pinegreen", 0.0004)
    H = 0.78; half = [(0.27, 0.0), (0.105, 0.62)] + [(0.105 * math.cos(a) , 0.62 + 0.16 * math.sin(a)) for a in [i * math.pi / 16 for i in range(1, 9)]]
    inn = [(0.205, 0.0), (0.047, 0.61)] + [(0.047 * math.cos(a), 0.61 + 0.1 * math.sin(a)) for a in [i * math.pi / 16 for i in range(1, 9)]]
    outer = half + [(-y, z) for y, z in half[:-1][::-1]]; inner = inn + [(-y, z) for y, z in inn[:-1][::-1]]
    for x in (-0.7, 0.7):
        t = bmesh.new(); V = [[t.verts.new((x + e * 0.026, *q)) for q in L_] for e in (-1, 1) for L_ in (outer, inner)]
        for i in range(len(outer) - 1):
            for a, b in ((0, 1), (1, 3), (3, 2), (2, 0)): t.faces.new((V[a][i], V[a][i + 1], V[b][i + 1], V[b][i]))
        for i in (0, -1): t.faces.new((V[0][i], V[1][i], V[3][i], V[2][i]))
        bmesh.ops.recalc_face_normals(t, faces=t.faces); p._take(t, "plagreen", 0.004, 1)
        for z, hh in ((0.215, 0.07), (0.475, 0.062)): p.box((x, 0, z), (0.046, 2 * (0.27 - z * 0.266) - 0.05, hh), "plagreen", 0.004)
    lean = math.atan2(0.165, 0.62)
    for s in (-1, 1):
        for z in (0.12, 0.31, 0.38, 0.56): slot(s * (0.2375 - z * 0.262), z, 0.026, 0.055, s * lean)
        slot(s * 0.075, 0.215, 0.07, 0.024, 0); slot(s * 0.05, 0.475, 0.05, 0.022, 0)
    for z in (H + 0.0235, 0.274):
        p.cyl((-0.9, 0, z), (0.9, 0, z), 0.0243, "galva", n=20)
        for s in (-1, 1):
            p.f.cyl((s * 0.9, 0, z), (s * 0.9006, 0, z), 0.021, "ink", n=20); p.f.lathe([(-0.014, 0.0243), (-0.014, 0.0275), (0.014, 0.0275), (0.014, 0.0243)], (s * 0.7, 0, z), (1, 0, 0), "steel", 20)
            for q in (-1, 1): p.box((s * 0.7, q * 0.011, z + 0.036), (0.026, 0.003, 0.024), "steel", 0.001); p.box((s * 0.7, q * 0.027, z - 0.012), (0.03, 0.004, 0.034), "steel", 0.001)
            p.f.cyl((s * 0.7, -0.022, z + 0.038), (s * 0.7, 0.022, z + 0.038), 0.004, "steel", n=8)

# ---------------------------------------------------------------- 矢印板とクッションドラム
def markers():
    for name, plate, arrow in (("arrow_red", "platered", "white"), ("arrow_yellow", "yellow", "signred")):
        p = new(name)  # 折り曲げた1枚の板 800×500mm。両面に同じ向きの矢印
        A = [(-0.24, 0.006), (-0.21, 0.006), (-0.026, 0.462), (-0.014, 0.47), (0.014, 0.47), (0.026, 0.462), (0.21, 0.006), (0.24, 0.006)]
        B = [(0.24, 0.0), (0.2055, 0.0), (0.0225, 0.456), (0.0125, 0.464), (-0.0125, 0.464), (-0.0225, 0.456), (-0.2055, 0.0), (-0.24, 0.0)]
        t = bmesh.new(); n = len(A); V = [[t.verts.new((x, *q)) for q in L_] for x in (-0.4, 0.4) for L_ in (A, B[::-1])]
        for i in range(n - 1):
            for a, b in ((0, 2), (2, 3), (3, 1), (1, 0)): t.faces.new((V[a][i], V[a][i + 1], V[b][i + 1], V[b][i]))
        for i in (0, n - 1): t.faces.new((V[0][i], V[1][i], V[3][i], V[2][i]))
        bmesh.ops.recalc_face_normals(t, faces=t.faces); p._take(t, plate)
        for s in (1, -1):
            v = Vector((0, -s * 0.184, 0.456)); F = Face((0, s * 0.21, 0.006), (-s, 0, 0), v); k = lambda q: [(s * a, b + 0.225) for a, b in q]
            poly(p, F, k(rounded_([(-0.335, 0), (-0.115, 0.178), (-0.075, 0.15), (-0.135, 0.057), (0.335, 0.057), (0.335, -0.057), (-0.135, -0.057), (-0.075, -0.15), (-0.115, -0.178)], [0, 0.02, 0.03, 0, 0, 0, 0, 0.03, 0.02])), arrow, 0.0008)
            poly(p, F, rounded_([(-0.055, 0.418), (0.055, 0.418), (0.055, 0.444), (-0.055, 0.444)], 0.0125), "ink", 0.0008)
    p = new("drum_guard")  # クッションドラム 直径60cm、高さ85cm
    p.lathe([(0, 0.27), (0.0, 0.29), (0.015, 0.302), (0.075, 0.302), (0.092, 0.29), (0.1, 0.29), (0.112, 0.283)], (0, 0, 0), (0, 0, 1), "yellow", 48)
    p.lathe([(0.598, 0.283), (0.61, 0.294), (0.628, 0.294), (0.638, 0.284), (0.67, 0.284), (0.678, 0.29), (0.69, 0.29), (0.7, 0.302), (0.79, 0.302), (0.8, 0.29), (0.8, 0.1)], (0, 0, 0), (0, 0, 1), "yellow", 48)
    p.lathe([(0.8, 0.1), (0.802, 0.092), (0.845, 0.066), (0.85, 0.06), (0.85, 0.032), (0.82, 0.03)], (0, 0, 0), (0, 0, 1), "yellow", 32); p.f.cyl((0, 0, 0.8), (0, 0, 0.832), 0.031, "ink", n=24)
    for m in ("signred", "white"):
        t = bmesh.new(); N = 60
        for r in range(3):
            for i in range(N):
                if ((i // 6) + r) % 2 == (m == "white"):
                    q = [(0.283 * math.cos(a), 0.283 * math.sin(a)) for a in (i * math.tau / N, (i + 1) * math.tau / N)]; z0, z1 = 0.11 + r * 0.163, 0.11 + (r + 1) * 0.163
                    t.faces.new([t.verts.new(c) for c in ((*q[0], z0), (*q[1], z0), (*q[1], z1), (*q[0], z1))])
        bmesh.ops.remove_doubles(t, verts=t.verts, dist=1e-5); p._take(t, m)
    for k in range(4):  # 上のふちの、4つに切れた立ち上がり
        t = bmesh.new(); S = [[t.verts.new((r * math.cos(a), r * math.sin(a), z)) for r, z in ((0.302, 0.785), (0.302, 0.843), (0.295, 0.85), (0.24, 0.85), (0.232, 0.843), (0.228, 0.79))] for a in [k * math.pi / 2 + 0.18 + j * (math.pi / 2 - 0.36) / 10 for j in range(11)]]
        for a, b in zip(S, S[1:]):
            for i in range(6): t.faces.new((a[i], b[i], b[(i + 1) % 6], a[(i + 1) % 6]))
        t.faces.new(S[0]); t.faces.new(S[-1]); bmesh.ops.recalc_face_normals(t, faces=t.faces); p._take(t, "yellow")

stands(); fences(); markers()
