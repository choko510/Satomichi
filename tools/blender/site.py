"""工事現場の小物と、開通した道に付くもの（坑門、照明、支柱）。site.glb になる。
どれも日本の現場でよく見る形をもとにした創作で、実在の会社名や製品は写していない。前は y（ゲームでは -z）。"""
src = open(__file__.replace("site.py", "props.py"), encoding="utf8").read()
exec(compile(src[:src.index("# ---------------------------------------------------------------- 屋根")].replace('"props.py", "kit.py"', '"site.py", "kit.py"'), "props.py", "exec"))
for n, c, r, m in [("sheet", "#2A5FA8", 0.55, 0), ("panel", "#E4E6E3", 0.4, 0.1), ("moss", "#5E6A4C", 0.95, 0), ("old", "#8F8B80", 0.95, 0), ("ash", "#9B978C", 0.93, 0), ("plate", "#5D5650", 0.55, 0.6), ("rust", "#7A4A30", 0.8, 0.3), ("ink", "#17181A", 0.6, 0), ("signred", "#C02418", 0.45, 0), ("signgreen", "#1E7A46", 0.45, 0), ("yellow", "#EDB91C", 0.45, 0),
                   ("bag", "#C9C6B4", 0.95, 0), ("animal", "#B98A4E", 0.5, 0), ("belly", "#EFE4C8", 0.5, 0), ("blue", "#2C6FB5", 0.45, 0), ("aqua", "#7FB5B0", 0.4, 0), ("bronze", "#3A3328", 0.4, 0.5), ("wood", "#B08A5C", 0.85, 0)]: mat(n, c, r, m)
FONT = bpy.data.fonts.load(os.path.join(ROOT, "assets", "fonts", "ZenKakuGothicNew-Bold.ttf"))

def text(p, s, at, size, m, depth=0.004, rx=90, rz=180, wide=None):
    """文字を面にして貼る。前（y の正の向き）から読める。wide に収まらなければ縮める。"""
    c = bpy.data.curves.new("t", "FONT"); c.body = s; c.font = FONT; c.size = size; c.align_x = "CENTER"; c.align_y = "CENTER"; c.resolution_u = 2; c.space_line = 0.95
    o = bpy.data.objects.new("t", c); bpy.context.scene.collection.objects.link(o); bpy.context.view_layer.update()
    me = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    t = bmesh.new(); t.from_mesh(me); o.to_mesh_clear()
    w = max(v.co.x for v in t.verts) - min(v.co.x for v in t.verts); k = min(1, wide / w) if wide else 1
    bmesh.ops.scale(t, vec=(k, 1, 1), verts=t.verts)
    bpy.data.objects.remove(o); bpy.data.curves.remove(c)
    p._take(t, m, mtx=Matrix.Translation(at) @ Euler((math.radians(rx), 0, math.radians(rz))).to_matrix().to_4x4())

def pipe(p, a, b, m="galva", r=0.0243): p.cyl(a, b, r, m, n=8)

