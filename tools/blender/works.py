"""トンネルの仕上げに使うもの（型枠台車、ラインマーカー、照明の取り付け位置）。works.glb になる。
どれも現場でよく見る仕組みをもとにした創作で、実在の会社名や製品は写していない。前は y（ゲームでは -z）。"""
src = open(__file__.replace("works.py", "site.py"), encoding="utf8").read()
exec(compile(src[:src.index("# ---------------------------------------------------------------- 開通した道")].replace("site.py", "works.py"), "site.py", "exec"))
for n, c, r, m in [("frame", "#D9A21B", 0.42, 0.1), ("skin", "#7F868A", 0.4, 0.75), ("rib", "#5A6166", 0.5, 0.6), ("oil", "#C9CDCE", 0.18, 0.95), ("cable", "#141414", 0.7, 0), ("grate", "#6D7375", 0.55, 0.7), ("paintwhite", "#F2F2EC", 0.6, 0)]: mat(n, c, r, m)
mat("screen", "#0C2A22", 0.2, emit=(0.3, 1, 0.7), power=0.3)
W, S = 3.45, 2.1  # 覆工の内側。game/src/works.rs の WALL、SPRING と同じ
L = 10.5; H = L / 2
R = W - 0.012

def arc(a, r=R): return (math.cos(a) * r, S + math.sin(a) * r)
def hbeam(p, a, b, w, m="frame", up=(0, 0, 1)):
    """H形の梁。a から b へ。"""
    a, b, up = Vector(a), Vector(b), Vector(up); d = b - a; y = d.normalized(); x = y.cross(up).normalized(); z = x.cross(y); mtx = Matrix.Translation((a + b) / 2) @ Matrix((x, y, z)).transposed().to_4x4()
    for c, s in (((0, 0, w / 2 - 0.012), (w, d.length, 0.024)), ((0, 0, -w / 2 + 0.012), (w, d.length, 0.024)), ((0, 0, 0), (0.018, d.length, w - 0.04))):
        t = bmesh.new(); bmesh.ops.create_cube(t, size=1); bmesh.ops.scale(t, vec=s, verts=t.verts); bmesh.ops.translate(t, vec=c, verts=t.verts); p._take(t, m, 0.004, 1, mtx=mtx)
    # 端の当て板とボルト、つけ根の溶接
    if w > 0.15:
        for e, k in ((a, 1), (b, -1)): q = Face(e + y * k * 0.012, x, z); fbox(p, q, 0, 0, 0, (w + 0.05, w + 0.05, 0.02), m, 0.002); p.bolts([q.at(u * w * 0.36, v * w * 0.36, 0.01) for u in (-1, 1) for v in (-1, 1)], q.n, 0.013, "steel"); p.bolts([q.at(u * w * 0.36, v * w * 0.36, -0.01) for u in (-1, 1) for v in (-1, 1)], -q.n, 0.013, "steel")
