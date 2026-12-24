"""工事現場の小物と、開通した道に付くもの（坑門、照明、支柱）。site.glb になる。
どれも日本の現場でよく見る形を、実物の写真で確かめながら作った創作で、実在の会社名や製品は写していない。前は y（ゲームでは -z）。"""
src = open(__file__.replace("site.py", "props.py"), encoding="utf8").read()
exec(compile(src[:src.index("# ---------------------------------------------------------------- 屋根")].replace('"props.py", "kit.py"', '"site.py", "kit.py"'), "props.py", "exec"))
for n, c, r, m in [("sheet", "#2A5FA8", 0.55, 0), ("panel", "#E4E6E3", 0.4, 0.1), ("moss", "#5E6A4C", 0.95, 0), ("old", "#8F8B80", 0.95, 0), ("ash", "#9B978C", 0.93, 0), ("plate", "#5D5650", 0.55, 0.6), ("rust", "#7A4A30", 0.8, 0.3), ("ink", "#17181A", 0.6, 0), ("notice", "#005EB0", 0.45, 0), ("white", "#F0F0F2", 0.42, 0), ("navy", "#1E2A78", 0.45, 0.1), ("safety", "#F58A14", 0.45, 0), ("platered", "#CC2A20", 0.45, 0), ("plagreen", "#1E8A3A", 0.5, 0), ("pinegreen", "#0D4A1E", 0.7, 0), ("signred", "#C02418", 0.45, 0), ("signgreen", "#1E7A46", 0.45, 0), ("yellow", "#EDB91C", 0.45, 0),
                   ("bag", "#C9C6B4", 0.95, 0), ("animal", "#B98A4E", 0.5, 0), ("belly", "#EFE4C8", 0.5, 0), ("blue", "#2C6FB5", 0.45, 0), ("aqua", "#7FB5B0", 0.4, 0), ("bronze", "#3A3328", 0.4, 0.5), ("wood", "#B08A5C", 0.85, 0), ("patina", "#8C7A4A", 0.55, 0.5), ("signblue", "#1F4E8C", 0.4, 0)]: mat(n, c, r, m)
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

def pipe(p, a, b, m="galva", r=0.0243): p.cyl(a, b, r, m, n=14)
def clamp(p, at, d=(1, 0, 0)):
    """単管どうしを締める金具"""
    a, d = Vector(at), Vector(d).normalized(); x = d.orthogonal().normalized(); f = p.f; f.lathe([(-0.022, 0.026), (-0.022, 0.032), (0.022, 0.032), (0.022, 0.026)], a, d, "galva", 14); f.box(a + x * 0.034, (0.05, 0.05, 0.05), "galva", 0.008); f.cyl(a + x * 0.04, a + x * 0.085, 0.006, "steel", n=8); f.cyl(a + x * 0.068, a + x * 0.082, 0.013, "steel", n=6)