# ---------------------------------------------------------------- 開通した道
W, S = 3.45, 2.1  # 覆工の内側。game/src/works.rs の WALL、SPRING と同じ
def portal():
    p = new("portal"); rnd = random.Random(3)
    T = 0.62; hw, top = 6.4, 7.7
    N = 26; ang = [math.pi - math.pi * k / N for k in range(N + 1)]
    inn = [(-W, -1.2), (-W, 0.9)] + [(math.cos(a) * W, S + math.sin(a) * W) for a in ang] + [(W, 0.9), (W, -1.2)]
    # 壁：穴の縁から外の四角まで、扇形に面を張る
    def edge(q):
        x, z = q
        if z <= S: return (math.copysign(hw, x), z)
        dx, dz = x, z - S; k = min(hw / abs(dx) if abs(dx) > 1e-6 else 1e9, (top - S) / dz if dz > 1e-6 else 1e9); return (dx * k, S + dz * k)
    out = [edge(q) for q in inn]
    i = 0
    while i < len(out) - 1:  # 角を足す
        a, b = out[i], out[i + 1]
        if abs(abs(a[0]) - hw) < 1e-6 and abs(b[1] - top) < 1e-6 and abs(a[1] - top) > 1e-6 and abs(abs(b[0]) - hw) > 1e-6 or abs(a[1] - top) < 1e-6 and abs(abs(b[0]) - hw) < 1e-6 and abs(b[1] - top) > 1e-6 and abs(abs(a[0]) - hw) > 1e-6:
            out.insert(i + 1, (math.copysign(hw, a[0] + b[0]), top)); inn.insert(i + 1, inn[i + 1]); i += 1
        i += 1
    for (a, b), (c, d) in zip(zip(inn, inn[1:]), zip(out, out[1:])):
        # すき間の暗さを頂点に焼くので、大きな面のままだと影が放射状に伸びる。5段に分ける
        mix = lambda u, v, t: (u[0] + (v[0] - u[0]) * t, u[1] + (v[1] - u[1]) * t)
        for k in range(5):
            t0, t1 = (k / 5) ** 1.5, ((k + 1) / 5) ** 1.5; q = [mix(a, c, t0), mix(b, d, t0), mix(b, d, t1), mix(a, c, t1)]
            p.prism(q if a != b or k else [q[0], q[2], q[3]], -T, 0.0, "concrete", axis="y", bevel=0)
    # 型枠の目地
    for z in (1.5, 3.0, 4.5, 6.0):
        for s in (-1, 1):
            x0 = W + 0.75 if z < S + 1 else (math.sqrt(max(0, (W + 0.75) ** 2 - (z - S) ** 2)) if z < S + W + 0.7 else 0.0)
            if x0 < hw: p.box((s * (x0 + hw) / 2, 0.002, z), (hw - x0, 0.012, 0.025), "old", 0)
    # 迫石（せりいし）。1つずつ色と出っぱりを変える
    K = 23; r0, r1 = W - 0.02, W + 0.62
    for k in range(K):
        a, b = math.pi * k / K + 0.004, math.pi * (k + 1) / K - 0.004; e = 0.13 + rnd.uniform(-0.012, 0.012) + (0.07 if k == K // 2 else 0); R = r1 + (0.16 if k == K // 2 else 0)
        p.prism([(math.cos(a) * r0, S + math.sin(a) * r0), (math.cos(a) * R, S + math.sin(a) * R), (math.cos(b) * R, S + math.sin(b) * R), (math.cos(b) * r0, S + math.sin(b) * r0)], -0.3, e, rnd.choice(["stone", "stone", "ash", "old"]), axis="y", bevel=0.02, seg=1)
    for s in (-1, 1):
        z = -1.0
        while z < S - 0.05:
            h = min(0.52, S - z); w = 0.62 if int((z + 1) / 0.52) % 2 else 0.46
            p.box((s * (r0 + w / 2), -0.085 + rnd.uniform(-0.008, 0.008), z + h / 2), (w, 0.43, h - 0.012), rnd.choice(["stone", "ash", "old"]), 0.02, seg=1); z += 0.52
    # 笠石と柱
    p.box((0, -0.24, top + 0.14), (hw * 2 + 0.5, 1.0, 0.3), "ash", 0.03); p.box((0, -0.24, top + 0.4), (hw * 2 + 0.1, 0.8, 0.24), "ash", 0.03)
    for s in (-1, 1): p.box((s * (hw - 0.4), 0.05, (top - 1.2) / 2), (0.8, 0.34, top + 1.2), "ash", 0.03); p.box((s * (hw - 0.4), 0.05, top - 0.35), (0.96, 0.46, 0.22), "ash", 0.03)
    # 銘板
    p.box((0, 0.04, 6.82), (3.1, 0.1, 0.92), "ash", 0.02); p.box((0, 0.08, 6.82), (2.86, 0.05, 0.72), "bronze", 0.012); text(p, "里 道 隧 道", (0, 0.108, 6.82), 0.5, "yellow", wide=2.5)
    # 上の金網フェンス
    for k in range(9): x = -6.2 + k * 1.55; p.cyl((x, -0.3, top + 0.5), (x, -0.3, top + 1.65), 0.028, "galva", n=8)
    for z in (0.6, 1.62): p.cyl((-6.2, -0.3, top + z), (6.2, -0.3, top + z), 0.022, "galva", n=8)
    for k in range(62):
        x = -6.2 + k * 0.2
        for d in (-1, 1):
            a, b = x, x + d * 1.02
            if -6.21 <= b <= 6.21: p.cyl((a, -0.3, top + 0.6), (b, -0.3, top + 1.62), 0.005, "galva", n=3, caps=False)
    # 袖の擁壁：谷積みの間知ブロック。外へ開きながら下がる
    for s in (-1, 1):
        n = 11; L = 5.4; a0 = math.radians(28); size = 0.42
        def at(u, z, o=0.0): return Vector((s * (hw - 0.1 + u * math.cos(a0)) - s * math.sin(a0) * o * -1 * 0 , -0.1 + u * math.sin(a0) - (z * 0.18) * math.cos(a0) + o * math.cos(a0), z))
        hmax = lambda u: 6.6 - 3.9 * u / L
        q = [at(0, -1.2), at(L, -1.2), at(L, hmax(L)), at(0, hmax(0))]; back = [v + Vector((0, -0.7, 0)) for v in q]
        t = bmesh.new(); A = [t.verts.new(v) for v in q]; B = [t.verts.new(v) for v in back]
        t.faces.new(A); t.faces.new(B[::-1]); [t.faces.new((A[j], A[i], B[i], B[j])) for i, j in ((0, 1), (1, 2), (2, 3), (3, 0))]
        bmesh.ops.recalc_face_normals(t, faces=t.faces); p._take(t, "old")
        for i in range(-1, int(L / size * 1.5) + 2):
            for j in range(-3, 34):
                u, z = i * size * 0.72 * 2 + (j % 2) * size * 0.72, j * size * 0.72 * 0.5 * 1.38 - 0.4; r = size * 0.67
                if u < 0.32 or u > L - 0.3 or z + r > hmax(u) - 0.12 or z < -0.5: continue
                t = bmesh.new(); f = [at(u + dx * r, z + dz * r, 0.03) for dx, dz in ((1, 0), (0, 1), (-1, 0), (0, -1))]; c = at(u, z, 0.0); g = [c + (v - c) * 0.86 + (at(u, z, 0.1 + rnd.uniform(-0.012, 0.018)) - c) for v in f]
                F = [t.verts.new(v) for v in f]; G = [t.verts.new(v) for v in g]; t.faces.new(G); [t.faces.new((F[k], F[(k + 1) % 4], G[(k + 1) % 4], G[k])) for k in range(4)]
                bmesh.ops.recalc_face_normals(t, faces=t.faces)
                if sum((fc.normal.y for fc in t.faces)) < 0: bmesh.ops.reverse_faces(t, faces=t.faces)
                p._take(t, rnd.choice(["concrete", "ash", "ash", "old", "old", "moss"]))
        d = (at(L, hmax(L)) - at(0, hmax(0))); m = (at(L, hmax(L)) + at(0, hmax(0))) / 2 + Vector((0, -0.25, 0.08))
        t = bmesh.new(); bmesh.ops.create_cube(t, size=1); bmesh.ops.scale(t, vec=(d.length + 0.1, 0.75, 0.2), verts=t.verts)
        x = d.normalized(); y = Vector((0, 0, 1)).cross(x).normalized(); zz = x.cross(y); p._take(t, "ash", 0.02, mtx=Matrix.Translation(m) @ Matrix((x, y, zz)).transposed().to_4x4())
    # 高さ制限の標識と、両わきの反射板
    for s in (-1, 1):
        for k in range(4): p.box((s * (W + 0.3), 0.16, 0.45 + k * 0.42), (0.34, 0.012, 0.2), "stripe" if k % 2 else "ink", 0, (0, 0, 0))
    p.lathe([(0, 0.32), (0.02, 0.32)], (5.0, 0.02, 3.9), (0, 1, 0), "signred", 28); p.lathe([(0.02, 0.25), (0.026, 0.25)], (5.0, 0.02, 3.9), (0, 1, 0), "white", 28); text(p, "4.5m", (5.0, 0.05, 3.9), 0.2, "blue")

def road():
    p = new("tunnel_lamp")  # 天井の照明。z=0 が取り付け面で、下に吊る
    p.box((0, 0, -0.03), (0.16, 0.5, 0.06), "galva", 0.01); p.box((0, 0, -0.13), (0.3, 1.25, 0.15), "galva", 0.03); p.box((0, 0, -0.214), (0.24, 1.15, 0.02), "lamp", 0.006)
    for y in (-0.66, 0.66): p.box((0, y, -0.13), (0.26, 0.06, 0.13), "dark", 0.015)
    p.tube([(0.1, 0.62, -0.08), (0.16, 0.9, -0.03), (0.18, 1.6, -0.02)], 0.012, "dark", 6)
    for name in ("guardpost", "guardpost_eye"):
        p = new(name)  # 支柱。前（y の正）が道の側で、板の裏が y=0
        p.cyl((0, -0.12, -0.9), (0, -0.12, 0.84), 0.057, "white", n=14); p.lathe([(0, 0.058), (0.02, 0.05), (0.03, 0.02)], (0, -0.12, 0.84), (0, 0, 1), "white", 14)
        p.box((0, -0.03, 0.692), (0.09, 0.075, 0.2), "white", 0.008); p.cyl((0, 0.0, 0.692), (0, 0.034, 0.692), 0.017, "galva", n=6)
        if name.endswith("eye"): p.cyl((0, -0.12, 0.84), (0, -0.12, 1.08), 0.02, "white", n=8); p.lathe([(-0.02, 0.05), (0.02, 0.05)], (0, -0.12, 1.1), (0.15, 1, 0), "dark", 18); p.lathe([(0.02, 0.043), (0.024, 0.043)], (0, -0.12, 1.1), (0.15, 1, 0), "cone", 18)

# ---------------------------------------------------------------- 現場の小物
def frame_sign(p, w, h, z, board, legs=True):
    """単管の足が付いた看板の枠"""
    if legs:
        for s in (-1, 1): pipe(p, (s * (w / 2 - 0.1), -0.04, -0.3), (s * (w / 2 - 0.1), -0.04, z + h / 2 + 0.05)); pipe(p, (s * (w / 2 - 0.1), -0.04, z), (s * (w / 2 - 0.1), -0.95, 0.03)); p.box((s * (w / 2 - 0.1), -0.9, 0.1), (0.3, 0.5, 0.18), "bag", 0.08)
    p.box((0, 0, z), (w, 0.03, h), board, 0.01)

def signs():
    p = new("sign_work"); frame_sign(p, 1.1, 1.5, 1.05, "white")  # ご迷惑をおかけします
    p.box((0, 0.017, 1.6), (1.06, 0.006, 0.34), "yellow", 0); text(p, "ご迷惑をおかけします", (0, 0.022, 1.6), 0.15, "ink", wide=0.96)
    text(p, "山にトンネルを\nつくっています", (0, 0.018, 1.2), 0.125, "blue", wide=0.92); p.box((0, 0.017, 0.86), (0.98, 0.006, 0.24), "signred", 0); text(p, "全 面 通 行 止", (0, 0.022, 0.86), 0.16, "white", wide=0.86)
    text(p, "期間　貫通するまで\n時間　すきなだけ", (0, 0.018, 0.58), 0.08, "ink", wide=0.86); p.box((0, 0.017, 0.4), (0.98, 0.006, 0.012), "ink", 0); text(p, "峠の道 工事事務所", (0, 0.018, 0.345), 0.065, "ink")
    p = new("sign_stop"); frame_sign(p, 0.6, 1.4, 0.95, "white")
    p.lathe([(0, 0.24), (0.008, 0.24)], (0, 0.014, 1.36), (0, 1, 0), "signred", 28); p.lathe([(0.008, 0.18), (0.011, 0.18)], (0, 0.014, 1.36), (0, 1, 0), "white", 28); p.box((0, 0.027, 1.36), (0.33, 0.004, 0.055), "signred", 0, (0, 45, 0))
    text(p, "通行止", (0, 0.018, 0.98), 0.17, "signred", wide=0.5); text(p, "この先\n工事中", (0, 0.018, 0.62), 0.13, "ink")
    p = new("sign_arrow")  # 赤い矢印板
    pipe(p, (0, 0, 0), (0, 0, 1.2)); p.box((0, 0, 0.05), (0.4, 0.5, 0.1), "rubber", 0.03); p.box((0, 0.03, 0.8), (0.8, 0.014, 0.9), "white", 0.01)
    for k in range(2): p.prism([(-0.34 + k * 0.34, 0.45 + 0.35), (-0.14 + k * 0.34, 0.45 + 0.35 + 0.36), (0.06 + k * 0.34, 0.45 + 0.35 + 0.36), (-0.14 + k * 0.34, 0.8), (0.06 + k * 0.34, 0.8 - 0.36), (-0.14 + k * 0.34, 0.8 - 0.36)][:], 0.037, 0.042, "signred", axis="y", bevel=0)
    p = new("sign_permit"); frame_sign(p, 0.95, 0.75, 1.35, "white")  # 許可票のたぐい
    text(p, "工 事 の お 知 ら せ", (0, 0.018, 1.63), 0.085, "ink", wide=0.8)
    for k in range(5): p.box((0, 0.018, 1.54 - k * 0.11), (0.86, 0.004, 0.006), "ink", 0); 
    for k, s in enumerate(("工事名　峠の道 新設工事", "場　所　旧道 大岩の先", "内　容　掘削　盛土　舗装", "責任者　あなた")): text(p, s, (0, 0.018, 1.485 - k * 0.11), 0.062, "ink", wide=0.78)
    p.box((-0.27, 0.018, 1.54 - 0.22), (0.006, 0.004, 0.44), "ink", 0)
    p = new("fence_safety")  # 安全第一の金網フェンス 1.8x1.8
    for a, b in (((-0.88, 0, 0.12), (-0.88, 0, 1.8)), ((0.88, 0, 0.12), (0.88, 0, 1.8)), ((-0.88, 0, 1.78), (0.88, 0, 1.78)), ((-0.88, 0, 0.16), (0.88, 0, 0.16)), ((-0.88, 0, 1.2), (0.88, 0, 1.2))): p.cyl(a, b, 0.019, "signgreen", n=8)
    for k in range(34): p.cyl((-0.86 + k * 0.052, 0, 0.17), (-0.86 + k * 0.052, 0, 1.2), 0.0032, "signgreen", n=3, caps=False)
    for k in range(20): p.cyl((-0.87, 0, 0.2 + k * 0.05), (0.87, 0, 0.2 + k * 0.05), 0.0032, "signgreen", n=3, caps=False)
    p.box((0, 0, 1.49), (1.72, 0.012, 0.54), "white", 0.003); p.box((0, 0.008, 1.49), (0.3, 0.005, 0.1), "signgreen", 0); p.box((0, 0.008, 1.49), (0.1, 0.005, 0.3), "signgreen", 0); text(p, "安全", (0.5, 0.012, 1.49), 0.36, "signgreen"); text(p, "第一", (-0.5, 0.012, 1.49), 0.36, "signgreen")
    for s in (-0.88, 0.88): p.box((s, 0, 0.06), (0.16, 0.6, 0.12), "concrete", 0.03)
    p = new("barricade")  # A型バリケード
    for y in (-0.26, 0.26):
        k = 1 if y > 0 else -1
        for s in (-0.55, 0.55): p.cyl((s, y, 0), (s, y * 0.12, 0.82), 0.014, "yellow", n=8)
        for z in (0.62, 0.36):
            c = y * (1 - z / 0.82 * 0.88)
            for i in range(6): p.box((-0.5 + i * 0.2, c, z), (0.2, 0.012, 0.13), "yellow" if i % 2 else "ink", 0, (-k * 15.5, 0, 0))
    p.box((0, 0.27 * (1 - 0.62 / 0.82 * 0.88) + 0.012, 0.62), (0.44, 0.006, 0.1), "white", 0, (-15.5, 0, 0))
    p = new("animal")  # 単管バリケードの、たぬきの馬
    p.ball((0, 0, 0.33), 0.2, "animal", (1.05, 0.8, 1.3)); p.ball((0, 0.075, 0.31), 0.15, "belly", (1.0, 0.72, 1.25)); p.ball((0, 0.02, 0.72), 0.19, "animal", (1.12, 0.92, 0.92))
    for s in (-1, 1):
        p.ball((s * 0.13, -0.01, 0.87), 0.065, "animal", (1, 0.6, 1)); p.ball((s * 0.13, 0.02, 0.87), 0.038, "ink", (1, 0.6, 1)); p.ball((s * 0.085, 0.145, 0.735), 0.062, "bronze", (1.1, 0.5, 0.85)); p.ball((s * 0.08, 0.175, 0.745), 0.022, "white"); p.ball((s * 0.08, 0.193, 0.745), 0.012, "ink")
        p.ball((s * 0.12, 0.05, 0.07), 0.09, "bronze", (0.9, 1.4, 0.75)); p.ball((s * 0.21, 0.06, 0.42), 0.055, "bronze", (0.8, 0.9, 1.7))
    p.ball((0, 0.185, 0.67), 0.052, "belly", (1.1, 0.8, 0.8)); p.ball((0, 0.226, 0.69), 0.019, "ink"); p.ball((0, -0.17, 0.25), 0.1, "bronze", (0.8, 1.2, 1.5))
    p.box((0, 0, 0.012), (0.44, 0.5, 0.024), "dark", 0.01)
    for z in (0.56, 0.3): p.cyl((-0.06, -0.13, z), (0.06, -0.13, z), 0.04, "dark", n=10)
    p = new("barpipe")  # 馬に渡す単管。長さ 1.6m、x の向き
    for i in range(8): p.cyl((-0.8 + i * 0.2, -0.13, 0.56), (-0.6 + i * 0.2, -0.13, 0.56), 0.0243, "yellow" if i % 2 else "ink", n=10); p.cyl((-0.8 + i * 0.2, -0.13, 0.3), (-0.6 + i * 0.2, -0.13, 0.3), 0.0243, "yellow" if i % 2 else "ink", n=10)
    p = new("conebar")  # コーンバー 長さ 1.8m
    for i in range(9): p.cyl((-0.9 + i * 0.2, 0, 0.7), (-0.7 + i * 0.2, 0, 0.7), 0.017, "yellow" if i % 2 else "ink", n=8)
    for s in (-0.93, 0.93): p.tube([(s + 0.055 * math.cos(a), 0.055 * math.sin(a), 0.7) for a in [k * math.tau / 10 for k in range(11)]], 0.01, "ink", 5)

def buildings():
    p = new("office")  # プレハブの事務所 5.4 x 2.8
    p.box((0, 0, 0.12), (5.3, 2.7, 0.24), "dark", 0.02); p.box((0, 0, 1.55), (5.4, 2.8, 2.6), "panel", 0.02); p.box((0, 0.1, 2.93), (5.75, 3.35, 0.09), "blue", 0.02, (2.5, 0, 0)); 
    for k in range(29): p.box((-2.8 + k * 0.2, 0.1, 2.985), (0.035, 3.3, 0.03), "blue", 0.004, (2.5, 0, 0))
    for y in (-1.41, 1.41):
        for k in range(7): p.box((-2.68 + k * 0.893, y, 1.55), (0.05, 0.03, 2.56), "sash", 0.004)
        for z in (0.29, 2.8): p.box((0, y, z), (5.42, 0.04, 0.09), "sash", 0.006)
    p.box((1.35, 1.42, 1.25), (0.86, 0.03, 1.95), "sash", 0.01); p.box((1.35, 1.44, 1.55), (0.6, 0.012, 1.1), "window", 0); p.box((1.68, 1.46, 1.15), (0.035, 0.03, 0.16), "dark", 0.006); p.box((1.35, 1.72, 0.12), (1.0, 0.5, 0.2), "plate", 0.01)
    for x in (-1.75, -0.35):
        for y, k in ((1.42, 1), (-1.42, -1)): p.box((x, y, 1.75), (1.2, 0.05, 0.95), "sash", 0.01); [p.box((x + s * 0.29, y + k * 0.02, 1.75), (0.54, 0.02, 0.84), "window", 0) for s in (-1, 1)]
    p.box((-0.35, 1.5, 2.5), (2.6, 0.03, 0.34), "white", 0.01); text(p, "峠の道 工事事務所", (-0.35, 1.52, 2.5), 0.24, "ink", wide=2.3)
    p.box((-2.35, -1.62, 0.62), (0.8, 0.32, 0.6), "white", 0.03); p.lathe([(0, 0.21), (0.012, 0.21)], (-2.42, -1.79, 0.62), (0, -1, 0), "dark", 24); p.tube([(-2.0, -1.5, 0.75), (-1.95, -1.46, 1.2), (-1.95, -1.44, 2.3)], 0.02, "white", 6)
    p.box((2.45, 1.47, 1.3), (0.3, 0.12, 0.42), "signred", 0.02); text(p, "消火器", (2.45, 1.535, 1.42), 0.075, "white")
    p = new("toilet")  # 仮設トイレ
    p.box((0, 0, 0.1), (0.92, 1.1, 0.2), "dark", 0.02); p.box((0, 0, 1.25), (0.88, 1.05, 2.1), "aqua", 0.04); p.box((0, 0, 2.36), (0.94, 1.12, 0.1), "white", 0.04); p.box((0, 0.54, 1.22), (0.68, 0.02, 1.92), "white", 0.02); p.box((0.26, 0.565, 1.2), (0.04, 0.04, 0.14), "dark", 0.01)
    for k in range(6): p.box((0, 0.552, 0.45 + k * 0.045), (0.4, 0.008, 0.014), "aqua", 0)
    p.cyl((0.28, -0.4, 2.3), (0.28, -0.4, 2.95), 0.05, "dark", n=12); p.lathe([(0, 0.05), (0.03, 0.1), (0.1, 0.1), (0.14, 0.03)], (0.28, -0.4, 2.95), (0, 0, 1), "dark", 14); text(p, "仮設トイレ", (0, 0.556, 1.9), 0.11, "blue"); p.box((0, 0.7, 0.1), (0.7, 0.35, 0.14), "plate", 0.01)
    p = new("scaffold")  # くさび足場 1.8m x 3 スパン、3段。奥に青いシート
    for x in range(4):
        X = -2.7 + x * 1.8
        for y in (-0.45, 0.45):
            pipe(p, (X, y, 0.02), (X, y, 5.9)); p.box((X, y, 0.0), (0.15, 0.15, 0.02), "galva", 0.004); p.box((X, y, -0.03), (0.26, 0.5, 0.05), "wood", 0.008)
            for k in range(12): p.cyl((X, y, 0.3 + k * 0.475), (X, y, 0.34 + k * 0.475), 0.04, "galva", n=8)
        for z in (0.35, 1.9, 3.8, 5.7): pipe(p, (X, -0.45, z), (X, 0.45, z), r=0.02)
    for z in (0.35, 1.9, 2.35, 2.8, 3.8, 4.25, 4.7, 5.7):
        for y in ((-0.45, 0.45) if z in (0.35, 1.9, 3.8, 5.7) else (0.45,)): pipe(p, (-2.7, y, z), (2.7, y, z), r=0.02)
    for z in (1.93, 3.83):
        for x in range(3):
            for y in (-0.23, 0.23): p.box((-1.8 + x * 1.8, y, z), (1.74, 0.42, 0.04), "plate", 0.004)
        p.box((0, 0.46, z + 0.1), (5.4, 0.02, 0.18), "wood", 0.004)
    for a, b in (((-2.7, 0.48, 0.4), (-0.9, 0.48, 1.9)), ((-0.9, 0.48, 1.95), (0.9, 0.48, 3.75)), ((0.9, 0.48, 0.4), (2.7, 0.48, 1.9))): pipe(p, a, b, r=0.017)
    for s in (-0.18, 0.18): pipe(p, (1.0 + 0, s, 0.05), (2.3, s, 1.95), "galva", 0.02)
    for k in range(8): t = (k + 0.5) / 8; p.box((1.0 + 1.3 * t, 0, 0.05 + 1.9 * t), (0.2, 0.4, 0.025), "plate", 0.003)
    t = bmesh.new(); nx, nz = 36, 24; V = [[t.verts.new((-2.72 + 5.44 * i / nx, -0.5 - 0.05 * math.sin(i * 1.05 + j * 0.23) - 0.035 * math.sin(j * 0.9 + i * 0.4), 0.35 + 5.45 * j / nz)) for i in range(nx + 1)] for j in range(nz + 1)]
    for j in range(nz):
        for i in range(nx): t.faces.new((V[j][i], V[j][i + 1], V[j + 1][i + 1], V[j + 1][i]))
    g = bmesh.ops.duplicate(t, geom=t.faces[:]); bmesh.ops.reverse_faces(t, faces=[f for f in g["geom"] if isinstance(f, bmesh.types.BMFace)]); p._take(t, "sheet")

def stock():
    p = new("wall_panel")  # 白い仮囲い 3m 高さ
    for k in range(6): p.box((-1.25 + k * 0.5, 0, 1.55), (0.49, 0.05, 2.95), "panel", 0.012); p.box((-1.25 + k * 0.5, 0.03, 1.55), (0.2, 0.02, 2.93), "panel", 0.006)
    for z in (0.6, 1.6, 2.6): pipe(p, (-1.5, -0.07, z), (1.5, -0.07, z))
    for x in (-1.2, 1.2): pipe(p, (x, -0.11, 0), (x, -0.11, 2.9)); pipe(p, (x, -0.11, 1.9), (x, -1.3, 0.05)); pipe(p, (x, -0.11, 0.2), (x, -1.4, 0.2))
    p = new("gate")  # 伸縮門扉。x の向きに 4.2m
    n = 13; H = 1.5
    for k in range(n): x = -2.1 + 4.2 * k / (n - 1); p.cyl((x, 0, 0.12), (x, 0, H), 0.016, "white", n=8); p.cyl((x, 0, 0.0), (x, 0, 0.12), 0.03, "rubber", n=10) if k % 3 == 0 else None
    for k in range(n - 1):
        x0, x1 = -2.1 + 4.2 * k / (n - 1), -2.1 + 4.2 * (k + 1) / (n - 1)
        for z in (0.2, 0.62, 1.04): p.cyl((x0, 0.02, z), (x1, 0.02, z + 0.42), 0.009, "white", n=5); p.cyl((x1, -0.02, z), (x0, -0.02, z + 0.42), 0.009, "white", n=5)
    for s in (-2.2, 2.2): p.box((s, 0, 0.8), (0.12, 0.12, 1.6), "yellow", 0.01)
    p = new("plate_road"); p.box((0, 0, 0.011), (1.52, 6.0, 0.022), "plate", 0.004); [p.cyl((x, y, 0.0), (x, y, 0.0235), 0.04, "ink", n=12) for x in (-0.6, 0.6) for y in (-2.8, 2.8)]
    p = new("bags")  # 土のう
    rnd = random.Random(8)
    for r, z in ((5, 0.09), (4, 0.25), (3, 0.41)):
        for y in ((-0.2, 0.2) if r == 5 else (0,)):
            for i in range(r): p.ball(((i - (r - 1) / 2) * 0.5 + rnd.uniform(-0.03, 0.03), y + rnd.uniform(-0.03, 0.03), z), 0.27, "bag", (1.0, 0.72, 0.36), 14)
    p = new("bigbag")  # 大型土のう
    p.lathe([(0, 0.42), (0.06, 0.52), (0.3, 0.57), (0.7, 0.55), (0.95, 0.46), (1.02, 0.25), (1.04, 0.06)], (0, 0, 0), (0, 0, 1), "ink", 24); p.tube([(-0.2, 0, 1.0), (-0.12, 0, 1.25), (0.12, 0, 1.25), (0.2, 0, 1.0)], 0.02, "bag", 6); p.tube([(0, -0.2, 1.0), (0, -0.12, 1.2), (0, 0.12, 1.2), (0, 0.2, 1.0)], 0.02, "bag", 6)
    p = new("pipes")  # 束ねた単管
    for y in (-1.3, 1.3): p.box((0, y, 0.06), (1.0, 0.12, 0.12), "wood", 0.01)
    for r in range(6):
        for i in range(14 - r): p.cyl(((i - (13 - r) / 2) * 0.052, -2.0 + rnd.uniform(-0.05, 0.05), 0.145 + r * 0.045), ((i - (13 - r) / 2) * 0.052, 2.0 + rnd.uniform(-0.05, 0.05), 0.145 + r * 0.045), 0.0243, "galva", n=8)
    for y in (-0.9, 0.9): p.tube([(-0.39, y, 0.13), (-0.3, y, 0.42), (0.3, y, 0.42), (0.39, y, 0.13)], 0.008, "ink", 5)
    p = new("hbeams")  # H形鋼
    for y in (-1.6, 1.6): p.box((0.15, y, 0.06), (1.5, 0.14, 0.12), "wood", 0.01)
    for i, (x, z) in enumerate(((-0.35, 0.12), (0.0, 0.12), (0.35, 0.12), (0.7, 0.12), (-0.17, 0.42), (0.18, 0.42), (0.52, 0.42))):
        y = rnd.uniform(-0.1, 0.1); p.box((x, y, z + 0.012), (0.3, 5.0, 0.018), "rust", 0.003); p.box((x, y, z + 0.288), (0.3, 5.0, 0.018), "rust", 0.003); p.box((x, y, z + 0.15), (0.013, 5.0, 0.27), "rust", 0)
    p = new("generator")  # 発電機
    p.box((0, 0, 0.12), (1.5, 0.7, 0.14), "dark", 0.02); p.box((0, 0, 0.62), (1.45, 0.66, 0.86), "persimmon", 0.05); p.box((0, 0, 1.07), (1.4, 0.6, 0.05), "white", 0.02); p.cyl((0.5, 0, 1.05), (0.5, 0, 1.25), 0.04, "steel", n=10); [p.box((-0.3 + 0, 0.335, 0.4 + k * 0.07), (0.6, 0.012, 0.03), "dark", 0) for k in range(6)]; p.box((0.42, 0.335, 0.7), (0.4, 0.012, 0.4), "dark", 0.01); p.tube([(0.7, 0.2, 0.35), (1.1, 0.3, 0.04), (1.8, 0.1, 0.02), (2.6, 0.4, 0.02)], 0.018, "ink", 6)
    p = new("tank")  # 水のタンク
    p.lathe([(0, 0.5), (0.04, 0.55), (0.95, 0.55), (1.1, 0.42), (1.14, 0.2), (1.2, 0.2), (1.2, 0.02)], (0, 0, 0.12), (0, 0, 1), "yellow", 28); [p.lathe([(z, 0.556), (z + 0.05, 0.57), (z + 0.1, 0.556)], (0, 0, 0.12), (0, 0, 1), "yellow", 28) for z in (0.2, 0.45, 0.7)]; p.box((0, 0, 0.06), (1.1, 1.1, 0.12), "wood", 0.01)
    p = new("tools")  # 立てかけた道具
    p.box((0, -0.12, 0.55), (1.3, 0.04, 0.06), "wood", 0.006); [p.cyl((s, -0.12, 0), (s, -0.12, 0.6), 0.03, "wood", n=8) for s in (-0.6, 0.6)]
    for x in (-0.4, -0.15): p.cyl((x, 0.18, 0.28), (x, -0.13, 1.05), 0.016, "wood", n=8); p.box((x, 0.24, 0.13), (0.2, 0.02, 0.28), "steel", 0.03, (-22, 0, 0)); p.cyl((x - 0.06, -0.14, 1.07), (x + 0.06, -0.14, 1.07), 0.014, "wood", n=8)
    p.cyl((0.15, 0.2, 0.04), (0.15, -0.13, 0.95), 0.018, "wood", n=8); p.tube([(-0.12, 0.22, 0.02), (0.15, 0.2, 0.07), (0.42, 0.22, 0.02)], 0.018, "steel", 6)
    p.lathe([(0, 0.13), (0.02, 0.14), (0.1, 0.13), (0.15, 0.08), (0.165, 0.02)], (0.45, -0.12, 0.58), (0, 0.15, 1), "yellow", 20)
    p = new("bucket_lamp"); p.cyl((0, 0, 0), (0, 0, 0.12), 0.05, "ink", n=12); p.lathe([(0, 0.05), (0.1, 0.045), (0.14, 0.02)], (0, 0, 0.12), (0, 0, 1), "red", 14)

portal(); road(); signs(); buildings(); stock(); flush("site")
finish(None)