def panel(p, section, windows):
    """型枠の面。section は (x, z, 内向きの法線) の並び。windows は (列, 行) の抜く窓。"""
    n = 28; ys = [-H + L * k / n for k in range(n + 1)]
    t = bmesh.new(); f = [[t.verts.new((x, y, z)) for y in ys] for x, z, _ in section]; g = [[t.verts.new((x + q[0] * 0.03, y, z + q[1] * 0.03)) for y in ys] for x, z, q in section]
    solid = lambda i, k: 0 <= i < len(section) - 1 and 0 <= k < n and (k, i) not in windows
    for i in range(len(section) - 1):
        for k in range(n):
            if not solid(i, k): continue
            t.faces.new((f[i][k], f[i][k + 1], f[i + 1][k + 1], f[i + 1][k])); t.faces.new((g[i][k], g[i + 1][k], g[i + 1][k + 1], g[i][k + 1]))
            for (di, dk), (a, b) in (((0, -1), ((i, k), (i + 1, k))), ((0, 1), ((i + 1, k + 1), (i, k + 1))), ((-1, 0), ((i, k + 1), (i, k))), ((1, 0), ((i + 1, k), (i + 1, k + 1)))):
                if not solid(i + di, k + dk): t.faces.new((f[a[0]][a[1]], f[b[0]][b[1]], g[b[0]][b[1]], g[a[0]][a[1]]))
    p._take(t, "skin"); B, C = [], []
    # 型枠の裏：継ぎ目に並ぶボルトと、振動機を付ける台
    for i in range(1, len(section) - 1):
        x, z, q = section[i]
        for k in range(n):
            if (k, i) in windows or (k, i - 1) in windows: continue
            B.append(Matrix.Translation((x + q[0] * 0.038, (ys[k] + ys[k + 1]) / 2, z + q[1] * 0.038)) @ Vector((0, 0, 1)).rotation_difference(Vector((q[0], 0, q[1]))).to_matrix().to_4x4())
    p.f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=True, segments=6, radius1=0.016, radius2=0.015, depth=0.018), B, "steel")
    # 裏の骨：輪と、進む向きの梁
    for k in range(8):
        y = -H + 0.05 + (L - 0.1) * k / 7
        for (x0, z0, q0), (x1, z1, q1) in zip(section, section[1:]):
            if any(abs(ys[w[0]] + L / n / 2 - y) < 0.3 and section[w[1]][0] == x0 and section[w[1]][1] == z0 for w in windows): continue
            t = bmesh.new(); A = [t.verts.new((x + q[0] * o, y + s, z + q[1] * o)) for x, z, q in ((x0, z0, q0), (x1, z1, q1)) for o in (0.03, 0.17) for s in (-0.012, 0.012)]
            for a, b, c, d in ((0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)): t.faces.new((A[a], A[b], A[c], A[d]))
            bmesh.ops.recalc_face_normals(t, faces=t.faces); p._take(t, "rib")
    for i in range(0, len(section), 2):
        x, z, q = section[i]; hbeam(p, (x + q[0] * 0.13, -H, z + q[1] * 0.13), (x + q[0] * 0.13, H, z + q[1] * 0.13), 0.1, "rib", (q[0], 0, q[1]))
def frame_window(p, x, z, q, y, w, h):
    t = Vector((-q[1], 0, q[0]))
    for s in (-1, 1):
        c = Vector((x + q[0] * 0.05, y, z + q[1] * 0.05)); a = c + t * (h / 2) * s; b = Vector((c.x, y + s * w / 2, c.z))
        p.cyl(a - Vector((0, w / 2, 0)), a + Vector((0, w / 2, 0)), 0.018, "frame", n=6); p.cyl(b - t * h / 2, b + t * h / 2, 0.018, "frame", n=6)
    a = Vector((x + q[0] * 0.07, y + w / 2 + 0.24, z + q[1] * 0.07)); p.box(a, (0.03, w * 0.95, h * 0.95), "skin", 0.006, (0, -math.degrees(math.atan2(q[1], q[0])), 0))  # 開けたふた