def sack(p, c, r, s, m="bag", rnd=random.Random(4)):
    """砂を詰めた袋。だれた形、しわ、縛り口。"""
    from mathutils import noise as N
    t = bmesh.new(); bmesh.ops.create_uvsphere(t, u_segments=26, v_segments=16, radius=r); o = Vector((rnd.random() * 9, rnd.random() * 9, 0)); spin = Matrix.Rotation(rnd.uniform(-0.25, 0.25), 3, "Z")
    for v in t.verts:
        d = v.co.normalized(); q = Vector((math.copysign(abs(d.x) ** 0.6, d.x), math.copysign(abs(d.y) ** 0.65, d.y), math.copysign(abs(d.z) ** 0.8, d.z))) * r * 0.86; k = 1 + 0.07 * N.noise(d * 2.2 + o) + 0.025 * N.noise(Vector((d.x * 3, d.y * 14, d.z * 14)) + o); v.co = spin @ Vector((q.x * s[0], q.y * s[1], q.z * s[2])) * k
        v.co.z = max(v.co.z, -r * s[2] * 0.62)
    p._take(t, m, mtx=Matrix.Translation(c)); e = Vector(c) + spin @ Vector((r * s[0] * 0.8, 0, r * s[2] * 0.25)); p.f.lathe([(-0.02, 0.05), (0.03, 0.022), (0.04, 0.022), (0.075, 0.045), (0.085, 0.02)], e, spin @ Vector((1, 0, 0.25)), m, 12); p.f.lathe([(0.026, 0.024), (0.034, 0.03), (0.042, 0.024)], e, spin @ Vector((1, 0, 0.25)), "ink", 10)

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
    # 型枠の目地（横と縦）と、型枠を締めた穴の跡
    def rim(z): return W + 0.72 if z < S else (math.sqrt(max(0, (W + 0.72) ** 2 - (z - S) ** 2)) if z < S + W + 0.72 else 0.0)
    for z in (0.6, 1.5, 2.4, 3.3, 4.2, 5.1, 6.0, 6.9):
        for s in (-1, 1):
            x0 = rim(z)
            if x0 < hw - 0.85: p.box((s * (x0 + hw - 0.8) / 2, 0.0005, z + rnd.uniform(-0.004, 0.004)), (hw - 0.8 - x0, 0.006 + rnd.uniform(0, 0.006), 0.014), "old", 0)
    P = []
    for s in (-1, 1):
        for k in range(7):
            x = 0.45 + k * 0.9; z0 = next((z for z in [-0.4 + 0.02 * i for i in range(410)] if rim(z) < x), None)
            if z0 is not None and x < hw - 0.8: p.box((s * x, 0.0005, (z0 + top) / 2), (0.012, 0.008, top - z0), "old", 0)
            for z in [0.15 + 0.45 * i for i in range(17)]:
                for q in (x - 0.22, x + 0.22):
                    if rim(z) + 0.08 < q < hw - 0.86 and z < top - 0.3: P.append(Matrix.Translation((s * q, 0.001, z)) @ Matrix.Rotation(-math.pi / 2, 4, "X"))
    p.f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=True, segments=12, radius1=0.016, radius2=0.016, depth=0.004), P, "ink")
    # 欠けた角の、骨材がのぞく補修の跡
    for k in range(9): x, z = rnd.uniform(4.3, 5.5) * rnd.choice((-1, 1)), rnd.uniform(0.3, 6.6); p.box((x, 0.002, z), (rnd.uniform(0.12, 0.45), 0.02 + 0.002 * k, rnd.uniform(0.08, 0.3)), "ash", 0.003, (0, rnd.uniform(-6, 6), 0))
    # 迫石（せりいし）。1つずつ色と出っぱりを変える
    K = 23; r0, r1 = W - 0.02, W + 0.62
    for k in range(K):
        a, b = math.pi * k / K + 0.004, math.pi * (k + 1) / K - 0.004; e = 0.13 + rnd.uniform(-0.012, 0.012) + (0.07 if k == K // 2 else 0); R = r1 + (0.16 if k == K // 2 else 0)
        p.prism([(math.cos(a) * r0, S + math.sin(a) * r0), (math.cos(a) * R, S + math.sin(a) * R), (math.cos(b) * R, S + math.sin(b) * R), (math.cos(b) * r0, S + math.sin(b) * r0)], -0.3, e, rnd.choice(["stone", "stone", "ash", "old"]), axis="y", bevel=0.02, seg=1)
    for s in (-1, 1):
        z = -1.0
        while z < S - 0.05:
            h = min(0.52, S - z); w = 0.62 if int((z + 1) / 0.52) % 2 else 0.46
            p.box((s * (r0 + w / 2 + rnd.uniform(-0.006, 0.006)), -0.085 + rnd.uniform(-0.008, 0.008), z + h / 2), (w, 0.43, h - 0.012), rnd.choice(["stone", "ash", "old"]), 0.02, seg=1); z += 0.52
    # 笠石と柱：長い石は、つなぎ目で切れている。下に水切りの溝
    for z, w, d, h, n in ((top + 0.14, hw * 2 + 0.5, 1.0, 0.3, 9), (top + 0.4, hw * 2 + 0.1, 0.8, 0.24, 8)):
        for k in range(n): p.box((-w / 2 + w * (k + 0.5) / n, -0.24 + rnd.uniform(-0.006, 0.006), z + rnd.uniform(-0.004, 0.004)), (w / n - 0.012, d, h), rnd.choice(["ash", "ash", "old"]), 0.025, (0, 0, rnd.uniform(-0.15, 0.15)))
    p.box((0, 0.2, top - 0.015), (hw * 2 + 0.3, 0.05, 0.02), "ink", 0)
    for s in (-1, 1):
        z = -1.2; k = 0
        while z < top - 0.5: h = 0.62; p.box((s * (hw - 0.4), 0.05 + rnd.uniform(-0.007, 0.007), z + h / 2), (0.8 if k % 2 else 0.74, 0.34, h - 0.012), rnd.choice(["ash", "stone", "old"]), 0.02); z += h; k += 1
        p.box((s * (hw - 0.4), 0.05, top - 0.35), (0.96, 0.46, 0.2), "ash", 0.03); p.box((s * (hw - 0.4), 0.05, top - 0.5), (0.88, 0.4, 0.08), "ash", 0.02)
    # 扁額：石の枠に、鋳物の板。文字は緑青のういた鈍い金色、下に竣工の年
    p.box((0, 0.04, 6.82), (3.1, 0.12, 0.96), "ash", 0.03); p.box((0, 0.095, 6.82), (2.9, 0.04, 0.76), "bronze", 0.012)
    for a, b, w, h in ((0, 0.35, 2.86, 0.03), (0, -0.35, 2.86, 0.03), (1.42, 0, 0.03, 0.73), (-1.42, 0, 0.03, 0.73)): p.box((a, 0.12, 6.82 + b), (w, 0.02, h), "patina", 0.006)
    text(p, "里 道 隧 道", (0, 0.122, 6.86), 0.46, "patina", depth=0.01, wide=2.45); text(p, "令和八年十月竣功", (0.0, 0.118, 6.55), 0.1, "patina"); p.bolts([(a * 1.36, 0.115, 6.82 + b * 0.29) for a in (-1, 1) for b in (-1, 1)], (0, 1, 0), 0.022, "patina")
    # 笠石の上の転落防止の柵：座金つきの柱、上下の横棒、細い縦棒
    for k in range(9): x = -6.2 + k * 1.55; p.box((x, -0.3, top + 0.525), (0.16, 0.16, 0.012), "galva", 0.002); p.bolts([(x + a * 0.055, -0.3 + b * 0.055, top + 0.531) for a in (-1, 1) for b in (-1, 1)], (0, 0, 1), 0.01, "steel"); p.box((x, -0.3, top + 1.08), (0.055, 0.055, 1.12), "galva", 0.004); p.f.prism([(-0.3 - 0.16, top + 0.53), (-0.3 - 0.028, top + 0.53), (-0.3 - 0.028, top + 0.75)], x - 0.004, x + 0.004, "galva", bevel=0)
    p.cyl((-6.25, -0.3, top + 1.66), (6.25, -0.3, top + 1.66), 0.03, "galva", n=14)
    for z in (0.66, 1.52): p.box((0, -0.3, top + z), (12.4, 0.03, 0.04), "galva", 0.004)
    p.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=False, segments=6, radius1=0.0085, radius2=0.0085, depth=0.86), [Matrix.Translation((-6.13 + k * 0.1255, -0.3, top + 1.09)) for k in range(98) if k % 12 > 0], "galva")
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
                # 1つの石：角を落とし、面を少し割れたように凸凹にする。目地は深い影になる
                from mathutils import noise as N
                M = 5; o = Vector((i * 3.7, j * 5.1, s)); lift = rnd.uniform(-0.02, 0.022); tl = (rnd.uniform(-0.05, 0.05), rnd.uniform(-0.05, 0.05)); jx, jz = rnd.uniform(-0.012, 0.012), rnd.uniform(-0.012, 0.012); t = bmesh.new(); g = {}
                for q0 in range(M + 1):
                    for q1 in range(M + 1):
                        a, b = q0 / M * 2 - 1, q1 / M * 2 - 1; dx, dz = (a + b) / 2, (b - a) / 2; e = max(abs(a), abs(b)); k = r * (0.93 if e < 0.99 else 0.95 + 0.03 * N.noise(Vector((dx, dz, 0)) * 3 + o)); h = 0.02 if e > 0.99 else 0.085 + lift + tl[0] * dx + tl[1] * dz + 0.03 * N.noise(Vector((dx, dz, 0)) * 2.3 + o) + 0.014 * N.noise(Vector((dx, dz, 0)) * 6 + o); c = at(u + jx, z + jz, 0.0); v = at(u + dx * k, z + dz * k, 0.0); g[q0, q1] = t.verts.new(v + (at(u, z, h) - at(u, z, 0)))
                for q0 in range(M):
                    for q1 in range(M): t.faces.new((g[q0, q1], g[q0 + 1, q1], g[q0 + 1, q1 + 1], g[q0, q1 + 1]))
                t.normal_update()
                if sum(fc.normal.y for fc in t.faces) < 0: bmesh.ops.reverse_faces(t, faces=t.faces)
                p._take(t, rnd.choice(["stone", "stone", "ash", "moss"]))
        # 水抜き穴。まわりは石の間から管がのぞく
        for i in range(3):
            for j in range(3):
                u, z = 1.0 + i * 1.5 + (j % 2) * 0.6, 0.55 + j * 1.35
                if u < L - 0.4 and z < hmax(u) - 0.5: a = at(u, z, -0.1); b = at(u, z, 0.16); p.lathe([(0, 0.038), (0.24, 0.038), (0.24, 0.03), (0.12, 0.03), (0.12, 0.002)], a, b - a, "dark", 16)
        d = (at(L, hmax(L)) - at(0, hmax(0))); m = (at(L, hmax(L)) + at(0, hmax(0))) / 2 + Vector((0, -0.25, 0.08))
        t = bmesh.new(); bmesh.ops.create_cube(t, size=1); bmesh.ops.scale(t, vec=(d.length + 0.1, 0.75, 0.2), verts=t.verts)
        x = d.normalized(); y = Vector((0, 0, 1)).cross(x).normalized(); zz = x.cross(y); p._take(t, "ash", 0.02, mtx=Matrix.Translation(m) @ Matrix((x, y, zz)).transposed().to_4x4())
    # 両わきの縞の反射板と、高さ制限の標識、非常用の箱
    for s in (-1, 1):
        E = Face((s * (W + 0.3), 0.158, 1.0), (-1, 0, 0), (0, 0, 1)); fbox(p, E, 0, 0, 0, (0.34, 1.7, 0.012), "stripe", 0.003)
        for k in range(6):
            t = bmesh.new(); v = [(-0.165, -0.8 + k * 0.29), (0.165, -0.8 + k * 0.29 + s * -0.0 + 0.12), (0.165, -0.8 + k * 0.29 + 0.255), (-0.165, -0.8 + k * 0.29 + 0.135)]; v = [(-a * s, b) for a, b in v]; v = v if s < 0 else v[::-1]; t.faces.new([t.verts.new((a, min(b, 0.83), 0)) for a, b in v]); p._take(t, "ink", mtx=E.m(0, 0, 0.0068))
        p.bolts([E.at(a * 0.13, b * 0.8, 0.007) for a in (-1, 1) for b in (-1, 0, 1)], E.n, 0.009, "steel")
    c = Vector((5.0, 0.1, 3.9)); D = Vector((0, 1, 0)); p.lathe([(-0.004, 0.33), (-0.004, 0.338), (0.012, 0.338), (0.012, 0.33)], c, D, "galva", 44); p.lathe([(0, 0.33), (0.012, 0.33)], c, D, "white", 44); p.lathe([(0.012, 0.322), (0.0135, 0.322)], c, D, "signred", 44); p.lathe([(0.0135, 0.252), (0.0145, 0.252)], c, D, "white", 44); text(p, "4.5m", c + Vector((0, 0.0155, 0)), 0.19, "blue")
    for k in (-1, 1): p.prism([(5.0 - 0.045, 3.9 + k * 0.3), (5.0 + 0.045, 3.9 + k * 0.3), (5.0, 3.9 + k * 0.14)], 0.115, 0.1158, "blue", axis="y", bevel=0)
    for z in (3.72, 4.08): p.box((5.0, 0.07, z), (0.44, 0.045, 0.035), "galva", 0.004); p.bolts([(5.0 + q * 0.17, 0.1135, z) for q in (-1, 1)], (0, 1, 0), 0.01, "steel"); [p.f.box((5.0 + q * 0.19, 0.03, z), (0.04, 0.07, 0.08), "galva", 0.004) for q in (-1, 1)]
    p.box((-5.0, 0.08, 1.5), (0.42, 0.16, 0.6), "signred", 0.016); fbox(p, front(0.161, 1, -5.0, 1.5), 0, 0, 0.004, (0.37, 0.55, 0.008), "signred", 0.004); text(p, "消火器", (-5.0, 0.171, 1.66), 0.095, "white"); p.f.box((-4.87, 0.172, 1.45), (0.02, 0.02, 0.1), "steel", 0.004); fbox(p, front(0.02, 1, -5.0, 2.2), 0, 0, 0, (0.5, 0.24, 0.02), "signgreen", 0.006); text(p, "非常電話 400m", (-5.0, 0.034, 2.2), 0.075, "white", wide=0.44)
    # 坑口わきの電線管と箱
    p.tube([(-5.75, 0.24, -0.4), (-5.75, 0.24, 5.4), (-5.6, 0.2, 5.7), (-4.7, 0.05, 5.85)], 0.026, "galva", 10); p.box((-5.75, 0.27, 2.6), (0.22, 0.12, 0.3), "galva", 0.01); [p.f.box((-5.75, 0.24, z), (0.1, 0.03, 0.03), "galva", 0.004) for z in (0.6, 1.7, 3.6, 4.7)]