def form():
    p = new("form")
    for s in (-1, 1):
        x = 2.36 * s
        hbeam(p, (x, -H + 0.1, 0.62), (x, H - 0.1, 0.62), 0.3); hbeam(p, (x, -H + 0.1, 3.78), (x, H - 0.1, 3.78), 0.26)
        for k in range(5):
            y = -4.7 + k * 2.35; hbeam(p, (x, y, 0.76), (x, y, 3.66), 0.22, up=(0, 1, 0))
            if k < 4: a, b = (x, y + 0.1, 0.8), (x, y + 2.25, 3.6); p.cyl(a if k % 2 else (x, y + 0.1, 3.6), b if k % 2 else (x, y + 2.25, 0.8), 0.045, "frame", n=8)
            # 横のジャッキ
            for z, xo in ((1.05, W - 0.2), (2.5, W - 0.24)): p.cyl((x + s * 0.1, y, z), (x + s * 0.55, y, z), 0.055, "frame", n=18); p.lathe([(0, 0.055), (0, 0.068), (0.05, 0.068), (0.05, 0.036)], (x + s * 0.52, y, z), (s, 0, 0), "frame", 18); p.cyl((x + s * 0.5, y, z), (s * xo, y, z), 0.033, "oil", n=16); p.lathe([(0, 0.085), (0.1, 0.085)], (x + s * 0.02, y, z), (s, 0, 0), "dark", 18); hose(p, [(x + s * 0.16, y, z + 0.06), (x + s * 0.18, y + 0.05, z + 0.16), (x + s * 0.06, y + 0.12, z + 0.3), (x, y + 0.14, z + 0.5)], 0.011); hose(p, [(x + s * 0.46, y, z + 0.06), (x + s * 0.4, y + 0.08, z + 0.18), (x + s * 0.1, y + 0.16, z + 0.34), (x, y + 0.17, z + 0.5)], 0.011)
        for y in (-4.3, -3.75, 3.75, 4.3): p.lathe([(-0.1, 0.12), (-0.105, 0.2), (-0.08, 0.235), (0.08, 0.235), (0.105, 0.2), (0.1, 0.12)], (x, y, 0.235), (1, 0, 0), "rubber", 34); p.f.batch(lambda t: bmesh.ops.create_cube(t, size=1), [Matrix.Translation((x + e * 0.05, y + math.cos(a) * 0.235, 0.235 + math.sin(a) * 0.235)) @ Matrix.Rotation(a, 4, "X") @ Matrix.Rotation(e * 0.5, 4, "Y") @ Matrix.Diagonal((0.08, 0.005, 0.018, 1)) for e in (-1, 1) for a in [i * math.tau / 26 for i in range(26)]], "ink"); [p.lathe([(0.085, 0.13), (0.11, 0.12), (0.09, 0.08), (0.13, 0.05), (0.135, 0.01)], (x, y, 0.235), (e, 0, 0), "frame", 22) for e in (-1, 1)]; p.bolts([(x + e * 0.103, y + math.cos(a) * 0.095, 0.235 + math.sin(a) * 0.095) for e in (1,) for a in [i * math.tau / 6 for i in range(6)]], (1, 0, 0), 0.011, "steel")
        for y in (-4.03, 4.03): p.box((x, y, 0.42), (0.32, 0.9, 0.12), "dark", 0.02); p.box((x + s * 0.24, y, 0.36), (0.16, 0.34, 0.26), "frame", 0.03)
        # 上の作業床と手すり
        for k in range(7): grating(p, top(3.95, s * 1.98, -4.38 + k * 1.46), 0.9, 1.44, "grate", 0.05)
        # 油の管が柱に沿って走る
        pipes(p, [(x - s * 0.13, -4.6, 3.55), (x - s * 0.13, -1.5, 3.55), (x - s * 0.13, 1.5, 3.55), (x - s * 0.13, 4.6, 3.55)], [(0, 0, 0), (0, 0, 0.035), (0, 0, 0.07)], 0.011, "steel", 6)
    for k in range(5):
        y = -4.7 + k * 2.35; hbeam(p, (-2.45, y, 3.78), (2.45, y, 3.78), 0.24)
        for x in (-1.25, 1.25): p.lathe([(0, 0.12), (0.02, 0.12), (0.022, 0.075), (0.45, 0.075), (0.452, 0.09), (0.49, 0.09), (0.49, 0.047)], (x, y, 3.88), (0, 0, 1), "frame", 22); p.bolts([(x + math.cos(a) * 0.1, y + math.sin(a) * 0.1, 3.9) for a in [i * math.tau / 6 for i in range(6)]], (0, 0, 1), 0.011, "steel"); z = S + math.sqrt((W - 0.2) ** 2 - x * x); p.cyl((x, y, 4.3), (x, y, z), 0.045, "oil", n=18)
        for s in (-1, 1): p.cyl((s * 2.3, y, 3.2), (s * 1.6, y, 3.68), 0.04, "frame", n=8)
    # コンクリートの配管。後ろの下から天井の真ん中へ
    p.tube([(1.75, -H - 0.5, 0.35), (1.75, -H - 0.35, 1.2), (1.75, -H - 0.28, 3.0), (1.6, -H - 0.1, 4.1), (0.7, -4.6, 4.35), (0.0, -3.6, 4.4), (0, 3.4, 4.4)], 0.075, "galva", 18); [p.f.lathe([(-0.035, 0.078), (-0.035, 0.1), (0.035, 0.1), (0.035, 0.078)], (0, y, 4.4), (0, 1, 0), "dark", 18) for y in (-3.4, -1.6, 1.6, 3.2)]; [p.f.box((0.1, y, 4.4), (0.07, 0.05, 0.05), "steel", 0.008) for y in (-3.4, -1.6, 1.6, 3.2)]
    for y in (-3.0, 0.0, 3.0): p.cyl((0, y, 4.4), (0, y, 5.2), 0.07, "galva", n=12); p.cyl((0, y, 4.72), (0, y, 4.84), 0.1, "frame", n=12); p.box((0.16, y, 4.78), (0.22, 0.03, 0.03), "red", 0.005)
    for q in ((1.75, -H - 0.29, 2.6), (1.75, -H - 0.31, 1.7)): p.cyl(Vector(q) - Vector((0, 0, 0.05)), Vector(q) + Vector((0, 0, 0.05)), 0.105, "dark", n=12)
    # 後ろの押し手、操作盤、はしご、灯り
    y = -H - 0.5
    for s in (-1, 1): p.tube([(s * 0.75, -H + 0.35, 1.1), (s * 0.75, y + 0.1, 1.1), (s * 0.68, y, 1.1)], 0.026, "frame", 8); p.cyl((s * 0.75, -4.7, 1.1), (s * 0.75, -H + 0.4, 1.1), 0.03, "frame", n=8)
    for k in range(10): p.cyl((-0.68 + k * 0.136, y, 1.1), (-0.68 + (k + 1) * 0.136, y, 1.1), 0.026, "stripe" if k % 2 else "ink", n=10, caps=False)
    hbeam(p, (-2.3, -4.7, 1.1), (-0.7, -4.7, 1.1), 0.1); hbeam(p, (0.7, -4.7, 1.1), (2.3, -4.7, 1.1), 0.1)
    p.box((-1.35, -H + 0.12, 1.42), (0.62, 0.24, 0.5), "panel", 0.02); label(p, front(-H - 0.001, -1, -1.35, 1.215), 0.12, 0, 0.26, 0.05, "はさまれ注意"); [p.f.cyl((-1.35 + a * 0.27, -H + 0.0, 1.42 + b * 0.2), (-1.35 + a * 0.27, -H - 0.004, 1.42 + b * 0.2), 0.012, "steel", n=12) for a in (-1, 1) for b in (-1, 1)]; p.f.lathe([(0, 0.02), (0.02, 0.026), (0.03, 0.034), (0.045, 0.03)], (-1.1, -H, 1.5), (0, -1, 0), "red", 16); p.box((-1.35, -H - 0.005, 1.5), (0.34, 0.014, 0.2), "screen", 0.004)
    for k, m in enumerate(("red", "signgreen", "yellow", "ink")): p.cyl((-1.53 + k * 0.12, -H + 0.0, 1.27), (-1.53 + k * 0.12, -H - 0.03, 1.27), 0.024, m, n=12)
    p.tube([(-1.35, -H + 0.2, 1.15), (-1.6, -4.9, 0.9), (-2.2, -4.75, 0.8)], 0.02, "cable", 6)
    for s in (-1, 1): p.cyl((2.0 + s * 0.2, -H + 0.02, 0.55), (2.0 + s * 0.2, -H + 0.02, 4.9), 0.02, "frame", n=8) if False else p.cyl((-2.05 + s * 0.19, -H - 0.06, 0.5), (-2.05 + s * 0.19, -H - 0.06, 4.85), 0.02, "frame", n=8)
    for k in range(14): p.cyl((-2.24, -H - 0.06, 0.7 + k * 0.29), (-1.86, -H - 0.06, 0.7 + k * 0.29), 0.013, "frame", n=6)
    p.box((0, -H - 0.02, 3.98), (2.2, 0.03, 0.36), "white", 0.01); text(p, "型枠台車　安全第一", (0, -H - 0.04, 3.98), 0.23, "signgreen", rz=0, wide=2.0)
    for s in (-1, 1):
        for y0, f in ((-H + 0.05, -1), (H - 0.05, 1)): p.box((s * 1.5, y0, 3.5), (0.26, 0.12, 0.18), "dark", 0.02); p.box((s * 1.5, y0 + f * 0.065, 3.5), (0.21, 0.012, 0.13), "lamp", 0.003)
    # 面。天井と左右の3枚に分かれ、外すときに少し縮む
    a0 = math.radians(33); N = 14; q = lambda a: (-math.cos(a), -math.sin(a))
    crown = [(*arc(a), q(a)) for a in [math.pi - a0 - (math.pi - 2 * a0) * k / N for k in range(N + 1)]]
    k = Part("crown", (0, 0, 0), p); win = {(c + d, i) for c in (4, 12, 22) for d in (0, 1) for i in (4, 9)}; panel(k, crown, win)
    for c in (4, 12, 22):
        for i in (4, 9): m = [(crown[i][j] + crown[i + 1][j]) / 2 for j in (0, 1)]; nn = Vector(((crown[i][2][0] + crown[i + 1][2][0]) / 2, (crown[i][2][1] + crown[i + 1][2][1]) / 2)).normalized(); frame_window(k, m[0], m[1], (nn.x, nn.y), -H + L * (c + 1) / 28, 0.75, 0.47)
    for s, name in ((-1, "side_l"), (1, "side_r")):
        zs = [0.3, 0.72, 1.14, 1.56, 1.98]; sec = [(s * R, z, (-s, 0)) for z in zs] + [(s * arc(a)[0], arc(a)[1], (-s * math.cos(a), -math.sin(a))) for a in [a0 * k / 4 for k in range(0, 5)]]
        k = Part(name, (0, 0, 0), p); win = {(c + d, i) for c in (2, 9, 17, 24) for d in (0, 1) for i in (2,)} | {(c + d, 6) for c in (6, 14, 20) for d in (0, 1)}; panel(k, sec, win)
        for c in (2, 9, 17, 24): frame_window(k, s * R, 1.35, (-s, 0), -H + L * (c + 1) / 28, 0.75, 0.42)
        for c in (6, 14, 20): a = a0 * 1.5 / 4; frame_window(k, s * arc(a)[0], arc(a)[1], (-s * math.cos(a), -math.sin(a)), -H + L * (c + 1) / 28, 0.75, 0.47)

def marker():
    """手押しのラインマーカー。塗料が出る口が原点。押す人は後ろに立つ。"""
    p = new("marker")
    for s in (-1, 1): p.tube([(s * 0.27, 0.62, 0.3), (s * 0.27, 0.2, 0.32), (s * 0.27, -0.5, 0.34), (s * 0.25, -0.78, 0.62), (s * 0.24, -0.98, 0.98), (s * 0.24, -1.12, 1.0)], 0.02, "yellow", 8); p.cyl((s * 0.24, -1.0, 0.985), (s * 0.24, -1.16, 1.0), 0.026, "rubber", n=10)
    p.cyl((-0.24, -0.93, 0.9), (0.24, -0.93, 0.9), 0.016, "yellow", n=8)
    for y in (0.6, 0.15, -0.45): p.cyl((-0.27, y, 0.31), (0.27, y, 0.31), 0.018, "yellow", n=8)
    for s in (-1, 1): p.lathe([(-0.022, 0.1), (-0.03, 0.12), (-0.028, 0.14), (0, 0.15), (0.028, 0.14), (0.03, 0.12), (0.022, 0.1)], (s * 0.34, -0.38, 0.15), (1, 0, 0), "rubber", 34); p.lathe([(-0.02, 0.102), (0.026, 0.102), (0.02, 0.085), (0.0, 0.03), (0.035, 0.024), (0.04, 0.01)], (s * 0.34, -0.38, 0.15), (s, 0, 0), "yellow", 24); p.f.batch(lambda t: bmesh.ops.create_cube(t, size=1), [Matrix.Translation((s * 0.34 + e * 0.012, -0.38 + math.cos(a) * 0.1485, 0.15 + math.sin(a) * 0.1485)) @ Matrix.Rotation(a, 4, "X") @ Matrix.Rotation(e * 0.6, 4, "Y") @ Matrix.Diagonal((0.022, 0.003, 0.012, 1)) for e in (-1, 1) for a in [i * math.tau / 30 for i in range(30)]], "ink"); p.bolts([(s * 0.362, -0.38 + math.cos(a) * 0.05, 0.15 + math.sin(a) * 0.05) for a in (0.5, 2.1, 3.7, 5.2)], (s, 0, 0), 0.006, "steel"); p.box((s * 0.31, -0.38, 0.25), (0.03, 0.05, 0.16), "yellow", 0.005)
    p.cyl((-0.02, 0.62, 0.09), (0.02, 0.62, 0.09), 0.09, "rubber", n=20, bevel=0.01); p.tube([(0.035, 0.62, 0.09), (0.04, 0.6, 0.24), (0, 0.6, 0.31)], 0.012, "yellow", 6)
    # 塗料の釜とふた、下のバーナー
    p.lathe([(0, 0.16), (0.03, 0.2), (0.36, 0.2), (0.38, 0.21), (0.4, 0.21), (0.42, 0.17), (0.45, 0.05)], (0, 0.22, 0.36), (0, 0, 1), "yellow", 26); p.tube([(-0.07, 0.22, 0.8), (-0.05, 0.22, 0.86), (0.05, 0.22, 0.86), (0.07, 0.22, 0.8)], 0.01, "ink", 6)
    p.lathe([(0, 0.13), (0.05, 0.17), (0.09, 0.17)], (0, 0.22, 0.25), (0, 0, 1), "dark", 20); p.tube([(0.2, 0.22, 0.42), (0.26, 0.05, 0.34), (0.1, 0.0, 0.2), (0, 0, 0.13)], 0.022, "galva", 8)
    for k in range(5): p.box((-0.16 + k * 0.08, 0.425, 0.56), (0.03, 0.008, 0.2), "ink", 0.0) if k % 2 == 0 else None
    # 釜のふたの蝶番とつまみ、温度計、点火の口、注意の札、こぼれた塗料
    p.f.lathe([(0, 0.03), (0.02, 0.03), (0.022, 0.024)], (0.12, 0.38, 0.62), (0.6, 0.8, 0), "steel", 16); p.f.cyl((0.133, 0.396, 0.62), (0.1345, 0.398, 0.62), 0.023, "white", n=16); label(p, front(0.4225, 1, 0.0, 0.42), 0, 0, 0.16, 0.05, "高温注意"); p.bolts([(math.cos(a) * 0.19, 0.22 + math.sin(a) * 0.19, 0.76) for a in [i * math.tau / 10 for i in range(10)]], (0, 0, 1), 0.007, "steel")
    for a in range(9): p.f.tube([(math.cos(a * 2.4) * 0.2, 0.22 + math.sin(a * 2.4) * 0.2, 0.73), (math.cos(a * 2.4) * 0.206, 0.22 + math.sin(a * 2.4) * 0.206, 0.66), (math.cos(a * 2.4) * 0.203, 0.22 + math.sin(a * 2.4) * 0.203, 0.7 - 0.03 * (a % 5))], 0.008, "paintwhite", 6)
    # 線を引く口（幅15cm）
    p.box((0, 0.0, 0.07), (0.19, 0.11, 0.12), "galva", 0.012); p.box((0, -0.045, 0.012), (0.16, 0.02, 0.02), "paintwhite", 0.003); p.box((0, 0.0, 0.15), (0.06, 0.05, 0.08), "dark", 0.01)
    # ガラス粒の箱、ガスの小瓶、ハンドルの引き金
    p.box((0, -0.2, 0.46), (0.3, 0.22, 0.24), "panel", 0.02, taper=(1.15, 1.1)); p.box((0, -0.2, 0.585), (0.35, 0.26, 0.02), "galva", 0.005); p.cyl((0, -0.2, 0.34), (0, -0.11, 0.06), 0.014, "galva", n=8)
    p.lathe([(0, 0.1), (0.02, 0.115), (0.28, 0.115), (0.34, 0.07), (0.37, 0.03)], (-0.02, -0.56, 0.36), (0, 0, 1), "bronze", 20); p.tube([(-0.02, -0.56, 0.73), (0.1, -0.4, 0.7), (0.16, 0.1, 0.4), (0.1, 0.2, 0.3)], 0.009, "cable", 6)
    p.tube([(0.2, -1.05, 0.95), (0.18, -0.9, 0.86), (0.12, -0.4, 0.5), (0.03, -0.02, 0.2)], 0.006, "cable", 5)
    # 先の狙い棒
    p.tube([(0, 0.62, 0.3), (0, 0.95, 0.2), (0, 1.08, 0.06)], 0.009, "signred", 6)