def road():
    p = new("tunnel_lamp")  # 天井の照明。z=0 が取り付け面で、下に吊る
    p.box((0, 0, -0.012), (0.16, 0.5, 0.024), "galva", 0.004); [p.box((0, y, -0.045), (0.05, 0.04, 0.08), "galva", 0.006) for y in (-0.2, 0.2)]; p.prism([(-0.15, -0.09), (-0.11, -0.075), (0.11, -0.075), (0.15, -0.09), (0.16, -0.175), (0.15, -0.205), (-0.15, -0.205), (-0.16, -0.175)], -0.62, 0.62, "galva", axis="y", bevel=0.008); p.box((0, 0, -0.208), (0.27, 1.19, 0.012), "dark", 0.004); p.box((0, 0, -0.214), (0.235, 1.14, 0.012), "lamp", 0.005)
    for y in (-0.63, 0.63): p.box((0, y, -0.14), (0.3, 0.025, 0.115), "dark", 0.01)
    for s in (-1, 1): [p.f.box((s * 0.155, y, -0.19), (0.02, 0.06, 0.05), "steel", 0.004) for y in (-0.4, 0.0, 0.4)]
    p.bolts([(a * 0.055, b * 0.21, -0.025) for a in (-1, 1) for b in (-1, 1)], (0, 0, -1), 0.011, "steel"); p.tube([(0.1, 0.62, -0.1), (0.14, 0.72, -0.06), (0.17, 0.9, -0.03), (0.18, 1.6, -0.02)], 0.012, "dark", 8); p.box((0.18, 1.62, -0.025), (0.12, 0.12, 0.05), "dark", 0.01)
    for name in ("guardpost", "guardpost_eye"):
        p = new(name)  # 支柱。前（y の正）が道の側で、板の裏が y=0
        # 支柱、頭のふた、コの字の受け金具、通しボルト、根元のモルタル
        p.cyl((0, -0.12, -0.9), (0, -0.12, 0.84), 0.057, "white", n=22); p.lathe([(0, 0.06), (0.012, 0.06), (0.026, 0.045), (0.032, 0.006)], (0, -0.12, 0.84), (0, 0, 1), "white", 22); p.lathe([(0.0, 0.05), (0.004, 0.0605), (0.012, 0.0605), (0.016, 0.05)], (0, -0.12, 0.8), (0, 0, 1), "white", 22)
        p.box((0, -0.004, 0.692), (0.075, 0.007, 0.3), "white", 0.002); [p.box((q * 0.034, -0.035, 0.692), (0.006, 0.07, 0.1), "white", 0.002) for q in (-1, 1)]; p.box((0, -0.062, 0.692), (0.07, 0.006, 0.1), "white", 0.002)
        p.cyl((0, 0.0, 0.692), (0, 0.03, 0.692), 0.012, "galva", n=8); p.bolts([(0, 0.016, 0.692)], (0, 1, 0), 0.0165, "galva"); p.bolts([(0, -0.178, 0.692)], (0, -1, 0), 0.0135, "galva"); p.bolts([(0, 0.006, 0.692 + q * 0.12) for q in (-1, 1)], (0, 1, 0), 0.0105, "galva"); p.lathe([(-0.05, 0.11), (0.012, 0.1), (0.022, 0.06)], (0, -0.12, 0.0), (0, 0, 1), "concrete", 18)
        if name.endswith("eye"):
            p.cyl((0, -0.12, 0.86), (0, -0.12, 1.08), 0.02, "white", n=12); d = Vector((0.15, 1, 0)).normalized(); c = Vector((0, -0.12, 1.12)); p.lathe([(-0.022, 0.048), (-0.018, 0.056), (0.014, 0.056), (0.018, 0.05), (0.012, 0.046)], c, d, "dark", 26); p.lathe([(0.012, 0.046), (0.016, 0.044), (0.018, 0.002)], c, d, "cone", 24)
            x = d.cross(Vector((0, 0, 1))); F = Face(c + d * 0.018, x, (0, 0, 1)); F = F if F.n.dot(d) > 0 else Face(F.o, -x, (0, 0, 1)); p.f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=True, segments=6, radius1=0.0045, radius2=0.001, depth=0.003), [F.m(i * 0.0095 + (j % 2) * 0.00475, j * 0.0083, 0.001) for i in range(-5, 6) for j in range(-5, 6) if math.hypot(i * 0.0095 + (j % 2) * 0.00475, j * 0.0083) < 0.04], "cone")

# ---------------------------------------------------------------- 現場の小物
def frame_sign(p, w, h, z, board, legs=True):
    """単管の足が付いた看板の枠"""
    if legs:
        for s in (-1, 1):
            x = s * (w / 2 - 0.1); T = z + h / 2 + 0.05; pipe(p, (x, -0.045, -0.3), (x, -0.045, T)); p.f.lathe([(0, 0.026), (0.012, 0.026), (0.016, 0.01)], (x, -0.045, T), (0, 0, 1), "yellow", 12); pipe(p, (x, -0.075, z), (x, -0.95, 0.03)); clamp(p, (x, -0.05, z), (0, 0, 1)); sack(p, (x, -0.86, 0.12), 0.24, (1.0, 0.75, 0.42)); sack(p, (x + 0.02, -0.82, 0.27), 0.2, (1.0, 0.75, 0.4))
            [p.f.tube([(x - 0.03, -0.012, q), (x - 0.02, -0.075, q + 0.004), (x + 0.02, -0.075, q - 0.004), (x + 0.03, -0.012, q)], 0.004, "steel", 5) for q in (z - h * 0.36, z - h * 0.34, z + h * 0.36, z + h * 0.38)]
        pipe(p, (-w / 2 + 0.02, -0.09, z - h * 0.2), (w / 2 - 0.02, -0.09, z - h * 0.2), r=0.02)
    # 板：鉄の枠に、角の丸い板。裏に補強の桟
    p.box((0, 0, z), (w, 0.02, h), board, 0.006)
    for a, b, c in ((w, 0.03, 1), (0.03, h, 0)):
        for s in (-1, 1): p.box((0, 0.0, z + s * (h / 2 - 0.012)) if c else (s * (w / 2 - 0.012), 0.0, z), (a, 0.034, b), "sash", 0.004)
    p.box((0, -0.018, z), (w - 0.04, 0.02, 0.035), "sash", 0.003); p.bolts([(a * (w / 2 - 0.05), 0.011, z + b * (h / 2 - 0.05)) for a in (-1, 1) for b in (-1, 1)], (0, 1, 0), 0.007, "steel")

def notice():
    """お知らせの看板。よくある 1100×1400mm の、白地に青の工事看板。寸法は、手本の絵（600×600）の座標でそのまま書く。"""
    p = new("sign_work"); W, H, Z = 1.1, 1.4, 1.02; k = W / 366
    F = front(0.011, 1, 0, Z); X = lambda x: (x - 300) * k; Y = lambda y: (274.5 - y) * k
    def rect(x0, y0, x1, y1, m, c): fbox(p, F, X((x0 + x1) / 2), Y((y0 + y1) / 2), c, ((x1 - x0) * k, (y1 - y0) * k, 0.0012), m, 0)
    def frame(x0, y0, x1, y1, t, m, c): rect(x0, y0, x1, y0 + t, m, c); rect(x0, y1 - t, x1, y1, m, c); rect(x0, y0 + t, x0 + t, y1 - t, m, c); rect(x1 - t, y0 + t, x1, y1 - t, m, c)
    def put(s, x0, x1, y, m, h=None, c=0.0018, fat=0.022):
        """x0 から x1 までに、ちょうど収まる大きさで文字を置く。y は字の中心、h は字の高さ（なければ縦横の比を保つ）。"""
        u = bpy.data.curves.new("t", "FONT"); u.body = s; u.font = FONT; u.size = 1; u.resolution_u = 3; u.offset = fat
        o = bpy.data.objects.new("t", u); bpy.context.scene.collection.objects.link(o); bpy.context.view_layer.update()
        t = bmesh.new(); t.from_mesh(o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()); o.to_mesh_clear(); bpy.data.objects.remove(o); bpy.data.curves.remove(u)
        a, b = ([g(v.co[i] for v in t.verts) for g in (min, max)] for i in (0, 1)); sx = (x1 - x0) * k / (a[1] - a[0]); sy = h * k / (b[1] - b[0]) if h else sx
        for v in t.verts: v.co = Vector(((v.co.x - sum(a) / 2) * sx, (v.co.y - sum(b) / 2) * sy, 0))
        p.f._take(t, m, mtx=F.m(X((x0 + x1) / 2), Y(y), c))
    # 板と、白く塗った角の枠、ふちの黒い線
    p.box((0, 0, Z), (W - 0.01, 0.02, H - 0.01), "white", 0)
    for s in (-1, 1): p.box((0, 0, Z + s * (H / 2 - 0.0095)), (W, 0.03, 0.019), "white", 0.002); p.box((s * (W / 2 - 0.0095), 0, Z), (0.019, 0.03, H - 0.038), "white", 0.002)
    frame(124, 48, 476, 501, 4, "ink", 0.0006)
    rect(128, 52, 472, 90, "notice", 0.0006); put("ご迷惑をおかけします", 139, 461, 71, "white", 29, fat=0.014)
    put("山にトンネルを", 141, 459, 135, "notice", 44); put("つくっています", 141, 459, 195, "notice", 44)
    frame(137, 235, 463, 331, 3, "notice", 0.0006)
    for s, a, b, h in (("令和", 152, 195, 24), ("9", 214, 227, 21), ("年", 245, 267, 24), ("3", 284, 297, 21), ("月", 314, 333, 24), ("31", 345, 371, 21), ("日まで", 383, 443, 24)): put(s, a, b, 267, "notice", h, fat=0.01)
    for s, a, b, h in (("時間帯", 152, 222, 24), ("8", 243, 256, 21), (":", 269, 274, 17), ("30", 285, 312, 21), ("〜", 323, 345, 8), ("17", 361, 386, 21), (":", 394, 399, 17), ("00", 409, 437, 21)): put(s, a, b, 303, "notice", h, fat=0.01)
    r = 18; pill = [(X(445) + r * k * math.sin(q), Y(360) + r * k * math.cos(q)) for q in [math.pi * i / 12 for i in range(13)]]; pill += [(X(155) - x + X(445), 2 * Y(360) - y) for x, y in pill]
    t = bmesh.new(); t.faces.new([t.verts.new((x, y, 0)) for x, y in pill[::-1]]); p.f._take(t, "notice", mtx=F.m(0, 0, 0.0012)); put("全 面 通 行 止", 190, 410, 360, "white", 25, fat=0.01)
    put("発注者", 137, 187, 399, "ink", 15, fat=0.008); put("奥の集落", 214, 312, 418, "ink", fat=0.008)
    put("施工者", 137, 187, 463, "ink", 15, fat=0.008); put("峠の道 工事事務所", 214, 446, 474, "ink", fat=0.008)
    # 脚：板の両わきの下に出る平たい鋼。後ろへ開く脚と、つなぎの鎖
    for s in (-1, 1):
        x = s * (W / 2 - 0.016); p.box((x, -0.022, (Z + H / 2 - 0.05) / 2 - 0.1), (0.03, 0.012, Z + H / 2 - 0.05 + 0.2), "galva", 0.002)
        p.f.tube([(x, -0.045, Z + 0.42), (x, -0.5, -0.02)], 0.012, "galva", 8); p.cyl((x - 0.012 * s, -0.036, Z + 0.42), (x + 0.012 * s, -0.036, Z + 0.42), 0.02, "galva", n=12)
        p.f.tube([(x, -0.026, 0.5), (x, -0.12, 0.45), (x, -0.23, 0.45), (x, -0.338, 0.5)], 0.003, "steel", 5)
    for z in (Z + 0.42, Z - 0.42): p.box((0, -0.02, z), (W - 0.04, 0.02, 0.03), "galva", 0.002)
    p.f.tube([(-W / 2 + 0.016, -0.42, 0.13), (W / 2 - 0.016, -0.42, 0.13)], 0.01, "galva", 8)