def lamps():
    p = new("lamp_mark")  # 照明を付ける所の印。z=0 が取り付け面で、下に吊る
    for a in (45, -45): p.box((0, 0, -0.004), (0.34, 0.035, 0.006), "signred", 0, (0, 0, a))
    for y in (-0.42, 0.42): p.cyl((0, y, 0), (0, y, -0.07), 0.011, "galva", n=8); p.cyl((0, y, -0.03), (0, y, -0.045), 0.026, "galva", n=6)
    p.tube([(0.1, 0.6, -0.02), (0.13, 0.35, -0.16), (0.05, 0.15, -0.22), (0.12, 0.05, -0.12)], 0.012, "cable", 6)
    p = new("tunnel_lamp_off")  # 消えている照明。site.py の tunnel_lamp と同じ形
    p.box((0, 0, -0.012), (0.16, 0.5, 0.024), "galva", 0.004); [p.box((0, y, -0.045), (0.05, 0.04, 0.08), "galva", 0.006) for y in (-0.2, 0.2)]; p.prism([(-0.15, -0.09), (-0.11, -0.075), (0.11, -0.075), (0.15, -0.09), (0.16, -0.175), (0.15, -0.205), (-0.15, -0.205), (-0.16, -0.175)], -0.62, 0.62, "galva", axis="y", bevel=0.008); p.box((0, 0, -0.208), (0.27, 1.19, 0.012), "dark", 0.004); p.box((0, 0, -0.214), (0.235, 1.14, 0.012), "panel", 0.005)
    for y in (-0.63, 0.63): p.box((0, y, -0.14), (0.3, 0.025, 0.115), "dark", 0.01)
    for s in (-1, 1): [p.f.box((s * 0.155, y, -0.19), (0.02, 0.06, 0.05), "steel", 0.004) for y in (-0.4, 0.0, 0.4)]
    p.bolts([(a * 0.055, b * 0.21, -0.025) for a in (-1, 1) for b in (-1, 1)], (0, 0, -1), 0.011, "steel"); p.tube([(0.1, 0.62, -0.1), (0.14, 0.72, -0.06), (0.17, 0.9, -0.03), (0.18, 1.6, -0.02)], 0.012, "dark", 8); p.box((0.18, 1.62, -0.025), (0.12, 0.12, 0.05), "dark", 0.01)

form(); marker(); lamps(); flush("works", (4096, 0.012, 40))
finish(None)