def signs():
    notice()
    p = new("sign_stop"); frame_sign(p, 0.6, 1.4, 0.95, "white")
    p.lathe([(0, 0.24), (0.008, 0.24)], (0, 0.014, 1.36), (0, 1, 0), "signred", 28); p.lathe([(0.008, 0.18), (0.011, 0.18)], (0, 0.014, 1.36), (0, 1, 0), "white", 28); p.box((0, 0.027, 1.36), (0.33, 0.004, 0.055), "signred", 0, (0, 45, 0))
    text(p, "通行止", (0, 0.018, 0.98), 0.17, "signred", wide=0.5); text(p, "この先\n工事中", (0, 0.018, 0.62), 0.13, "ink")
    p = new("sign_arrow")  # 赤い矢印板
    pipe(p, (0, 0, 0), (0, 0, 1.24)); p.prism([(-0.28, 0), (0.28, 0), (0.24, 0.1), (0.08, 0.13), (-0.08, 0.13), (-0.24, 0.1)], -0.2, 0.2, "rubber", bevel=0.016, seg=3); p.f.lathe([(0, 0.032), (0.05, 0.03), (0.054, 0.025)], (0, 0, 0.125), (0, 0, 1), "galva", 16); [p.box((0, 0.014, z), (0.7, 0.02, 0.04), "sash", 0.004) for z in (0.52, 1.08)]; [clamp(p, (0, 0, z), (0, 0, 1)) for z in (0.52, 1.08)]; p.bolts([(a * 0.3, 0.037, z) for a in (-1, 1) for z in (0.52, 1.08)], (0, 1, 0), 0.007, "steel"); p.box((0, 0.03, 0.8), (0.8, 0.012, 0.9), "white", 0.005)
    for k in range(2): p.prism([(-0.34 + k * 0.34, 0.45 + 0.35), (-0.14 + k * 0.34, 0.45 + 0.35 + 0.36), (0.06 + k * 0.34, 0.45 + 0.35 + 0.36), (-0.14 + k * 0.34, 0.8), (0.06 + k * 0.34, 0.8 - 0.36), (-0.14 + k * 0.34, 0.8 - 0.36)][:], 0.037, 0.042, "signred", axis="y", bevel=0)
    p = new("sign_permit"); frame_sign(p, 0.95, 0.75, 1.35, "white")  # 許可票のたぐい
    text(p, "工 事 の お 知 ら せ", (0, 0.018, 1.63), 0.085, "ink", wide=0.8)
    for k in range(5): p.box((0, 0.018, 1.54 - k * 0.11), (0.86, 0.004, 0.006), "ink", 0); 
    for k, s in enumerate(("工事名　峠の道 新設工事", "場　所　旧道 大岩の先", "内　容　掘削　盛土　舗装", "責任者　あなた")): text(p, s, (0, 0.018, 1.485 - k * 0.11), 0.062, "ink", wide=0.78)
    p.box((-0.27, 0.018, 1.54 - 0.22), (0.006, 0.004, 0.44), "ink", 0)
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
    p = new("conebar")  # コーンバー。黄色と黒の管の両端に、コーンの頭にはめる輪。輪の間は 1.86m
    n = 10; S = 1.7 / n
    for i in range(n): p.cyl((-0.85 + i * S, 0, 0.625), (-0.85 + (i + 1) * S, 0, 0.625), 0.017, "yellow" if i % 2 else "ink", n=16, caps=False)
    for s in (-1, 1): p.lathe([(-0.011, 0.047), (-0.011, 0.06), (0.011, 0.06), (0.011, 0.047), (-0.011, 0.047)], (s * 0.93, 0, 0.625), (0, 0, 1), "ink", 28); p.cyl((s * 0.835, 0, 0.625), (s * 0.876, 0, 0.625), 0.0185, "ink", 0.012, n=16)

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
    f = p.f
    for s in (-1, 1): p.box((s * 2.705, 0, 1.55), (0.02, 2.74, 2.5), "panel", 0.004); [p.box((s * 2.72, -1.2 + k * 0.4, 1.55), (0.012, 0.02, 2.5), "sash", 0.002) for k in range(7)]; [p.box((s * 2.725, 0, z), (0.03, 2.8, 0.07), "sash", 0.004) for z in (0.31, 2.8)]
    p.batch(lambda t: bmesh.ops.create_cube(t, size=1), [Matrix.Translation((-2.65 + k * 0.066, y, 0.8)) @ Matrix.Diagonal((0.012, 0.012, 0.9, 1)) for k in range(82) for y in (-1.406, 1.406)], "panel")
    for x in (-2.55, 0, 2.55): [p.box((x, y, 0.06), (0.4, 0.2, 0.19), "concrete", 0.01) for y in (-1.2, 1.2)]
    B = front(-1.41, -1, 0, 0); meter(p, B, 2.2, 1.6) if "meter" in globals() else None; f.tube([(2.62, 1.44, 2.86), (2.66, 1.5, 2.6), (2.66, 1.5, 0.2)], 0.03, "white", 9, False); p.prism([(1.76, 2.95), (1.86, 2.95), (1.86, 2.86), (1.76, 2.86)], -2.85, 2.85, "white", bevel=0.006)
    p.bolts([(-2.68 + k * 0.893, 1.426, z) for k in range(7) for z in (0.29, 2.8)], (0, 1, 0), 0.012, "steel"); [p.box((x + s * 0.61, 1.445, 1.75), (0.03, 0.04, 1.0), "sash", 0.004) for x in (-1.75, -0.35) for s in (-1, 1)]; [p.box((x, 1.47, 1.24), (1.3, 0.08, 0.03), "sash", 0.004) for x in (-1.75, -0.35)]
    grating(p, top(0.22, 1.35, 1.72), 1.0, 0.5, "galva"); [p.cyl((1.35 + s * 0.52, 1.95, 0), (1.35 + s * 0.52, 1.95, 1.0), 0.016, "galva", n=10) for s in (-1, 1)]; [p.tube([(1.35 + s * 0.52, 1.95, 1.0), (1.35 + s * 0.52, 1.45, 1.05)], 0.016, "galva", 8, False) for s in (-1, 1)]
    for k, (x, m) in enumerate(((0.62, "yellow"), (0.8, "white"), (0.98, "yellow"))): p.lathe([(0, 0.12), (0.01, 0.145), (0.02, 0.128), (0.09, 0.12), (0.14, 0.08), (0.16, 0.02)], (x - 0.4, 1.46, 1.02 - 0.0), (0, 1, 0.2), m, 20)
    p.box((0.4, 1.43, 1.05), (0.62, 0.02, 0.04), "wood", 0.004); [f.cyl((x - 0.4, 1.43, 1.05), (x - 0.4, 1.47, 1.07), 0.008, "steel", n=8) for x in (0.62, 0.8, 0.98)]
    [p.cyl((x, 1.62 + k * 0.05, 0.02), (x - 0.02, 1.46, 0.95), 0.013, "wood", n=8) for k, x in enumerate((-2.3, -2.15, -2.45))]; p.lathe([(0, 0.1), (0.24, 0.13), (0.24, 0.12), (0.02, 0.09)], (2.15, 1.75, 0), (0, 0, 1), "blue", 20)
    p.box((2.45, 1.47, 1.3), (0.3, 0.12, 0.42), "signred", 0.02); text(p, "消火器", (2.45, 1.535, 1.42), 0.075, "white")
    p = new("toilet")  # 仮設トイレ
    p.box((0, 0, 0.1), (0.92, 1.1, 0.2), "dark", 0.02); p.prism(arc([(-0.44, -0.525), (0.44, -0.525), (0.44, 0.525), (-0.44, 0.525)], 0.07), 0.2, 2.3, "aqua", axis="z", bevel=0.012); pad(p, (0, 0, 2.36), (0.97, 1.15, 0.16), "white", 0.075, 0.035, n=11); D_ = front(0.526, 1, 0, 1.22); p.panel(D_, arc([(-0.34, -0.96), (0.34, -0.96), (0.34, 0.96), (-0.34, 0.96)], 0.05), [], 0.024, "white", 0.01, 3); [p.panel(D_, arc([(-0.27, a), (0.27, a), (0.27, b), (-0.27, b)], 0.04), [], 0.008, "white", 0.006, 3, 0.023) for a, b in ((-0.45, 0.02), (0.1, 0.5))]; pad(p, (0.26, 0.565, 1.2), (0.04, 0.04, 0.14), "dark", 0.014, 0.002, n=3)
    louvres(p, front(0.551, 1, 0, 0.5), 0.4, 0.2, 6, "white")
    for s in (-1, 1): [p.box((s * 0.445, y, 1.25), (0.02, 0.1, 1.9), "aqua", 0.008) for y in (-0.36, -0.12, 0.12, 0.36)]; louvres(p, Face((s * 0.4405, 0.24, 2.1), (0, s, 0), (0, 0, 1)), 0.12, 0.14, 4, "white"); [p.box((x, -0.53, 1.25), (0.1, 0.02, 1.9), "aqua", 0.008) for x in (s * 0.12, s * 0.33)]; [p.f.cyl((-0.345, 0.555, z), (-0.345, 0.555, z + 0.12), 0.013, "steel", n=10) for z in (0.45, 1.8)]
    p.f.cyl((0.26, 0.551, 1.36), (0.26, 0.558, 1.36), 0.022, "steel", n=16); p.f.box((0.26, 0.56, 1.36), (0.02, 0.002, 0.012), "signgreen", 0); p.f.box((0.26, 0.59, 1.2), (0.05, 0.02, 0.16), "dark", 0.008); [p.box((x, 0, 0.0), (0.12, 1.2, 0.06), "wood", 0.008) for x in (-0.35, 0.35)]; p.bolts([(a * 0.4, 0.53, z) for a in (-1, 1) for z in (0.3, 1.2, 2.2)], (0, 1, 0), 0.008, "steel")
    p.cyl((0.28, -0.4, 2.3), (0.28, -0.4, 2.95), 0.05, "dark", n=12); p.lathe([(0, 0.05), (0.03, 0.1), (0.1, 0.1), (0.14, 0.03)], (0.28, -0.4, 2.95), (0, 0, 1), "dark", 14); text(p, "仮設トイレ", (0, 0.556, 1.9), 0.11, "blue"); p.box((0, 0.7, 0.1), (0.7, 0.35, 0.14), "plate", 0.01)
    p = new("scaffold")  # くさび足場 1.8m x 3 スパン、3段。奥に青いシート
    for x in range(4):
        X = -2.7 + x * 1.8
        for y in (-0.45, 0.45):
            pipe(p, (X, y, 0.02), (X, y, 5.9)); p.box((X, y, 0.0), (0.15, 0.15, 0.012), "galva", 0.002); p.f.cyl((X, y, 0.0), (X, y, 0.2), 0.019, "steel", n=10); p.f.lathe([(0, 0.03), (0.025, 0.03)], (X, y, 0.15), (0, 0, 1), "galva", 12); [p.f.box((X, y, 0.15 + 0.012), (0.12, 0.014, 0.014), "galva", 0.003)]; p.box((X, y, -0.03), (0.26, 0.5, 0.05), "wood", 0.008)
            for k in range(12): p.f.lathe([(0, 0.0245), (0, 0.03), (0.035, 0.034), (0.035, 0.0245)], (X, y, 0.3 + k * 0.475), (0, 0, 1), "galva", 12); [p.f.box((X + math.cos(q) * 0.036, y + math.sin(q) * 0.036, 0.32 + k * 0.475), (0.022, 0.022, 0.03), "galva", 0.003) for q in (0, 1.571, 3.142, 4.712)]
        for z in (0.35, 1.9, 3.8, 5.7): pipe(p, (X, -0.45, z), (X, 0.45, z), r=0.02)
    for z in (0.35, 1.9, 2.35, 2.8, 3.8, 4.25, 4.7, 5.7):
        for y in ((-0.45, 0.45) if z in (0.35, 1.9, 3.8, 5.7) else (0.45,)): pipe(p, (-2.7, y, z), (2.7, y, z), r=0.02)
    for z in (1.93, 3.83):
        for x in range(3):
            for y in (-0.23, 0.23): (p.box((-1.8 + x * 1.8, y, z), (1.74, 0.42, 0.036), "galva", 0.004), p.f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=True, segments=8, radius1=0.014, radius2=0.011, depth=0.006), [Matrix.Translation((-1.8 + x * 1.8 - 0.8 + i * 0.1, y - 0.15 + j * 0.1, z + 0.02)) for i in range(17) for j in range(4)], "ink"), [p.f.tube([(-1.8 + x * 1.8 + e * 0.86, y + g * 0.15, z), (-1.8 + x * 1.8 + e * 0.91, y + g * 0.15, z + 0.03), (-1.8 + x * 1.8 + e * 0.925, y + g * 0.15, z - 0.01)], 0.008, "steel", 5) for e in (-1, 1) for g in (-1, 1)])
        p.box((0, 0.46, z + 0.1), (5.4, 0.02, 0.18), "wood", 0.004)
    for a, b in (((-2.7, 0.48, 0.4), (-0.9, 0.48, 1.9)), ((-0.9, 0.48, 1.95), (0.9, 0.48, 3.75)), ((0.9, 0.48, 0.4), (2.7, 0.48, 1.9))): pipe(p, a, b, r=0.017)
    for s in (-0.18, 0.18): pipe(p, (1.0 + 0, s, 0.05), (2.3, s, 1.95), "galva", 0.02)
    for k in range(8): t = (k + 0.5) / 8; grating(p, top(0.05 + 1.9 * t, 1.0 + 1.3 * t, 0), 0.2, 0.36, "galva", 0.04)
    t = bmesh.new(); nx, nz = 36, 24; V = [[t.verts.new((-2.72 + 5.44 * i / nx, -0.5 - 0.05 * math.sin(i * 1.05 + j * 0.23) - 0.035 * math.sin(j * 0.9 + i * 0.4), 0.35 + 5.45 * j / nz)) for i in range(nx + 1)] for j in range(nz + 1)]
    for j in range(nz):
        for i in range(nx): t.faces.new((V[j][i], V[j][i + 1], V[j + 1][i + 1], V[j + 1][i]))
    g = bmesh.ops.duplicate(t, geom=t.faces[:]); bmesh.ops.reverse_faces(t, faces=[f for f in g["geom"] if isinstance(f, bmesh.types.BMFace)]); p._take(t, "sheet")
    for z in (0.35, 1.9, 3.8, 5.7): p.f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=False, segments=10, radius1=0.014, radius2=0.014, depth=0.012), [Matrix.Translation((-2.65 + k * 0.45, -0.53, z)) @ Matrix.Rotation(math.pi / 2, 4, "X") for k in range(13)], "galva"); [p.f.tube([(-2.65 + k * 0.45, -0.53, z), (-2.65 + k * 0.45, -0.46, z + 0.03), (-2.65 + k * 0.45, -0.42, z), (-2.65 + k * 0.45, -0.46, z - 0.03), (-2.65 + k * 0.45, -0.53, z)], 0.003, "ink", 4) for k in range(13)]

def stock():
    p = new("wall_panel")  # 白い仮囲い 3m 高さ
    for k in range(6): p.box((-1.25 + k * 0.5, 0, 1.55), (0.49, 0.05, 2.95), "panel", 0.012); p.box((-1.25 + k * 0.5, 0.03, 1.55), (0.2, 0.02, 2.93), "panel", 0.006)
    for z in (0.6, 1.6, 2.6): pipe(p, (-1.5, -0.07, z), (1.5, -0.07, z))
    for x in (-1.2, 1.2): pipe(p, (x, -0.11, 0), (x, -0.11, 2.9)); pipe(p, (x, -0.11, 1.9), (x, -1.3, 0.05)); pipe(p, (x, -0.11, 0.2), (x, -1.4, 0.2)); [clamp(p, (x, -0.09, z), (1, 0, 0)) for z in (0.6, 1.6, 2.6)]; clamp(p, (x, -0.13, 1.9), (0, 0, 1)); clamp(p, (x, -1.25, 0.16), (0, 1, 0)); pipe(p, (x, -1.3, -0.3), (x, -1.3, 0.35)); p.f.bolts([(x * 0.83 + k * 0.5 * (1 if x < 0 else -1), 0.026, z) for k in range(3) for z in (0.6, 1.6, 2.6)], (0, 1, 0), 0.01, "steel")
    p.box((0, 0, 0.05), (3.0, 0.09, 0.1), "sash", 0.004); p.box((0, 0, 3.04), (3.0, 0.08, 0.05), "sash", 0.004); fbox(p, front(0.05, 1, 0, 1.9), 0, 0, 0, (1.1, 0.36, 0.006), "white", 0.002); words(p, front(0.053, 1, 0, 1.9), "安全第一", 0, 0, 0.24, "signgreen", 1.0)
    p = new("gate")  # 伸縮門扉。x の向きに 4.2m
    n = 13; H = 1.5
    for k in range(n): x = -2.1 + 4.2 * k / (n - 1); p.cyl((x, 0, 0.12), (x, 0, H), 0.016, "white", n=8); p.cyl((x, 0, 0.0), (x, 0, 0.12), 0.03, "rubber", n=10) if k % 3 == 0 else None
    for k in range(n - 1):
        x0, x1 = -2.1 + 4.2 * k / (n - 1), -2.1 + 4.2 * (k + 1) / (n - 1)
        for z in (0.2, 0.62, 1.04): p.box(((x0 + x1) / 2, 0.02, z + 0.21), (0.026, 0.005, math.hypot(x1 - x0, 0.42)), "white", 0.001, (0, math.degrees(math.atan2(x1 - x0, 0.42)), 0)); p.box(((x0 + x1) / 2, -0.02, z + 0.21), (0.026, 0.005, math.hypot(x1 - x0, 0.42)), "white", 0.001, (0, -math.degrees(math.atan2(x1 - x0, 0.42)), 0)); p.f.cyl(((x0 + x1) / 2, -0.028, z + 0.21), ((x0 + x1) / 2, 0.028, z + 0.21), 0.009, "steel", n=8)
    for s in (-2.2, 2.2): (p.box((s, 0, 0.8), (0.12, 0.12, 1.6), "yellow", 0.01), [p.box((s, 0, 0.2 + k * 0.4), (0.1225, 0.1225, 0.2), "ink", 0.01) for k in range(4)], p.box((s, 0, 1.61), (0.14, 0.14, 0.02), "yellow", 0.006), p.box((s, 0, 0.0), (0.3, 0.3, 0.03), "plate", 0.004), p.bolts([(s + a * 0.11, b * 0.11, 0.016) for a in (-1, 1) for b in (-1, 1)], (0, 0, 1), 0.014, "steel"))
    p = new("plate_road"); p.box((0, 0, 0.011), (1.52, 6.0, 0.022), "plate", 0.004); p.f.batch(lambda t: bmesh.ops.create_cube(t, size=1), [Matrix.Translation((-0.72 + i * 0.09, -2.94 + j * 0.09, 0.0225)) @ Matrix.Rotation(math.radians(45 if (i + j) % 2 else -45), 4, "Z") @ Matrix.Diagonal((0.052, 0.012, 0.004, 1)) for i in range(17) for j in range(66)], "plate"); [p.cyl((x, y, 0.0), (x, y, 0.0235), 0.04, "ink", n=12) for x in (-0.6, 0.6) for y in (-2.8, 2.8)]
    p = new("bags")  # 土のう
    rnd = random.Random(8)
    for r, z in ((5, 0.09), (4, 0.25), (3, 0.41)):
        for y in ((-0.2, 0.2) if r == 5 else (0,)):
            for i in range(r): sack(p, ((i - (r - 1) / 2) * 0.5 + rnd.uniform(-0.03, 0.03), y + rnd.uniform(-0.03, 0.03), z), 0.285, (1.0, 0.72, 0.42), "bag", rnd)
    p = new("bigbag")  # 大型土のう
    
    from mathutils import noise as N; t = bmesh.new(); A = 48; prof = [(0, 0.44), (0.05, 0.52), (0.16, 0.56), (0.3, 0.575), (0.45, 0.58), (0.6, 0.57), (0.74, 0.55), (0.86, 0.5), (0.95, 0.42), (1.0, 0.3), (1.03, 0.16), (1.1, 0.07), (1.2, 0.1), (1.24, 0.03)]
    R = [[t.verts.new((math.cos(k * math.tau / A) * r * (1 + 0.05 * abs(math.sin(k * math.tau / A * 2)) * (z < 0.9) + 0.035 * N.noise(Vector((math.cos(k * math.tau / A) * 2, math.sin(k * math.tau / A) * 2, z * 3))) + (0.10 * math.sin(k * math.tau / A * 11 + z * 4) * max(0, z - 0.84) * 3 if z < 1.15 else 0.1 * math.sin(k * 1.3))), math.sin(k * math.tau / A) * r * (1 + 0.05 * abs(math.sin(k * math.tau / A * 2)) * (z < 0.9) + 0.035 * N.noise(Vector((math.cos(k * math.tau / A) * 2, math.sin(k * math.tau / A) * 2, z * 3))) + (0.10 * math.sin(k * math.tau / A * 11 + z * 4) * max(0, z - 0.84) * 3 if z < 1.15 else 0.1 * math.sin(k * 1.3))), z)) for k in range(A)] for z, r in prof]
    [t.faces.new((a[k], a[(k + 1) % A], b[(k + 1) % A], b[k])) for a, b in zip(R, R[1:]) for k in range(A)]; t.faces.new(R[0][::-1]); t.faces.new(R[-1]); bmesh.ops.recalc_face_normals(t, faces=t.faces); p._take(t, "ink"); p.f.lathe([(0, 0.085), (0.02, 0.1), (0.04, 0.085)], (0, 0, 1.085), (0, 0, 1), "bag", 16); [p.f.box((math.cos(a) * 0.592, math.sin(a) * 0.592, 0.5), (0.008, 0.06, 0.86), "bag", 0.002, (0, 0, math.degrees(a))) for a in (0.4, 1.97, 3.54, 5.11)]; label(p, front(0.602, 1, 0.0, 0.55), 0, 0, 0.3, 0.22, "", "white")
    p.tube([(-0.2, 0, 1.0), (-0.12, 0, 1.25), (0.12, 0, 1.25), (0.2, 0, 1.0)], 0.02, "bag", 6); p.tube([(0, -0.2, 1.0), (0, -0.12, 1.2), (0, 0.12, 1.2), (0, 0.2, 1.0)], 0.02, "bag", 6)
    p = new("pipes")  # 束ねた単管
    for y in (-1.3, 1.3): p.box((0, y, 0.06), (1.0, 0.12, 0.12), "wood", 0.01)
    for r in range(6):
        for i in range(14 - r): p.cyl(((i - (13 - r) / 2) * 0.052, -2.0 + rnd.uniform(-0.05, 0.05), 0.145 + r * 0.045), ((i - (13 - r) / 2) * 0.052, 2.0 + rnd.uniform(-0.05, 0.05), 0.145 + r * 0.045), 0.0243, "galva", n=12); [p.f.lathe([(0, 0.0205), (0, 0.0208), (0.001, 0.0208)], ((i - (13 - r) / 2) * 0.052, e * 2.055, 0.145 + r * 0.045), (0, e, 0), "ink", 10) for e in (-1, 1)]
    for y in (-0.9, 0.9): p.tube([(-0.39, y, 0.13), (-0.3, y, 0.42), (0.3, y, 0.42), (0.39, y, 0.13)], 0.008, "ink", 5)
    p = new("hbeams")  # H形鋼
    for y in (-1.6, 1.6): p.box((0.15, y, 0.06), (1.5, 0.14, 0.12), "wood", 0.01)
    for i, (x, z) in enumerate(((-0.35, 0.12), (0.0, 0.12), (0.35, 0.12), (0.7, 0.12), (-0.17, 0.42), (0.18, 0.42), (0.52, 0.42))):
        y = rnd.uniform(-0.1, 0.1); p.box((x, y, z + 0.012), (0.3, 5.0, 0.018), "rust", 0.003); p.box((x, y, z + 0.288), (0.3, 5.0, 0.018), "rust", 0.003); p.box((x, y, z + 0.15), (0.013, 5.0, 0.27), "rust", 0); [p.f.cyl((x - 0.0075, y + e * (2.44 - k * 0.09), z + q), (x + 0.0075, y + e * (2.44 - k * 0.09), z + q), 0.012, "ink", n=10) for e in (-1, 1) for k in range(3) for q in (0.09, 0.21)]; [p.box((x, y + e * 2.505, z + 0.15), (0.32, 0.012, 0.32), "rust", 0.002) for e in (-1, 1)]; words(p, Face((x - 0.0068, y + 0.6, z + 0.15), (0, -1, 0), (0, 0, 1)), "H-200", 0, 0, 0.1, "white")
    p = new("generator")  # 発電機
    p.box((0, 0, 0.12), (1.5, 0.7, 0.14), "dark", 0.02); [p.box((x, 0, 0.03), (0.14, 0.76, 0.07), "wood", 0.008) for x in (-0.5, 0.5)]; p.prism(arc([(-0.725, 0.19), (0.725, 0.19), (0.725, 1.055), (-0.725, 1.055)], [0.03, 0.03, 0.13, 0.13]), -0.33, 0.33, "persimmon", axis="y", bevel=0.035); pad(p, (0, 0, 1.06), (1.2, 0.54, 0.05), "white", 0.024, 0.006, n=8); f = p.f
    E = front(0.331, 1, 0, 0.62); door(p, Face(E.at(0.3, 0.02), E.u, E.v), 0.62, 0.62, "persimmon", 7, "l"); door(p, Face(E.at(-0.36, 0.02), E.u, E.v), 0.58, 0.62, "persimmon", 0, "r"); Q = Face(E.at(-0.36, 0.14, 0.021), E.u, E.v); fbox(p, Q, 0, 0, 0.002, (0.4, 0.26, 0.004), "ink", 0.001); [(f.lathe([(0, 0.045), (0.008, 0.045), (0.009, 0.038)], Q.at(-0.12 + k * 0.12, 0.06, 0.004), Q.n, "white", 18), fbox(f, Q, -0.12 + k * 0.12, 0.066, 0.0135, (0.003, 0.03, 0.001), "red", 0, spin=0.5 - k * 0.6)) for k in range(3)]; [f.cyl(Q.at(-0.15 + k * 0.1, -0.07, 0), Q.at(-0.15 + k * 0.1, -0.07, 0.022), 0.017, ("red", "signgreen", "yellow", "steel")[k], n=14) for k in range(4)]
    for k in range(3): f.lathe([(0, 0.038), (0.03, 0.036), (0.032, 0.024), (0.01, 0.022)], Q.at(-0.13 + k * 0.13, -0.29, 0.0), Q.n, "dark", 16)
    louvres(p, side(0.726, 1, 0, 0.62), 0.5, 0.56, 9); louvres(p, side(-0.726, -1, 0, 0.72), 0.5, 0.36, 6); stack(p, (0.5, 0, 1.08), 0.24, 0.036, (0, 0, 1)); cap(p, (-0.5, 0.12, 1.095), r=0.045); p.tube([(-0.3, 0, 1.09), (-0.3, 0, 1.2), (0.2, 0, 1.2), (0.2, 0, 1.09)], 0.016, "dark", 8); label(p, Face(E.at(0.3, 0.38, 0.0), E.u, E.v), 0, 0, 0.22, 0.07, "高温注意"); label(p, Face(E.at(-0.36, -0.36, 0.0), E.u, E.v), 0.2, 0.0, 0.2, 0.06, "感電注意")
    p.tube([(0.5, 0.36, 0.34), (0.7, 0.55, 0.1), (1.1, 0.5, 0.02), (1.5, 0.1, 0.018), (2.0, 0.3, 0.018), (2.6, 0.4, 0.018)], 0.016, "ink", 8); p.tube([(0.36, 0.36, 0.34), (0.5, 0.7, 0.08), (0.9, 0.8, 0.018), (1.6, 0.55, 0.018), (2.6, 0.55, 0.018)], 0.012, "cone", 8)
    p = new("tank")  # 水のタンク
    p.lathe([(0, 0.5), (0.04, 0.55), (0.95, 0.55), (1.1, 0.42), (1.14, 0.2), (1.2, 0.2), (1.2, 0.02)], (0, 0, 0.12), (0, 0, 1), "yellow", 28); [p.lathe([(z, 0.556), (z + 0.05, 0.57), (z + 0.1, 0.556)], (0, 0, 0.12), (0, 0, 1), "yellow", 28) for z in (0.2, 0.45, 0.7)]; [p.box((x, 0, 0.1), (0.14, 1.16, 0.03), "wood", 0.004) for x in (-0.5, -0.25, 0, 0.25, 0.5)]; [p.box((0, y, 0.045), (1.16, 0.1, 0.08), "wood", 0.006) for y in (-0.5, 0, 0.5)]
    cap(p, (0, 0, 1.3), r=0.2, m="yellow"); p.lathe([(0, 0.05), (0.06, 0.05), (0.07, 0.035), (0.16, 0.035)], (0, 0.53, 0.24), (0, 1, 0), "dark", 18); p.f.box((0, 0.63, 0.3), (0.03, 0.12, 0.014), "red", 0.004); p.f.tube([(0, 0.69, 0.24), (0.03, 0.8, 0.1), (0.3, 1.1, 0.02), (0.9, 1.0, 0.02), (1.2, 0.5, 0.02)], 0.018, "aqua", 8); words(p, front(0.575, 1, 0, 0.72), "水 500L", 0, 0, 0.13, "ink", c=0.004)
    p = new("tools")  # 立てかけた道具
    p.box((0, -0.12, 0.55), (1.3, 0.04, 0.06), "wood", 0.006); [p.cyl((s, -0.12, 0), (s, -0.12, 0.6), 0.03, "wood", n=8) for s in (-0.6, 0.6)]
    for x in (-0.4, -0.15): p.cyl((x, 0.18, 0.28), (x, -0.13, 1.05), 0.016, "wood", n=8); p.prism([(-0.1, 0.14), (0.1, 0.14), (0.1, -0.05), (0.05, -0.13), (0, -0.16), (-0.05, -0.13), (-0.1, -0.05)], -0.0035, 0.0035, "steel", axis="y", bevel=0) if False else None; SF = Face((x, 0.232, 0.15), (1, 0, 0), Vector((0, -0.37, 0.93))); t = bmesh.new(); V = [[t.verts.new((a * 0.1 * (1 if b > -0.3 else 1 - (-0.3 - b) * 0.9), b * 0.15, 0.03 * a * a)) for a in (-1, -0.5, 0, 0.5, 1)] for b in (1, 0.4, -0.2, -0.65, -1)]; [t.faces.new((V[j][i], V[j][i + 1], V[j + 1][i + 1], V[j + 1][i])) for j in range(4) for i in range(4)]; g = bmesh.ops.duplicate(t, geom=t.faces[:]); bmesh.ops.reverse_faces(t, faces=[q for q in g["geom"] if isinstance(q, bmesh.types.BMFace)]); bmesh.ops.translate(t, vec=(0, 0, 0.003), verts=[q for q in g["geom"] if isinstance(q, bmesh.types.BMVert)]) ; p._take(t, "worn", mtx=SF.m(0, 0)); p.f.lathe([(0, 0.02), (0.1, 0.017)], (x, 0.185, 0.27), (0, -0.37, 0.93), "worn", 12); p.cyl((x - 0.06, -0.14, 1.07), (x + 0.06, -0.14, 1.07), 0.014, "wood", n=8)
    p.cyl((0.15, 0.2, 0.04), (0.15, -0.13, 0.95), 0.018, "wood", n=8); p.tube([(-0.12, 0.22, 0.02), (0.15, 0.2, 0.07), (0.42, 0.22, 0.02)], 0.018, "steel", 6)
    p.lathe([(0, 0.128), (0.006, 0.15), (0.014, 0.15), (0.02, 0.134), (0.08, 0.13), (0.12, 0.108), (0.15, 0.07), (0.165, 0.02)], (0.45, -0.12, 0.58), (0, 0.15, 1), "yellow", 30); [p.f.tube([(0.45 + e * 0.02, -0.25, 0.68), (0.45 + e * 0.02, -0.2, 0.735), (0.45 + e * 0.02, -0.11, 0.753), (0.45 + e * 0.02, -0.02, 0.73), (0.45 + e * 0.02, 0.02, 0.68)], 0.006, "yellow", 6) for e in (-1, 1)]
    p.lathe([(0, 0.1), (0.005, 0.105), (0.22, 0.135), (0.225, 0.142), (0.232, 0.135), (0.225, 0.13), (0.01, 0.098)], (0.75, 0.16, 0.0), (0, 0, 1), "galva", 26); p.f.tube([(0.62, 0.16, 0.21), (0.63, 0.26, 0.17), (0.75, 0.3, 0.14), (0.87, 0.26, 0.17), (0.88, 0.16, 0.21)], 0.004, "steel", 6); p.box((-0.62, 0.22, 0.09), (0.36, 0.2, 0.17), "signred", 0.012); p.box((-0.62, 0.22, 0.18), (0.37, 0.21, 0.03), "signred", 0.008); p.f.tube([(-0.72, 0.22, 0.195), (-0.71, 0.22, 0.24), (-0.53, 0.22, 0.24), (-0.52, 0.22, 0.195)], 0.009, "steel", 7); [p.f.box((-0.62 + e * 0.11, 0.325, 0.165), (0.03, 0.008, 0.05), "steel", 0.002) for e in (-1, 1)]
    p = new("bucket_lamp"); p.cyl((0, 0, 0), (0, 0, 0.12), 0.05, "ink", n=12); p.lathe([(0, 0.05), (0.1, 0.045), (0.14, 0.02)], (0, 0, 0.12), (0, 0, 1), "red", 14)

portal(); road(); signs()
exec(compile(open(__file__.replace("site.py", "signs.py"), encoding="utf8").read(), "signs.py", "exec"))
buildings(); stock(); flush("site", (4096, 0.012, 40))
finish(None)
