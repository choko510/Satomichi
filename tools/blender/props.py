"""里の建物と道の小物。すべて創作で、実在の会社や製品は写していない。
village.glb = 家、納屋、祠、バス停など　vehicles.glb = バスと軽トラ　props.glb = 道と工事の小物。
材質名 window は夜に明かりがつく窓。瓦や波板は1枚ずつ葺き、離れると軽い形（far_）に替わる。前は y（ゲームでは -z）。"""
exec(compile(open(__file__.replace("props.py", "kit.py"), encoding="utf8").read(), "kit.py", "exec"))
want = ARGS or ["village", "vehicles", "props"]
for n, c, r, m in [("plaster", "#DAD3C2", 0.9, 0), ("plank", "#4B382A", 0.8, 0), ("cedar_wall", "#7A6248", 0.82, 0), ("beam", "#3A2A1F", 0.7, 0), ("kawara", "#4A5157", 0.38, 0), ("tin", "#7E3B2C", 0.45, 0.2), ("tin_blue", "#4E6B7C", 0.45, 0.2),
                   ("concrete", "#A8A49B", 0.92, 0), ("flume", "#968F80", 0.92, 0), ("stone", "#7C7A72", 0.95, 0), ("sash", "#B9BDBF", 0.35, 0.8), ("shoji", "#EDE6D3", 0.9, 0), ("white", "#E9E8E2", 0.45, 0), ("cream", "#E6DCC0", 0.35, 0), ("persimmon", "#B9481B", 0.4, 0), ("green", "#2E5E48", 0.4, 0),
                   ("rubber", "#1A1A1A", 0.88, 0), ("dark", "#2B2D2E", 0.62, 0), ("steel", "#9DA2A4", 0.38, 0.9), ("galva", "#A9AEB0", 0.42, 0.8), ("vermilion", "#B23A1E", 0.55, 0), ("stripe", "#D9A514", 0.5, 0), ("cone", "#D9481C", 0.5, 0), ("conered", "#D8281A", 0.42, 0), ("belt", "#222220", 0.85, 0), ("mirror", "#DDE4E8", 0.03, 1.0), ("signblue", "#1F4E8C", 0.4, 0), ("straw", "#B79C5E", 0.95, 0), ("leaf", "#3F5B26", 0.8, 0), ("petal", "#C24A5E", 0.7, 0), ("towel", "#8FB4C4", 0.95, 0), ("cloth_w", "#E4E2DA", 0.95, 0), ("pot", "#8A5138", 0.9, 0), ("amber", "#D9820F", 0.35, 0), ("vinyl", "#8B9094", 0.45, 0), ("crate_y", "#B58A2E", 0.62, 0), ("crate_b", "#3A5F8E", 0.62, 0), ("tray", "#2A5540", 0.5, 0), ("signred", "#C02418", 0.45, 0), ("paper", "#D9D2BC", 0.9, 0), ("cutwood", "#C09A66", 0.9, 0), ("blue", "#2C6FB5", 0.45, 0)]:
    mat(n, c, r, m)
mat("window", "#26323A", 0.06, 0.0, emit=(1, 0.72, 0.4), power=0.02); mat("glass", "#9DB4B0", 0.05, 0.0, alpha=0.22); mat("lamp", "#FFF4DC", 0.2, emit=(1, 0.93, 0.8), power=1.0); mat("red", "#A01010", 0.3, emit=(1, 0.05, 0.02), power=0.4)
LIST = []
def new(name): p = Part(name); LIST.append(p); return p
def flush(file, bake=None):
    global LIST
    sc = scene(file); objs = []
    for i, p in enumerate(LIST):
        o = build(p, sc)
        for k in o:
            if k.parent is None: k.location.x += i * 60
        shade(o, 22, 1.4); objs += o
    for o in objs:
        if o.parent is None: o.location = (0, 0, 0)
    export(file, objs, bake=bake); LIST = []

# ---------------------------------------------------------------- 屋根
RND = random.Random(77)
def sheet(p, rows, m, ref):
    """点の並びを面にして張る。ref は表の向き。"""
    t = bmesh.new()
    for A, B in rows:
        a = [t.verts.new(v) for v in A]; b = [t.verts.new(v) for v in B]
        for k in range(len(a) - 1): t.faces.new((a[k], a[k + 1], b[k + 1], b[k]))
    bmesh.ops.remove_doubles(t, verts=t.verts, dist=1e-5); t.normal_update(); r = Vector(ref)
    for f in t.faces:
        if f.normal.dot(r) < 0: f.normal_flip()
    return p._take(t, m)

def tiles(p, x0, x1, P, L, d, u, m):
    """桟瓦。谷と山のある波形の瓦を、1枚ずつわずかにずらして重ねる。"""
    n = max(2, round(L / 0.25)); run = L / n; k = max(2, round((x1 - x0) / 0.28)); w = (x1 - x0) / k
    prof = [(s, 0.012 - 0.026 * math.sin(math.pi * s / 0.7) if s < 0.7 else 0.012 + 0.042 * math.sin(math.pi * (s - 0.7) / 0.3)) for s in (0, 0.17, 0.35, 0.53, 0.7, 0.78, 0.85, 0.92, 1.0)]
    q = p.lod("near"); rows = []
    for i in range(n):
        for j in range(k):
            jz, jx, tw, ja = RND.uniform(-0.004, 0.005), RND.uniform(-0.003, 0.003), RND.uniform(-0.008, 0.008), RND.uniform(-0.006, 0.006); A, B, C = [], [], []
            for s, h in prof:
                x = x0 + (j + s) * w + jx; o = 0.062 + h + jz + tw * (s - 0.5); y, z = P(i * run - 0.015 + ja, o); A.append((x, y, z)); y, z = P((i + 1) * run + 0.03, 0.026 + h + jz); B.append((x, y, z)); y, z = P(i * run - 0.013 + ja, o - 0.03); C.append((x, y, z))
            rows += [(A, B), (C, A)]
    sheet(q, rows, m, (0, u[0] - d[0], u[1] - d[1]))
    # 軒先の丸い瓦当
    for j in range(k):
        y, z = P(-0.02, 0.092); a = Vector((x0 + (j + 0.85) * w, y, z)); e = Vector((0, -d[0], -d[1])); p.f.lathe([(-0.02, 0.046), (0.012, 0.046), (0.013, 0.036), (0.006, 0.034), (0.006, 0.016), (0.012, 0.012), (0.012, 0.002)], a, e, m, 14)

def waves(p, x0, x1, P, L, d, u, m, pitch=0.095):
    """波板。何枚かを重ね、釘でとめる。"""
    n = max(1, math.ceil(L / 1.7)); k = int((x1 - x0) / pitch) * 5; q = p.lod("near"); rows = []; nails = []
    for i in range(n):
        lift = 0.016 + 0.004 * (n - i); A, B, C = [], [], []
        for j in range(k + 1):
            x = x0 + (x1 - x0) * j / k; bow = 0.004 * math.sin(x * 2.3 + i) + 0.003 * math.sin(x * 5.1); h = lift + 0.013 * math.sin(j * math.tau / 5) + bow
            y, z = P(L * i / n - 0.05, h); A.append((x, y, z)); y, z = P(L * (i + 1) / n, h - 0.004); B.append((x, y, z)); y, z = P(L * i / n - 0.05, h - 0.006); C.append((x, y, z))
        rows += [(A, B), (C, A)]
        for j in range(int((x1 - x0) / 0.38)):
            for e in (0.06, 0.5): y, z = P(L * (i + e) / n, lift + 0.016); nails.append((x0 + 0.1 + j * 0.38, y, z))
    sheet(q, rows, m, (0, u[0] - d[0], u[1] - d[1])); p.f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=True, segments=8, radius1=0.012, radius2=0.005, depth=0.008), [Matrix.Translation(v) for v in nails], "galva")

def slope(p, x0, x1, ye, ze, yr, zr, m="kawara", gap=0.3, ribs=True):
    """軒 (ye, ze) から棟 (yr, zr) までの屋根。近くでは1枚ずつの瓦（ribs なら）か波板、遠くでは段のある板。"""
    L = math.hypot(yr - ye, zr - ze); n = max(2, int(L / 0.27)); d = ((yr - ye) / L, (zr - ze) / L); u = (-d[1], d[0]) if d[0] > 0 else (d[1], -d[0])
    P = lambda a, o: (ye + d[0] * a + u[0] * o, ze + d[1] * a + u[1] * o)
    p.prism([P(0, 0), P(L, 0), P(L, -0.045), P(0, -0.045)], x0, x1, "plank" if ribs else m, bevel=0)
    q = p.lod("far")
    if ribs:
        edge = []
        for i in range(n): edge += [P(L * i / n, 0.055), P(L * (i + 1) / n, 0.015)]
        q.prism(edge + [P(L, 0), P(0, 0)], x0, x1, m, bevel=0); k = int((x1 - x0) / gap)
        for i in range(k + 1): x = x0 + 0.06 + (x1 - x0 - 0.12) * i / k; q.cyl((x, *P(-0.02, 0.05)), (x, *P(L, 0.02)), 0.05, m, n=6)
        tiles(p, x0, x1, P, L, d, u, m)
    else: q.prism([P(-0.05, 0.03), P(L, 0.02), P(L, 0), P(-0.05, 0)], x0, x1, m, bevel=0); waves(p, x0, x1, P, L, d, u, m)
    # 垂木と鼻隠し
    s = 1 if d[0] > 0 else -1; f = p.f
    p.box(((x0 + x1) / 2, ye + s * 0.05, ze - 0.12), (x1 - x0 - 0.1, 0.04, 0.12), "beam", 0.006)
    r = int((x1 - x0) / 0.45)
    for i in range(r + 1):
        x = x0 + 0.12 + (x1 - x0 - 0.24) * i / r; a = Vector((x, ye + s * 0.07, ze - 0.085)); b = Vector((x, ye + (yr - ye) * 0.4, ze - 0.085 + (zr - ze) * 0.4)); w = 0.028
        p.prism([(a.y, a.z - 0.035), (b.y, b.z - 0.035), (b.y, b.z + 0.035), (a.y, a.z + 0.035)], x - w, x + w, "beam", bevel=0)

def gutter(p, x0, x1, y, z, s, drops=(), zb=0.1, wall=None, m="dark"):
    """軒どいと、壁ぎわを下る竪どい。s は外向き。"""
    c = [(math.cos(a), math.sin(a)) for a in [math.pi + math.pi * k / 8 for k in range(9)]]
    p.prism([(y + a * 0.058, z + b * 0.058) for a, b in c] + [(y + a * 0.05, z + b * 0.05) for a, b in c[::-1]], x0, x1, m, bevel=0); f = p.f
    for x in (x0, x1): p.prism([(y + a * 0.058, z + b * 0.058) for a, b in c], x - 0.004, x + 0.004, m, bevel=0)
    for k in range(int((x1 - x0) / 0.8) + 1): x = x0 + 0.1 + k * 0.8; f.tube([(x, y - s * 0.09, z + 0.06), (x, y - s * 0.055, z - 0.02), (x, y, z - 0.062), (x, y + s * 0.06, z)], 0.006, "galva", 5, False) if x < x1 else None
    for x in drops:
        w = wall if wall is not None else y - s * 0.6; p.tube([(x, y, z - 0.04), (x, y, z - 0.14), (x, w + s * 0.06, z - 0.42), (x, w + s * 0.06, z - 0.6), (x, w + s * 0.06, zb + 0.1), (x, w + s * 0.2, zb)], 0.03, m, 10, False)
        for k in range(3): q = zb + 0.4 + k * (z - zb - 1.2) / 2; f.cyl((x, w + s * 0.06, q), (x, w + s * 0.06, q + 0.03), 0.036, "galva", n=12); f.box((x, w + s * 0.02, q + 0.015), (0.02, 0.07, 0.02), "galva", 0.002)

def ridge(p, x0, x1, cy, z, m):
    """棟。のし瓦を3段積み、丸い冠瓦を1つずつ重ね、両端に鬼瓦。"""
    f = p.f
    p.box(((x0 + x1) / 2, cy, z + 0.03), (x1 - x0, 0.2, 0.16), "plaster", 0.01)
    for i in range(3):
        n = int((x1 - x0) / 0.3)
        for k in range(n): x = x0 + (x1 - x0) * (k + 0.5) / n; p.box((x + RND.uniform(-0.003, 0.003), cy, z + 0.08 + i * 0.066 + RND.uniform(-0.002, 0.002)), ((x1 - x0) / n - 0.004, 0.32 - i * 0.045, 0.036), m, 0.006, (0, 0, RND.uniform(-0.4, 0.4)), 1)
    p.box(((x0 + x1) / 2, cy, z + 0.16), (x1 - x0, 0.17, 0.2), m, 0.01)
    n = int((x1 - x0) / 0.27)
    for k in range(n): a = x0 + (x1 - x0) * k / n; b = a + (x1 - x0) / n; p.lathe([(0, 0.05), (0, 0.092), (0.03, 0.094), (0.034, 0.083), (b - a + 0.01, 0.079)], (a, cy, z + 0.275 + RND.uniform(-0.002, 0.002)), (1, 0, 0), m, 14)
    for s, x in ((-1, x0), (1, x1)):
        h = [(0.0, 0.56), (0.07, 0.54), (0.11, 0.47), (0.17, 0.47), (0.23, 0.42), (0.22, 0.34), (0.27, 0.3), (0.31, 0.21), (0.27, 0.13), (0.32, 0.08), (0.36, -0.03), (0.33, -0.12), (0.18, -0.1), (0.0, 0.02)]
        p.prism([(cy + a, z + b) for a, b in h] + [(cy - a, z + b) for a, b in h[-2:0:-1]], x - 0.045, x + 0.045, m, bevel=0.014)
        c = Vector((x + s * 0.045, cy, z + 0.27)); p.lathe([(0, 0.125), (0.03, 0.12), (0.032, 0.095), (0.015, 0.09), (0.015, 0.05), (0.034, 0.03), (0.036, 0.004)], c, (s, 0, 0), m, 22)
        for q in (-1, 1):
            for cx, cz, r in ((0.2, 0.36, 0.05), (0.25, 0.17, 0.055), (0.28, 0.0, 0.05)): f.tube([(x + s * 0.05, cy + q * (cx + math.cos(a) * r * (1 - a / 9)), z + cz + math.sin(a) * r * (1 - a / 9)) for a in [i * 0.62 for i in range(12)]], 0.012, m, 5, False)
        p.cyl((x - s * 0.1, cy, z + 0.42), (x + s * 0.17, cy, z + 0.52), 0.052, m, n=14); p.lathe([(0, 0.06), (0.02, 0.06), (0.022, 0.045), (0.012, 0.04), (0.012, 0.004)], (x + s * 0.165, cy, z + 0.518), (s, 0, 0.37), m, 14)

def gable(p, cx, w, cy, half, ze, rise, m="kawara", over=0.75, wall="plaster", ribs=True):
    x0, x1 = cx - w / 2 - over * 0.8, cx + w / 2 + over * 0.8; k = rise / half; ey = half + over; e = ze - over * k; f = p.f
    slope(p, x0, x1, cy - ey, e, cy, ze + rise, m, ribs=ribs); slope(p, x0, x1, cy + ey, e, cy, ze + rise, m, ribs=ribs)
    if ribs:
        ridge(p, x0, x1, cy, ze + rise, m)
        # けらばの袖瓦
        L = math.hypot(ey, ze + rise - e); n = round(L / 0.25); tilt = math.degrees(math.atan2(ze + rise - e, ey))
        for s in (-1, 1):
            for q, x in ((-1, x0), (1, x1)):
                for i in range(n): a = (i + 0.5) / n; p.box((x + q * 0.012, cy + s * ey * (1 - a), e + (ze + rise - e) * a + 0.012), (0.05, L / n + 0.035, 0.115), m, 0.012, (-s * (tilt - 5), 0, 0), 1)
    else:
        for s in (-1, 1): p.box((cx, cy + s * 0.12, ze + rise + 0.03), (x1 - x0, 0.27, 0.012), m, 0.003, (-s * math.degrees(math.atan(k)), 0, 0))
        p.cyl((x0, cy, ze + rise + 0.05), (x1, cy, ze + rise + 0.05), 0.045, m, n=10)
    for s in (-1, 1):
        x = cx + s * w / 2; X = cx + s * (w / 2 + over * 0.78)
        p.prism([(cy - half, ze - 0.02), (cy + half, ze - 0.02), (cy, ze + rise - 0.1)], x - 0.06, x + 0.06, wall, bevel=0)
        for q in (-1, 1): p.prism([(cy + q * ey, e - 0.03), (cy, ze + rise - 0.05), (cy, ze + rise - 0.27), (cy + q * ey, e - 0.22)], X - 0.02, X + 0.02, "beam", bevel=0); p.prism([(cy + q * ey, e - 0.0), (cy, ze + rise - 0.02), (cy, ze + rise - 0.1), (cy + q * ey, e - 0.08)], X + s * 0.02 - 0.012, X + s * 0.02 + 0.012, "beam", bevel=0)
        p.prism([(cy, ze + rise - 0.12), (cy + 0.13, ze + rise - 0.26), (cy + 0.2, ze + rise - 0.24), (cy + 0.15, ze + rise - 0.42), (cy + 0.06, ze + rise - 0.46), (cy, ze + rise - 0.62), (cy - 0.06, ze + rise - 0.46), (cy - 0.15, ze + rise - 0.42), (cy - 0.2, ze + rise - 0.24), (cy - 0.13, ze + rise - 0.26)], X + s * 0.03 - 0.014, X + s * 0.03 + 0.014, "beam", bevel=0.005)
        # 母屋と棟木の出、妻の束と貫、通気の格子
        for q in (-0.62, 0.0, 0.62): z = ze + rise * (1 - abs(q)) - 0.2; p.box((cx + s * (w / 2 + over * 0.36), cy + q * half, z), (over * 0.86, 0.12, 0.14), "beam", 0.006)
        p.box((x + s * 0.07, cy, ze + 0.02), (0.05, half * 2, 0.16), "beam", 0.008); p.box((x + s * 0.07, cy, ze + rise * 0.42), (0.05, 0.14, rise * 0.8), "beam", 0.008); p.box((x + s * 0.066, cy, ze + rise * 0.42), (0.045, half * 1.12, 0.1), "beam", 0.006)
        for q in (-1, 1): p.box((x + s * 0.066, cy + q * half * 0.46, ze + rise * 0.22), (0.045, 0.11, rise * 0.44), "beam", 0.006)
        F = Face((x + s * 0.064, cy + 0.42, ze + rise * 0.58), (0, s, 0), (0, 0, 1)); louvres(p, F, 0.3, 0.26, 6, "beam")

def walls(p, cx, w, cy, d, z0, z1, low="plank", hi="plaster", split=0.95):
    """柱と貫の見える真壁。腰は、押し縁でとめた下見板張り。"""
    p.box((cx, cy, (z0 + split + z1) / 2), (w, d, z1 - z0 - split), hi, 0); p.box((cx, cy, z0 + split / 2), (w + 0.05, d + 0.05, split), low, 0); f = p.f
    p.box((cx, cy, z0 + split), (w + 0.12, d + 0.12, 0.05), "beam", 0.008); p.box((cx, cy, z0 + split + 0.035), (w + 0.16, d + 0.16, 0.014), "beam", 0.003); p.box((cx, cy, z1 - 0.06), (w + 0.09, d + 0.09, 0.16), "beam", 0.008); p.box((cx, cy, z0 + 0.04), (w + 0.1, d + 0.1, 0.12), "beam", 0.008)
    for a, b, ax in ((w, d, 0), (d, w, 1)):
        n = max(2, round(a / 1.85))
        for i in range(n + 1):
            t = -a / 2 + a * i / n
            if ax and i in (0, n): continue  # 隅の柱は、もう立っている
            for s in (-1, 1):
                q = (cx + t, cy + s * b / 2, (z0 + z1) / 2) if ax == 0 else (cx + s * b / 2, cy + t, (z0 + z1) / 2); p.box(q, (0.13, 0.13, z1 - z0), "beam", 0.01)
        # 下見板：下の縁が手前に出て重なる
        k = max(3, round(split / 0.17))
        for i in range(k):
            for s in (-1, 1):
                z = z0 + 0.1 + (split - 0.12) * (i + 0.5) / k; h = (split - 0.12) / k + 0.02; o = b / 2 + 0.036
                q = (cx, cy + s * o, z) if ax == 0 else (cx + s * o, cy, z); p.box(q, (a + 0.05, 0.014, h) if ax == 0 else (0.014, a + 0.05, h), low, 0.002, (s * 4.5, 0, 0) if ax == 0 else (0, -s * 4.5, 0), 1)
        k = int(a / 0.46)
        for i in range(k + 1):
            t = -a / 2 + a * i / k
            for s in (-1, 1): q = (cx + t, cy + s * (b / 2 + 0.052), z0 + split / 2) if ax == 0 else (cx + s * (b / 2 + 0.052), cy + t, z0 + split / 2); p.box(q, (0.03, 0.022, split - 0.06) if ax == 0 else (0.022, 0.03, split - 0.06), low, 0.003, seg=1)
        # しっくいの上の貫
        for s in (-1, 1): z = z0 + split + (z1 - z0 - split) * 0.55; q = (cx, cy + s * (b / 2 + 0.012), z) if ax == 0 else (cx + s * (b / 2 + 0.012), cy, z); p.box(q, (a, 0.03, 0.1) if ax == 0 else (0.03, a, 0.1), "beam", 0.004)

def window(p, x, y, z, w, h, side="y", s=1, n=2, frame="sash"):
    """引き違いの窓。side は面の向き、s は外向きの符号。障子ごとに奥行きが違い、ガラスの傾きもわずかに違う。"""
    F = Face((x, y, z), (-s, 0, 0) if side == "y" else (0, s, 0), (0, 0, 1)); f = p.f; put = lambda q, u, v, o, a, b, t, m, bv=0.004: fbox(q, F, u, v, o, (a, b, t), m, bv)
    put(p, 0, 0, 0.012, w, h, 0.02, "ink", 0)
    for v in (-h / 2, h / 2): put(p, 0, v, 0.06, w + 0.12, 0.06, 0.12, frame, 0.006)
    for u in (-w / 2, w / 2): put(p, u, 0, 0.06, 0.06, h, 0.12, frame, 0.006)
    pw = w / n + 0.02; wood = frame == "beam"; e = 0.05 if wood else 0.034; board = min(0.42, h * 0.22) if wood and h > 1.6 else 0
    for i in range(n):
        u = -w / 2 + (i + 0.5) * w / n; o = 0.038 + 0.036 * (i % 2)
        for v in (-h / 2 + 0.03 + e / 2, h / 2 - 0.03 - e / 2): put(p, u, v, o, pw, e, 0.03, frame, 0.004)
        for q in (-1, 1): put(p, u + q * (pw - e) / 2, 0, o, e, h - 0.06, 0.03, frame, 0.004)
        t = bmesh.new(); gw, g0, g1 = pw - e, -h / 2 + 0.05 + board, h / 2 - 0.05; k = RND.uniform(-0.0025, 0.0025); t.faces.new([t.verts.new(v) for v in ((-gw / 2, g0, k), (gw / 2, g0, -k), (gw / 2, g1, -k * 0.5), (-gw / 2, g1, k))]); p._take(t, "window", mtx=F.m(u, 0, o))
        if wood:
            if board: put(p, u, -h / 2 + 0.05 + board / 2, o, gw, board, 0.014, "cedar_wall", 0); put(p, u, g0, o, gw, 0.045, 0.028, frame, 0.003); [put(f, u + q * gw / 6, -h / 2 + 0.06 + board / 2, o + 0.01, 0.014, board, 0.008, frame, 0.001) for q in (-2, -1, 0, 1, 2)]
            put(p, u, (g0 + g1) / 2, o, 0.022, g1 - g0, 0.02, frame, 0.002)
            for q in range(1, 4): put(p, u, g0 + (g1 - g0) * q / 4, o, gw, 0.02, 0.018, frame, 0.002)
            put(f, u + (pw / 2 - 0.028) * (1 if i % 2 else -1), -h * 0.06, o + 0.016, 0.03, 0.11, 0.006, "ink", 0.002)
        else:
            put(f, u, g0 + 0.001, o + 0.013, gw, 0.01, 0.006, "ink", 0); put(f, u + (pw / 2 - e / 2) * (1 if i % 2 else -1), -h * 0.1, o + 0.018, 0.016, 0.14, 0.012, "dark", 0.002)
    if wood: put(p, 0, h / 2 + 0.09, 0.07, w + 0.3, 0.13, 0.14, "beam", 0.01)
    else:
        # 霧よけ：板金の小屋根と、受けの腕木
        A = F.at(0, h / 2 + 0.2, 0.0); R = Face(A, F.u, (F.n * -0.94 + F.v * 0.34)); fbox(p, R, 0, -0.2, 0.0, (w + 0.42, 0.46, 0.014), "tin", 0.003); put(p, 0, h / 2 + 0.02 + 0.03, 0.4, w + 0.42, 0.05, 0.012, "tin", 0.003); [put(f, k * 0.3 - w / 2, 0, 0, 0.001, 0.001, 0.001, "ink", 0) for k in ()]
        for q in (-1, 1): put(p, q * (w / 2 + 0.08), h / 2 + 0.09, 0.19, 0.045, 0.06, 0.36, "beam", 0.004)
        for k in range(int(w / 0.32) + 1): fbox(p, R, -w / 2 + k * w / int(w / 0.32), -0.2, 0.012, (0.016, 0.46, 0.016), "tin", 0.003)
        put(p, 0, -h / 2 - 0.05, 0.09, w + 0.2, 0.035, 0.16, frame, 0.004)
        # 雨戸の戸袋
        if h < 1.3 and w > 1.25: put(p, w / 2 + 0.36, 0, 0.09, 0.6, h + 0.16, 0.14, "tin_blue" if RND.random() < 0.5 else "cedar_wall", 0.006); [put(p, w / 2 + 0.1 + k * 0.104, 0, 0.165, 0.02, h + 0.12, 0.012, "beam", 0.002) for k in range(6)]; put(p, w / 2 + 0.36, h / 2 + 0.1, 0.1, 0.66, 0.03, 0.2, "beam", 0.004)

# ---------------------------------------------------------------- 家のまわりの物
def plant(p, at, s=1.0, flower=False):
    """鉢植え。葉を1枚ずつ付ける。"""
    a = Vector(at); p.lathe([(0, 0.09 * s), (0.17 * s, 0.13 * s), (0.17 * s, 0.145 * s), (0.2 * s, 0.145 * s), (0.2 * s, 0.12 * s), (0.17 * s, 0.11 * s)], a, (0, 0, 1), "pot", 18); q, fl = [], []
    for k in range(90):
        d = Vector((RND.gauss(0, 1), RND.gauss(0, 1), RND.uniform(0.0, 1.6))).normalized(); c = a + Vector((0, 0, 0.3 * s)) + d * RND.uniform(0.06, 0.2) * s; r = d.to_track_quat("Y", "Z").to_matrix().to_4x4() @ Euler((RND.uniform(-0.7, 0.4), RND.uniform(-0.8, 0.8), 0)).to_matrix().to_4x4(); (fl if flower and k % 6 == 0 else q).append(Matrix.Translation(c) @ r @ Matrix.Diagonal((s, s, s, 1)))
    def leaf(t):
        v = [t.verts.new(x) for x in ((0, 0, 0), (0.022, 0.035, 0.004), (0, 0.09, -0.008), (-0.022, 0.035, 0.004))]; t.faces.new(v); w = [t.verts.new(x.co - Vector((0, 0, 0.001))) for x in v]; t.faces.new(w[::-1])
    p.f.batch(leaf, q, "leaf")
    if fl: p.f.batch(lambda t: bmesh.ops.create_icosphere(t, subdivisions=1, radius=0.022), fl, "petal")

def meter(p, F, a, b):
    """電気の計器"""
    fbox(p, F, a, b, 0.06, (0.2, 0.32, 0.12), "white", 0.012); p.f.cyl(F.at(a, b + 0.05, 0.12), F.at(a, b + 0.05, 0.16), 0.072, "window", n=20); p.f.cyl(F.at(a, b + 0.05, 0.119), F.at(a, b + 0.05, 0.13), 0.08, "dark", n=20); p.tube([F.at(a, b + 0.16, 0.05), F.at(a, b + 0.9, 0.05), F.at(a, b + 1.3, 0.05)], 0.016, "white", 8); p.tube([F.at(a, b - 0.16, 0.05), F.at(a, b - 0.4, 0.03)], 0.016, "white", 8)

def cooler(p, F, a, z=0.0):
    """空調の室外機。F は壁の面で、v=0 が地面。"""
    fbox(p, F, a, z + 0.36, 0.42, (0.78, 0.56, 0.28), "white", 0.02, 3); c = F.at(a - 0.12, z + 0.36, 0.565); p.lathe([(-0.006, 0.225), (0.006, 0.225), (0.006, 0.205), (-0.012, 0.2), (-0.012, 0.01)], c, F.n, "dark", 26); f = p.f
    for r in (0.05, 0.09, 0.13, 0.17, 0.205): f.lathe([(0, r), (0.004, r + 0.003), (0, r + 0.006)], c + F.n * 0.004, F.n, "white", 26)
    for k in range(8): x = F.u * math.cos(k * math.pi / 8) + F.v * math.sin(k * math.pi / 8); f.cyl(c + F.n * 0.004 - x * 0.21, c + F.n * 0.004 + x * 0.21, 0.0025, "white", n=5)
    for k in range(5): fbox(f, F, a + 0.27, z + 0.2 + k * 0.03, 0.562, (0.14, 0.008, 0.004), "ink", 0)
    for s in (-1, 1): fbox(p, F, a + s * 0.27, z + 0.04, 0.42, (0.1, 0.08, 0.4), "concrete", 0.008)
    p.tube([F.at(a + 0.4, z + 0.3, 0.4), F.at(a + 0.52, z + 0.32, 0.3), F.at(a + 0.55, z + 0.6, 0.08), F.at(a + 0.55, z + 1.9, 0.06), F.at(a + 0.55, z + 1.98, -0.02)], 0.032, "cream", 9); [f.cyl(F.at(a + 0.55, z + 0.8 + k * 0.45, 0.06), F.at(a + 0.55, z + 0.82 + k * 0.45, 0.06), 0.035, "galva", n=10) for k in range(3)]

def gas(p, F, a):
    """プロパンの瓶2本と調整器"""
    for s in (-1, 1): c = F.at(a + s * 0.21, 0.04, 0.26); p.lathe([(0, 0.14), (0.03, 0.18), (0.95, 0.18), (1.08, 0.13), (1.12, 0.05), (1.14, 0.1), (1.26, 0.1), (1.26, 0.09), (1.15, 0.085)], c, (0, 0, 1), "galva", 24); p.f.tube([c + Vector((0, 0, 1.2)), F.at(a + s * 0.12, 1.4, 0.2), F.at(a, 1.42, 0.08)], 0.009, "signred", 6); p.f.tube([c + F.n * 0.19 - F.u * 0.2 + Vector((0, 0, 0.7)), c + F.n * 0.21 + Vector((0, 0, 0.66)), c + F.n * 0.19 + F.u * 0.2 + Vector((0, 0, 0.7))], 0.006, "galva", 5)
    fbox(p, F, a, 1.42, 0.06, (0.14, 0.1, 0.09), "galva", 0.014); p.lathe([(0, 0.05), (0.03, 0.05), (0.04, 0.02)], F.at(a, 1.42, 0.1), F.n, "dark", 16); fbox(p, F, a, 0.02, 0.24, (0.95, 0.06, 0.5), "concrete", 0.01); p.tube([F.at(a, 1.36, 0.05), F.at(a, 0.5, 0.05), F.at(a, 0.42, -0.02)], 0.012, "galva", 7)
    words(p, Face(F.at(a - 0.21, 0.62, 0.443), F.u, F.v), "ＬＰガス", 0, 0, 0.06, "signred")

def firewood(p, at, n=9, rows=5):
    a = Vector(at)
    for r in range(rows):
        for k in range(n):
            q = a + Vector(((k + 0.5 * (r % 2)) * 0.135, 0, 0.13 + r * 0.115)); w = RND.uniform(0.052, 0.068); j = RND.uniform(-0.03, 0.03); p.cyl(q + Vector((0, -0.2 + j, 0)), q + Vector((0, 0.2 + j, 0)), w, "plank", n=7); p.f.cyl(q + Vector((0, 0.2 + j, 0)), q + Vector((0, 0.203 + j, 0)), w * 0.9, "cutwood", n=7)
    for s in (-1, 1): p.box(a + Vector(((n - 0.4) / 2 * 0.135, s * 0.13, 0.03)), (n * 0.135 + 0.1, 0.07, 0.06), "beam", 0.006)

def antenna(p, at):
    a = Vector(at); p.cyl(a, a + Vector((0, 0, 1.9)), 0.016, "galva", n=8); f = p.f; f.cyl(a + Vector((-0.8, 0, 1.75)), a + Vector((0.7, 0, 1.75)), 0.01, "galva", n=6)
    for k in range(13): x = -0.78 + k * 0.115; w = 0.2 - 0.008 * k; f.cyl(a + Vector((x, -w, 1.76)), a + Vector((x, w, 1.76)), 0.004, "galva", n=5)
    for k in range(4): q = k * math.tau / 4 + 0.6; f.cyl(a + Vector((0, 0, 1.2)), a + Vector((math.cos(q) * 0.9, math.sin(q) * 0.7, -0.35)), 0.0025, "galva", n=4, caps=False)

def laundry(p, y, x0, x1, z=1.8):
    for x in (x0, x1): p.cyl((x, y, 0.1), (x, y, z + 0.1), 0.024, "sash", n=12); p.lathe([(0, 0.2), (0.05, 0.2), (0.12, 0.1), (0.13, 0.04)], (x, y, 0), (0, 0, 1), "concrete", 20); p.f.tube([(x, y - 0.12, z + 0.06), (x, y - 0.1, z), (x, y, z - 0.03), (x, y + 0.1, z), (x, y + 0.12, z + 0.06)], 0.008, "sash", 6)
    for dy in (-0.09, 0.09): p.cyl((x0 - 0.4, y + dy, z + 0.02), (x1 + 0.4, y + dy, z + 0.02), 0.016, "sash", n=10)
    for k, (m, w, h) in enumerate((("cloth_w", 0.75, 0.95), ("towel", 0.36, 0.7), ("cloth_w", 0.36, 0.72), ("petal", 0.36, 0.66), ("cloth_w", 0.9, 1.15))):
        cx = x0 + 0.35 + k * (x1 - x0 - 0.5) / 4.2; N, M = 9, 8; dy = 0.09 if k % 2 else -0.09
        g = [[Vector((cx + (i / N - 0.5) * w * (1 - 0.02 * j), y + dy + 0.02 + 0.022 * math.sin(i * 1.5 + k) * (j / M) + 0.01 * j / M, z + 0.02 - h * j / M)) for i in range(N + 1)] for j in range(M + 1)]
        for s in (1, -1): sheet(p, [([v + Vector((0, s * 0.002, 0)) for v in a], [v + Vector((0, s * 0.002, 0)) for v in b]) for a, b in zip(g, g[1:])], m, (0, s, 0))
        for i in (0.12, 0.88): p.f.box((cx + (i - 0.5) * w, y + dy, z + 0.02), (0.014, 0.05, 0.05), "towel", 0.003)

def footing(p, W, D, h, top_):
    """基礎と、床下の換気口、まわりの犬走り"""
    p.box((0, 0, h - 0.35), (W + 0.12, D + 0.12, 0.7), "concrete", 0.015); p.box((0, 0, 0.02), (W + 1.3, D + 1.3, 0.12), "concrete", 0.02)
    for s in (-1, 1):
        for k in range(4): louvres(p, front(s * (D / 2 + 0.062), s, -W * 0.36 + k * W * 0.24, h - 0.16), 0.42, 0.16, 4, "galva")
        for k in range(2): louvres(p, Face((s * (W / 2 + 0.062), -D * 0.22 + k * D * 0.44, h - 0.16), (0, s, 0), (0, 0, 1)), 0.42, 0.16, 4, "galva")

def house_main():
    p = new("house_0"); W, D = 10.4, 7.2; f = p.f
    footing(p, W, D, 0.45, 0); walls(p, 0, W, 0, D, 0.42, 3.15)
    # 2階は少し小さい
    walls(p, 0.7, 7.2, -0.3, 5.0, 3.6, 5.75, low="cedar_wall", split=0.6); gable(p, 0.7, 7.2, -0.3, 2.5, 5.75, 1.35)
    # 1階の屋根：四方の下屋
    for s in (-1, 1): slope(p, -W / 2 - 0.65, W / 2 + 0.65, s * (D / 2 + 0.85), 2.72, s * 2.1, 3.98); gutter(p, -W / 2 - 0.65, W / 2 + 0.65, s * (D / 2 + 0.93), 2.68, s, (-W / 2 + 0.05, W / 2 - 0.05), 0.12, s * D / 2)
    for s in (-1, 1): gutter(p, 0.7 - 4.2, 0.7 + 4.2, -0.3 + s * 3.33, 5.31, s, (0.7 - 3.5 * s,), 3.75, -0.3 + s * 2.5)
    for s in (-1, 1):
        x = s * (W / 2 - 0.02)
        p.prism([(-D / 2, 3.1), (D / 2, 3.1), (2.1, 3.95), (-2.1, 3.95)], x - 0.05, x + 0.05, "plaster", bevel=0); p.box((x + s * 0.06, 0, 3.2), (0.05, D, 0.16), "beam", 0.008); [p.box((x + s * 0.06, y, 3.5), (0.045, 0.1, 0.6), "beam", 0.006) for y in (-1.8, 0, 1.8)]
        for q in (-1, 1): p.prism([(q * (D / 2 + 0.85), 2.68), (q * 2.1, 3.94), (q * 2.1, 3.7), (q * (D / 2 + 0.85), 2.48)], s * (W / 2 + 0.6) - 0.02, s * (W / 2 + 0.6) + 0.02, "beam", bevel=0)
    # 下屋の上の平らな所と、壁との取り合い
    p.box((0, 0, 3.98), (W + 1.2, 4.3, 0.1), "kawara", 0.02)
    for s in (-1, 1):
        for k in range(38): p.box((-5.6 + k * 0.303, s * 2.06, 4.06), (0.29, 0.22, 0.05), "kawara", 0.01, (s * -8, 0, 0), 1)
        for k in range(14): p.box((s * 5.62, -1.95 + k * 0.3, 4.06), (0.24, 0.29, 0.06), "kawara", 0.012, None, 1)
    # 縁側：ガラス戸がならぶ
    for i in range(4): window(p, -3.95 + i * 1.62, D / 2, 1.72, 1.5, 2.1, "y", 1, 2, "beam")
    for k in range(7): p.box((-1.5, D / 2 + 0.13 + k * 0.136, 0.62), (6.7, 0.128, 0.04), "cedar_wall", 0.005, None, 1)
    p.box((-1.5, D / 2 + 1.03, 0.58), (6.74, 0.05, 0.1), "beam", 0.006)
    for i in range(5): p.box((-4.7 + i * 1.6, D / 2 + 0.92, 0.32), (0.11, 0.11, 0.54), "beam", 0.008); p.box((-4.7 + i * 1.6, D / 2 + 0.92, 0.06), (0.26, 0.26, 0.14), "stone", 0.04); p.box((-4.7 + i * 1.6, D / 2 + 0.5, 0.55), (0.09, 1.0, 0.09), "beam", 0.006)
    p.box((-1.5, D / 2 + 1.35, 0.14), (1.4, 0.55, 0.3), "stone", 0.06, seg=3); [p.box((-1.62 + k * 0.13, D / 2 + 1.36, 0.31), (0.09, 0.25, 0.03), "plank", 0.02) for k in range(2)]
    # 玄関
    window(p, 3.6, D / 2, 1.5, 1.8, 2.0, "y", 1, 4, "beam"); slope(p, 2.35, 4.85, D / 2 + 1.75, 2.55, D / 2 + 0.02, 3.05); gutter(p, 2.35, 4.85, D / 2 + 1.83, 2.5, 1)
    for s in (-1, 1): p.box((3.6 + s * 1.05, D / 2 + 1.45, 1.35), (0.13, 0.13, 2.4), "beam", 0.01); p.box((3.6 + s * 1.05, D / 2 + 1.45, 0.27), (0.24, 0.24, 0.12), "stone", 0.03); p.box((3.6 + s * 1.05, D / 2 + 0.75, 2.45), (0.1, 1.5, 0.13), "beam", 0.008)
    p.box((3.6, D / 2 + 1.45, 2.42), (2.3, 0.12, 0.16), "beam", 0.01); p.box((3.6, D / 2 + 1.0, 0.12), (2.6, 1.9, 0.24), "stone", 0.03)
    p.lathe([(0, 0.09), (0.02, 0.1), (0.14, 0.1), (0.16, 0.05)], (3.6, D / 2 + 0.75, 2.45), (0, 0, -1), "lamp", 18); fbox(p, front(D / 2 + 0.075, 1, 4.72, 1.75), 0, 0, 0.02, (0.13, 0.34, 0.03), "cutwood", 0.006); words(p, front(D / 2 + 0.11, 1, 4.72, 1.75), "山\n里", 0, 0, 0.1, "ink"); fbox(p, front(D / 2 + 0.075, 1, 2.45, 1.4), 0, 0, 0.07, (0.32, 0.26, 0.14), "signred", 0.015); fbox(f, front(D / 2 + 0.075, 1, 2.45, 1.4), 0, 0.05, 0.145, (0.24, 0.025, 0.006), "ink", 0.001)
    for x in (-1.6, 0.7, 3.0): window(p, x, -0.3 + 2.5, 4.85, 1.6, 1.05, "y", 1)
    # 2階の手すり
    for z in (4.36, 4.62): p.cyl((-2.3, 2.5, z), (3.7, 2.5, z), 0.02, "beam", n=8)
    for k in range(5): p.cyl((-2.3 + k * 1.5, 2.5, 4.05), (-2.3 + k * 1.5, 2.5, 4.62), 0.022, "beam", n=8)
    for x in (-3.4, 0.2, 3.4): window(p, x, -D / 2, 1.95, 1.3, 0.9, "y", -1)
    for x in (-1.2, 2.4): window(p, x, -0.3 - 2.5, 4.85, 1.3, 0.9, "y", -1)
    for y in (-1.6, 1.4): window(p, W / 2, y, 1.95, 1.4, 1.0, "x", 1); window(p, -W / 2, y, 1.95, 1.4, 1.0, "x", -1)
    B = front(-D / 2 - 0.06, -1, 0, 0.08); gas(p, B, 1.9); cooler(p, B, -1.75); meter(p, front(-D / 2 - 0.07, -1, 0, 1.6), 4.6, 0.2); cooler(p, Face((-W / 2 - 0.06, -3.0, 0.08), (0, -1, 0), (0, 0, 1)), 0.0); antenna(p, (3.2, -0.3, 7.2)); firewood(p, (-4.4, -D / 2 - 0.42, 0.06), 8, 7)
    for x, y, s_, fl in ((1.95, D / 2 + 1.25, 1.1, True), (1.6, D / 2 + 1.05, 0.9, False), (5.25, D / 2 + 0.7, 1.3, False), (5.0, D / 2 + 1.05, 0.9, True)): plant(p, (x, y, 0.08), s_, fl)
    p.cyl((5.45, 1.2, 0.08), (5.45, 1.2, 0.85), 0.035, "galva", n=12); f.tube([(5.45, 1.2, 0.78), (5.56, 1.2, 0.8), (5.6, 1.2, 0.72)], 0.012, "copper", 7); p.lathe([(0, 0.2), (0.02, 0.24), (0.14, 0.26), (0.14, 0.22), (0.06, 0.2)], (5.62, 1.2, 0.08), (0, 0, 1), "concrete", 20)

def house_small():
    p = new("house_1"); W, D = 8.2, 6.2; f = p.f
    footing(p, W, D, 0.38, 0); walls(p, 0, W, 0, D, 0.36, 3.05, low="cedar_wall"); gable(p, 0, W, 0, D / 2, 3.05, 1.75)
    for s in (-1, 1): gutter(p, -W / 2 - 0.6, W / 2 + 0.6, s * (D / 2 + 0.83), 2.56, s, (-W / 2 * s,), 0.12, s * D / 2)
    for i in range(3): window(p, -2.75 + i * 1.75, D / 2, 1.65, 1.6, 2.0, "y", 1, 2)
    window(p, 2.85, D / 2, 1.42, 1.6, 1.95, "y", 1, 2, "beam"); slope(p, -4.2, 4.2, D / 2 + 1.25, 2.3, D / 2 + 0.03, 2.72, "tin_blue", ribs=False)
    for x in (-4.1, -1.4, 1.4, 4.1): p.cyl((x, D / 2 + 1.12, 0.05), (x, D / 2 + 1.12, 2.24), 0.035, "beam", n=10); p.box((x, D / 2 + 1.12, 0.08), (0.2, 0.2, 0.14), "stone", 0.03)
    p.box((0, D / 2 + 1.12, 2.24), (8.3, 0.08, 0.1), "beam", 0.006)
    p.box((2.85, D / 2 + 0.7, 0.1), (2.0, 1.2, 0.2), "stone", 0.03); [p.box((-1.9, D / 2 + 0.13 + k * 0.128, 0.55), (5.0, 0.12, 0.04), "cedar_wall", 0.005, None, 1) for k in range(5)]
    for x in (-4.2, -1.9, 0.4): p.box((x, D / 2 + 0.6, 0.28), (0.09, 0.09, 0.5), "beam", 0.006)
    for x in (-2.4, 1.2): window(p, x, -D / 2, 1.9, 1.4, 0.95, "y", -1)
    for s in (-1, 1): window(p, s * W / 2, 0.6, 1.9, 1.5, 1.0, "x", s)
    B = front(-D / 2 - 0.06, -1, 0, 0.08); gas(p, B, 0.55); cooler(p, B, -3.2); meter(p, Face((W / 2 + 0.07, -2.3, 1.7), (0, 1, 0), (0, 0, 1)), 0, 0); laundry(p, D / 2 + 2.6, -3.4, -0.6); antenna(p, (-2.2, 0, 4.9))
    for x, y, s_, fl in ((1.75, D / 2 + 0.4, 1.0, True), (4.0, D / 2 + 0.5, 1.2, False), (3.7, D / 2 + 0.85, 0.8, True)): plant(p, (x, y, 0.08), s_, fl)
    p.lathe([(0, 0.28), (0.02, 0.3), (0.5, 0.36), (0.52, 0.36), (0.52, 0.33), (0.45, 0.32)], (4.4, -1.0, 0.08), (0, 0, 1), "tin_blue", 24)

def barn():
    p = new("house_2"); W, D = 7.0, 5.4; f = p.f
    p.box((0, 0, 0.05), (W + 0.3, D + 0.3, 0.5), "concrete", 0.02); p.box((0, 0, 1.75), (W - 0.05, D - 0.05, 2.9), "cedar_wall", 0); N = []
    for s in (-1, 1):
        for ax, L, o in ((0, W, D / 2), (1, D, W / 2)):
            n = int(L / 0.2)
            for i in range(n):
                t = -L / 2 + L * (i + 0.5) / n; dz = RND.uniform(-0.04, 0.03); w = L / n - RND.uniform(0.006, 0.016); m = "plank" if RND.random() < 0.3 else "cedar_wall"; c = (t, s * (o + RND.uniform(0, 0.006)), 1.75 + dz) if ax == 0 else (s * (o + RND.uniform(0, 0.006)), t, 1.75 + dz); p.box(c, (w, 0.03, 2.9) if ax == 0 else (0.03, w, 2.9), m, 0.004, (0, RND.uniform(-0.25, 0.25), 0) if ax == 0 else (RND.uniform(-0.25, 0.25), 0, 0), 1)
                N += [((t, s * (o + 0.024), z) if ax == 0 else (s * (o + 0.024), t, z)) for z in (0.6, 1.75, 2.85)]
            for z in (0.36, 3.12): p.box((0, s * (o + 0.03), z) if ax == 0 else (s * (o + 0.03), 0, z), (L, 0.05, 0.12) if ax == 0 else (0.05, L, 0.12), "beam", 0.006)
    f.batch(lambda t: bmesh.ops.create_icosphere(t, subdivisions=1, radius=0.006), [Matrix.Translation(v) for v in N], "ink")
    gable(p, 0, W, 0, D / 2, 3.2, 1.45, "tin", 0.6, "cedar_wall", False)
    # 引き戸：片方は開いて、暗い中に道具が見える
    p.box((-1.2, D / 2 + 0.03, 1.45), (3.4, 0.06, 2.5), "ink", 0); p.box((-2.9, D / 2 + 0.09, 1.45), (1.7, 0.05, 2.5), "plank", 0.01)
    for k in range(9): p.box((-3.66 + k * 0.19, D / 2 + 0.12, 1.45), (0.18, 0.014, 2.46), "plank", 0.003, None, 1)
    for z in (0.5, 1.45, 2.4): p.box((-2.9, D / 2 + 0.135, z), (1.7, 0.03, 0.1), "beam", 0.004)
    p.box((-2.9, D / 2 + 0.137, 1.45), (0.1, 0.025, 2.1), "beam", 0.004, (0, 38, 0)); p.box((-1.2, D / 2 + 0.12, 2.78), (4.6, 0.06, 0.08), "galva", 0.006); [f.cyl((x, D / 2 + 0.1, 2.72), (x, D / 2 + 0.16, 2.72), 0.045, "steel", n=14) for x in (-3.5, -2.3)]; f.tube([(-2.12, D / 2 + 0.15, 1.35), (-2.12, D / 2 + 0.2, 1.4), (-2.12, D / 2 + 0.2, 1.55), (-2.12, D / 2 + 0.15, 1.6)], 0.01, "steel", 6)
    window(p, 2.2, D / 2, 1.9, 1.1, 0.8)
    # わらの束、はしご、鍬と熊手、一輪車、積んだかご
    for i in range(7): c = Vector((2.25 + (i % 4) * 0.36 + 0.18 * (i // 4), D / 2 + 0.95, 0.42 + (i // 4) * 0.27)); p.cyl(c - Vector((0, 0.45, 0)), c + Vector((0, 0.45, 0)), 0.155, "straw", n=14); p.f.lathe([(-0.02, 0.157), (0, 0.162), (0.02, 0.157)], c, (0, 1, 0), "plank", 16); f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=False, segments=3, radius1=0.004, radius2=0.002, depth=0.12), [Matrix.Translation(c + Vector((RND.gauss(0, 0.06), s * 0.47, RND.gauss(0, 0.06)))) @ Euler((math.pi / 2 + RND.uniform(-0.4, 0.4), RND.uniform(-0.4, 0.4), 0)).to_matrix().to_4x4() for s in (-1, 1) for _ in range(40)], "straw")
    for s in (-1, 1): p.cyl((W / 2 + 0.5, -1.2 + s * 0.2, 0.25), (W / 2 + 0.1, -1.2 + s * 0.17, 2.9), 0.026, "cedar_wall", n=8)
    for k in range(8): t = (k + 0.6) / 8.6; p.cyl((W / 2 + 0.5 - 0.4 * t, -1.41, 0.25 + 2.65 * t), (W / 2 + 0.5 - 0.4 * t, -0.99, 0.25 + 2.65 * t), 0.017, "cedar_wall", n=7)
    for k, x in enumerate((0.75, 0.95, 1.15)): p.cyl((x, D / 2 + 0.3, 0.25), (x, D / 2 + 0.08, 1.7), 0.015, "cutwood", n=8); p.box((x, D / 2 + 0.36, 0.3), (0.16, 0.18, 0.012) if k < 2 else (0.32, 0.03, 0.03), "steel", 0.003, (12, 0, 0)); [f.cyl((x - 0.14 + i * 0.047, D / 2 + 0.36, 0.3), (x - 0.14 + i * 0.047, D / 2 + 0.44, 0.26), 0.005, "steel", n=5) for i in range(7) if k == 2]
    for k in range(3): p.box((-W / 2 - 0.4, 1.2, 0.25 + k * 0.3), (0.4, 0.58, 0.28), ("tin_blue", "stripe", "tin_blue")[k], 0.012); [f.box((-W / 2 - 0.602, 1.0 + i * 0.1, 0.25 + k * 0.3), (0.004, 0.05, 0.16), "ink", 0) for i in range(5)]
    c = Vector((-W / 2 - 0.7, -1.4, 0.0)); p.prism([(-1.95, 0.42), (-1.15, 0.42), (-0.95, 0.72), (-2.05, 0.72)], c.x - 0.28, c.x + 0.28, "tin_blue", bevel=0.03); p.lathe([(-0.045, 0.1), (-0.05, 0.16), (0, 0.19), (0.05, 0.16), (0.045, 0.1)], (c.x, -0.98, 0.42), (1, 0, 0), "rubber", 22); [p.tube([(c.x + s * 0.06, -0.98, 0.42), (c.x + s * 0.18, -1.3, 0.4), (c.x + s * 0.26, -2.0, 0.55), (c.x + s * 0.28, -2.5, 0.72)], 0.016, "galva", 8) for s in (-1, 1)]; [p.tube([(c.x + s * 0.2, -1.6, 0.42), (c.x + s * 0.24, -1.85, 0.24), (c.x + s * 0.22, -1.95, 0.42)], 0.013, "galva", 7) for s in (-1, 1)]
    gutter(p, -W / 2 - 0.45, W / 2 + 0.45, D / 2 + 0.67, 2.82, 1, (W / 2 - 0.06,), 0.2, D / 2, "galva")

def cased(p, hx, hy, ze, rx, zr, m="tin", bulge=0.16):
    """茅葺きにトタンをかぶせた寄棟。茅のふくらみに沿って張った板、縦の継ぎ目、段の重ね、隅のおおい、軒下にのぞく茅。"""
    f = p.f; T = 0.32
    faces = [(Vector((0, s * hy, ze)), Vector((0, 0, zr)), Vector((-s, 0, 0)), hx, rx) for s in (-1, 1)] + [(Vector((s * hx, 0, ze)), Vector((s * rx, 0, zr)), Vector((0, s, 0)), hy, 0.02) for s in (-1, 1)]
    n = 9; e_ = 1e-4
    for O, Q, U, w0, w1 in faces:
        N = U.cross((Q - O).normalized()).normalized(); B = lambda v: O.lerp(Q, v) + Vector((0, 0, 1)) * bulge * math.sin(math.pi * min(1, v * 1.02)) * (1 - 0.35 * v); w = lambda v: w0 + (w1 - w0) * v; rows = []
        for i in range(n):
            a, b = i / n, min(1.0, (i + 1) / n + 0.006); k = max(3, int(w(a) * 2 / 0.6)); L = N * 0.022
            row = lambda v, o: [B(v) + U * (w(v) * (-1 + 2 * j / k)) + o + N * 0.004 * math.sin(j * 2.1 + i * 1.7) for j in range(k + 1)]
            A, C, D = row(a, L), row(b, N * 0.004), row(a, N * -0.004); rows += [(A, C), (D, A)]
        sheet(p, rows, m, N)
        x = -math.floor(w0 / 0.43) * 0.43
        while x <= w0:
            top_ = min(1.0, (w0 - abs(x)) / max(e_, w0 - w1)) if abs(x) > w1 else 1.0
            if top_ > 0.06: p.tube([B(top_ * j / 8) + U * x + N * (0.024 - 0.012 * (j / 8)) for j in range(9)], 0.013, m, 6, False)
            x += 0.43
        # 軒：厚い茅の切り口と、その下の竹
        a, b = O + U * -w0, O + U * w0; t = bmesh.new(); up = (Q - O).normalized(); V = [t.verts.new(v) for v in (a + N * 0.01, b + N * 0.01, b - U * T * 0.8 - N * T + up * 0.16, a + U * T * 0.8 - N * T + up * 0.16)]; t.faces.new(V); t.normal_update(); q = t.faces[:] if len(t.faces) else []
        for g in q:
            if g.normal.dot(O - Vector((0, 0, ze))) < 0: g.normal_flip()
        p._take(t, "straw"); t = bmesh.new(); V = [t.verts.new(v) for v in (a + U * T * 0.8 - N * T + up * 0.16, b - U * T * 0.8 - N * T + up * 0.16, b - U * (T + 0.9) - N * T + up * 1.6, a + U * (T + 0.9) - N * T + up * 1.6)]; t.faces.new(V); t.normal_update()
        for g in t.faces:
            if g.normal.z > 0: g.normal_flip()
        p._take(t, "straw"); [f.cyl(a + U * (0.5 + 0.0) - N * (T + 0.03) + up * k, b - U * 0.5 - N * (T + 0.03) + up * k, 0.02, "cutwood", n=8) for k in (0.3, 0.6)]
        f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=False, segments=4, radius1=0.005, radius2=0.002, depth=0.14), [Matrix.Translation(a.lerp(b, RND.uniform(0.04, 0.96)) - N * RND.uniform(0.04, T * 0.9) + up * RND.uniform(-0.02, 0.05)) @ (-up).to_track_quat("Z", "Y").to_matrix().to_4x4() @ Euler((RND.uniform(-0.3, 0.3), RND.uniform(-0.3, 0.3), 0)).to_matrix().to_4x4() for _ in range(220)], "straw")
    for sx in (-1, 1):
        for sy in (-1, 1): p.tube([Vector((sx * hx, sy * hy, ze)).lerp(Vector((sx * rx, 0, zr)), j / 10) + Vector((sx * 0.3, sy * 0.3, 1)) * (0.02 + bulge * 0.92 * math.sin(math.pi * j / 10) * (1 - 0.35 * j / 10)) for j in range(11)], 0.06, m, 12, False)
    # 棟：箱形のおおいと、またがる押さえ。端の板に、火よけの「水」
    X = rx + 0.42; p.prism(arc([(-0.42, zr - 0.3), (0.42, zr - 0.3), (0.3, zr + 0.16), (0.0, zr + 0.42), (-0.3, zr + 0.16)], [0.02, 0.02, 0.04, 0.05, 0.04]), -X, X, m, bevel=0.012)
    k = 5
    for i in range(k): x = -X + 0.35 + (2 * X - 0.7) * i / (k - 1); p.prism(arc([(-0.5, zr - 0.36), (-0.38, zr - 0.36), (-0.27, zr + 0.17), (0.0, zr + 0.4), (0.27, zr + 0.17), (0.38, zr - 0.36), (0.5, zr - 0.36), (0.36, zr + 0.24), (0.0, zr + 0.52), (-0.36, zr + 0.24)], 0.02), x - 0.06, x + 0.06, m, bevel=0.01)
    for s in (-1, 1): F = side(s * (X + 0.002), s, 0, zr + 0.0); p.panel(F, arc([(-0.4, -0.27), (0.4, -0.27), (0.29, 0.14), (0.0, 0.38), (-0.29, 0.14)], 0.02), [], 0.03, "beam", 0.005, 2); words(p, F, "水", 0, 0.0, 0.34, "cloth_w", c=0.0305)

def dry_stone(p, x0, x1, y0, y1, z0, z1, m="stone"):
    """縁石。大きさの違う丸みのある石を1段並べる。"""
    for ax, a, b, c, s in ((0, x0, x1, y0, -1), (0, x0, x1, y1, 1), (1, y0, y1, x0, -1), (1, y0, y1, x1, 1)):
        t = a
        while t < b - 0.12:
            w = min(RND.uniform(0.32, 0.62), b - t); q = (t + w / 2, c, (z0 + z1) / 2) if ax == 0 else (c, t + w / 2, (z0 + z1) / 2); h = z1 - z0 + RND.uniform(-0.03, 0.02); pad(p, q, (w - 0.015, 0.34, h) if ax == 0 else (0.34, w - 0.015, h), m, min(0.07, h * 0.4), RND.uniform(0.004, 0.018), (RND.uniform(-2, 2), RND.uniform(-2, 2), RND.uniform(-2, 2)), 4); t += w

def house_thatch():
    """茅葺きにトタンをかぶせた古い農家（家0の別の形）"""
    p = new("house_0b"); W, D, cx = 8.6, 6.4, -0.6; f = p.f
    p.box((0, 0, 0.02), (11.0, 8.2, 0.12), "concrete", 0.02); dry_stone(p, cx - W / 2 - 0.1, cx + W / 2 + 0.1, -D / 2 - 0.05, D / 2 + 0.05, 0.02, 0.36); p.box((cx, 0, 0.2), (W, D, 0.35), "stone", 0.02)
    walls(p, cx, W, 0, D, 0.36, 2.85, low="cedar_wall", split=0.9)
    q = Part("roof", (cx, 0, 0), p); cased(q, W / 2 + 0.95, D / 2 + 0.95, 2.75, 2.1, 6.05, "tin")
    # 縁側とガラス戸、玄関の大戸
    for i in range(3): window(p, cx - 3.2 + i * 1.75, D / 2, 1.62, 1.62, 2.0, "y", 1, 2, "beam")
    for k in range(6): p.box((cx - 1.45, D / 2 + 0.13 + k * 0.128, 0.58), (5.6, 0.12, 0.04), "cedar_wall", 0.005, None, 1)
    p.box((cx - 1.45, D / 2 + 0.86, 0.54), (5.64, 0.05, 0.1), "beam", 0.006)
    for i in range(4): p.box((cx - 4.1 + i * 1.77, D / 2 + 0.78, 0.3), (0.1, 0.1, 0.48), "beam", 0.008); pad(p, (cx - 4.1 + i * 1.77, D / 2 + 0.78, 0.08), (0.3, 0.28, 0.14), "stone", 0.05, 0.01, n=4)
    pad(p, (cx - 1.45, D / 2 + 1.2, 0.17), (1.3, 0.5, 0.26), "stone", 0.08, 0.012, n=6); [p.box((cx - 1.56 + k * 0.13, D / 2 + 1.2, 0.32), (0.09, 0.25, 0.03), "plank", 0.02) for k in range(2)]
    window(p, cx + 2.9, D / 2, 1.42, 1.75, 1.95, "y", 1, 2, "beam"); pad(p, (cx + 2.9, D / 2 + 0.55, 0.12), (1.9, 0.9, 0.16), "stone", 0.05, 0.004, n=6)
    fbox(p, front(D / 2 + 0.075, 1, cx + 3.98, 1.7), 0, 0, 0.02, (0.13, 0.34, 0.03), "cutwood", 0.006); words(p, front(D / 2 + 0.11, 1, cx + 3.98, 1.7), "谷\n口", 0, 0, 0.1, "ink")
    # 台所の下屋：波板の屋根、煙突、流しの窓
    x0, x1 = cx + W / 2, 5.15; p.box(((x0 + x1) / 2, -0.7, 1.3), (x1 - x0, 4.2, 2.2), "cedar_wall", 0); N = 21
    for s in (-1, 1): [p.box((x0 + (x1 - x0) * (k + 0.5) / 6, -0.7 + s * 2.115, 1.3), ((x1 - x0) / 6 - 0.012, 0.028, 2.2), "cedar_wall" if k % 3 else "plank", 0.004, None, 1) for k in range(6)]
    for k in range(N): p.box((x1 + 0.014, -2.8 + 4.2 * (k + 0.5) / N, 1.3), (0.028, 4.2 / N - 0.012, 2.2), "cedar_wall" if RND.random() < 0.7 else "plank", 0.004, None, 1)
    window(p, x1, -0.6, 1.62, 1.2, 0.75, "x", 1)
    Z = lambda x: 2.98 - 0.24 * (x - x0); a = Part("shed", (0, 0, 0), p); L = x1 - x0 + 0.5; R_ = Face((x0 + L / 2 - 0.05, -0.7, Z(x0 + L / 2) - 0.03), (0, 1, 0), (-1, 0, 0.24)); k = 46
    sheet(a, [([R_.at(-2.45 + 4.9 * j / (k * 4), -L / 2, 0.03 + 0.012 * math.sin(j * math.pi / 2)) for j in range(k * 4 + 1)], [R_.at(-2.45 + 4.9 * j / (k * 4), L / 2, 0.03 + 0.012 * math.sin(j * math.pi / 2)) for j in range(k * 4 + 1)])], "tin_blue", R_.n); fbox(a, R_, 0, 0, 0.0, (4.86, L - 0.04, 0.03), "plank", 0.004)
    p.lathe([(0, 0.07), (1.3, 0.07), (1.31, 0.09), (1.34, 0.09)], (x1 + 0.12, 0.9, 2.1), (0, 0, 1), "galva", 20); p.lathe([(0, 0.13), (0.03, 0.135), (0.13, 0.03)], (x1 + 0.12, 0.9, 3.5), (0, 0, 1), "galva", 20); p.f.tube([(x1 + 0.12, 0.9, 2.15), (x1 + 0.1, 0.9, 1.98), (x1 - 0.05, 0.9, 1.94)], 0.07, "galva", 16)
    B = front(-D / 2 - 0.06, -1, cx, 0.08)
    for x in (-2.8, 0.4): window(p, cx + x, -D / 2, 1.8, 1.5, 0.95, "y", -1)
    for y in (-1.5, 1.4): window(p, cx - W / 2, y, 1.8, 1.4, 1.0, "x", -1)
    meter(p, front(-D / 2 - 0.07, -1, cx + 3.6, 1.55), 0, 0); cooler(p, B, -1.7); gas(p, Face((x1 + 0.03, -2.2, 0.08), (0, 1, 0), (0, 0, 1)), 0); firewood(p, (cx - 2.6, -D / 2 - 0.42, 0.06), 10, 8); antenna(p, (3.6, -2.0, 2.9))
    # 軒につるした干し柿と玉ねぎ、手桶
    for i in range(11): x = cx - 0.3 + i * 0.19; f.cyl((x, D / 2 + 0.42, 2.48), (x, D / 2 + 0.42, 1.62), 0.003, "straw", n=4); [f.ball((x + math.sin(i * 3 + k) * 0.008, D / 2 + 0.42, 2.35 - k * 0.11), 0.034, "persimmon", (1, 1, 0.92), 10) for k in range(7)]
    p.cyl((cx - 0.5, D / 2 + 0.42, 2.49), (cx + 1.8, D / 2 + 0.42, 2.49), 0.02, "cutwood", n=10)
    for x, y, s_, fl in ((cx + 1.7, D / 2 + 0.35, 1.0, True), (cx + 4.0, D / 2 + 0.5, 1.2, False), (cx - 4.1, D / 2 + 0.5, 1.1, True)): plant(p, (x, y, 0.08), s_, fl)

def house_two():
    """2階建ての、板とトタンの家（家1の別の形）"""
    p = new("house_1b"); W, D = 7.4, 5.4; f = p.f
    footing(p, W, D, 0.38, 0); walls(p, 0, W, 0, D, 0.36, 2.95, low="tin_blue", split=0.85); walls(p, 0, W - 0.02, -0.25, D - 0.5, 3.3, 5.45, low="cedar_wall", split=1.0); gable(p, 0, W, -0.25, (D - 0.5) / 2, 5.45, 1.35)
    for s in (-1, 1): gutter(p, -W / 2 - 0.6, W / 2 + 0.6, -0.25 + s * (D / 2 + 0.58), 5.0, s, (-W / 2 * s,), 0.12, -0.25 + s * (D - 0.5) / 2)
    slope(p, -W / 2 - 0.45, W / 2 + 0.45, D / 2 + 0.95, 2.62, D / 2 - 0.3, 3.32); gutter(p, -W / 2 - 0.45, W / 2 + 0.45, D / 2 + 1.03, 2.57, 1, (W / 2,), 0.12, D / 2)
    slope(p, -W / 2 - 0.45, W / 2 + 0.45, -D / 2 - 0.7, 2.75, -D / 2 + 0.05, 3.2, "tin_blue", ribs=False)
    for x in (-2.55, -0.75): window(p, x, D / 2, 1.6, 1.65, 1.95, "y", 1, 2)
    window(p, 2.1, D / 2, 1.42, 1.7, 1.95, "y", 1, 2, "beam"); pad(p, (2.1, D / 2 + 0.6, 0.1), (2.2, 1.1, 0.18), "stone", 0.04, 0.003, n=6)
    y2 = -0.25 + (D - 0.5) / 2
    for x in (-2.1, 1.9): window(p, x, y2, 4.45, 1.7, 1.25, "y", 1)
    # 2階の物干し台：鉄の枠と手すり、布団
    Y0, Y1 = y2 + 0.05, D / 2 + 0.85
    for x in (-0.55, 0.65): p.box((x, (Y0 + Y1) / 2, 3.72), (0.05, Y1 - Y0, 0.06), "sash", 0.004)
    for k in range(9): p.box((0.05, Y0 + 0.06 + k * (Y1 - Y0 - 0.1) / 8, 3.76), (1.5, 0.08, 0.024), "sash", 0.004, None, 1)
    for x in (-0.68, 0.05, 0.78): p.cyl((x, Y1, 3.0 if x else 3.7), (x, Y1, 4.62), 0.02, "sash", n=12)
    for z in (4.05, 4.34, 4.62): p.cyl((-0.7, Y1, z), (0.8, Y1, z), 0.017, "sash", n=12)
    for s, x in ((-1, -0.68), (1, 0.78)): p.cyl((x, Y0, 4.62), (x, Y1, 4.62), 0.017, "sash", n=12)
    g = [[Vector((-0.45 + 1.0 * i / 10, Y1 + (0.035 + 0.02 * math.sin(i * 1.3)) * (1 if j > 3 else -1) * (1 if j != 3 else 0), 4.655 - 0.11 * abs(j - 3) - (0.0 if j != 3 else -0.012))) for i in range(11)] for j in range(9)]
    for s in (1, -1): skin(p, [[v + Vector((0, 0.012 * (1 if j > 3 else -1) * s, 0.012 * s if j == 3 else 0)) for v in r] for j, r in enumerate(g)], "towel", (0, Y1 - 3 * s, 4.0))
    for x in (-2.2, 0.0, 2.3): window(p, x, -D / 2, 1.85, 1.2, 0.85, "y", -1)
    for x in (-1.8, 1.8): window(p, x, -0.25 - (D - 0.5) / 2, 4.5, 1.3, 0.9, "y", -1)
    for s in (-1, 1): window(p, s * W / 2, 0.5, 1.85, 1.4, 1.0, "x", s); window(p, s * (W / 2 - 0.01), 0.1, 4.45, 1.3, 1.0, "x", s)
    B = front(-D / 2 - 0.06, -1, 0, 0.08); gas(p, B, 1.15); cooler(p, B, -2.9); meter(p, Face((W / 2 + 0.07, -1.9, 1.65), (0, 1, 0), (0, 0, 1)), 0, 0); antenna(p, (1.6, -0.25, 6.7))
    # 郵便受け、自転車置き場の波板、植木の棚
    fbox(p, front(D / 2 + 0.075, 1, 0.75, 1.4), 0, 0, 0.07, (0.32, 0.26, 0.14), "signred", 0.015); fbox(f, front(D / 2 + 0.075, 1, 0.75, 1.4), 0, 0.05, 0.145, (0.24, 0.025, 0.006), "ink", 0.001)
    for z in (0.32, 0.62): p.box((-1.6, D / 2 + 1.0 - (z - 0.32) * 0.5, z), (2.4, 0.26, 0.03), "cedar_wall", 0.005)
    for x in (-2.7, -1.6, -0.5): p.prism([(D / 2 + 1.15, 0.08), (D / 2 + 1.1, 0.08), (D / 2 + 0.72, 0.62), (D / 2 + 0.78, 0.62)], x - 0.02, x + 0.02, "beam", bevel=0.003)
    for i in range(5): plant(p, (-2.55 + i * 0.47, D / 2 + 1.0, 0.33), 0.7 + 0.15 * (i % 2), i % 2 == 0); plant(p, (-2.4 + i * 0.42, D / 2 + 0.85, 0.63), 0.6, i % 3 == 0) if i < 4 else None

def house_kura():
    """白壁の土蔵（家2の別の形）。腰は、平らな瓦を張ってしっくいで目地を盛ったなまこ壁。"""
    p = new("house_2b"); W, D = 6.0, 4.6; f = p.f; z0, zm, z1 = 0.42, 1.75, 4.1
    p.box((0, 0, 0.02), (W + 1.0, D + 1.0, 0.12), "concrete", 0.02); dry_stone(p, -W / 2 - 0.12, W / 2 + 0.12, -D / 2 - 0.12, D / 2 + 0.12, 0.02, 0.44); p.box((0, 0, 0.22), (W, D, 0.4), "stone", 0.02)
    p.box((0, 0, (z0 + z1) / 2), (W, D, z1 - z0), "plaster", 0.05, seg=4)
    for ax, a, b in ((0, W, D), (1, D, W)):
        for s in (-1, 1):
            F = front(s * (b / 2), s, 0, z0) if ax == 0 else side(s * b / 2, s, 0, z0); H = zm - z0; fbox(p, F, 0, H / 2, 0.012, (a + 0.05, H, 0.03), "kawara", 0.004); q = 0.36; k = int((a + H) / q) + 2
            # 斜めの目地
            for d in (-1, 1):
                for i in range(k):
                    u0 = -a / 2 - H + i * q + (0 if d > 0 else 0); pts = [(u0 + t * H / 12, t * H / 12) for t in range(13)]; pts = [(u if d > 0 else -u, v) for u, v in pts if -a / 2 <= u <= a / 2]
                    if len(pts) > 1: p.tube([F.at(u, v, 0.026) for u, v in pts], 0.021, "cloth_w", 8, False)
            for v in (0.0, H): fbox(p, F, 0, v, 0.03, (a + 0.09, 0.07, 0.07), "cloth_w", 0.02)
            fbox(p, F, 0, z1 - z0 - 0.12, 0.05, (a + 0.16, 0.2, 0.12), "plaster", 0.04); fbox(p, F, 0, z1 - z0 - 0.3, 0.03, (a + 0.1, 0.12, 0.07), "plaster", 0.025)
            # 雨のはね返りを受ける釘と、水切り
            [f.tube([F.at(-a / 2 + (i + 0.5) * a / 4, 2.05, 0.0), F.at(-a / 2 + (i + 0.5) * a / 4, 2.05, 0.09), F.at(-a / 2 + (i + 0.5) * a / 4, 2.11, 0.11)], 0.012, "ink", 8) for i in range(4)]
    gable(p, 0, W, 0, D / 2, z1 - 0.02, 1.35, "kawara", 0.62)
    for s in (-1, 1): gutter(p, -W / 2 - 0.45, W / 2 + 0.45, s * (D / 2 + 0.7), 3.68, s, (-W / 2 * s,), 0.15, s * D / 2, "copper")
    def leaf_window(F, w, h):
        """厚いしっくいの扉が左右に開いた、鉄格子の小窓"""
        for k, o in enumerate((0.22, 0.13, 0.05)): p.panel(F, arc([(-w / 2 - o, -h / 2 - o), (w / 2 + o, -h / 2 - o), (w / 2 + o, h / 2 + o), (-w / 2 - o, h / 2 + o)], 0.03), [[(-w / 2 - o + 0.09, -h / 2 - o + 0.09), (w / 2 + o - 0.09, -h / 2 - o + 0.09), (w / 2 + o - 0.09, h / 2 + o - 0.09), (-w / 2 - o + 0.09, h / 2 + o - 0.09)]], 0.05 + k * 0.045, "plaster", 0.012, 3)
        fbox(p, F, 0, 0, 0.01, (w, h, 0.02), "ink", 0); [f.cyl(F.at(-w / 2 + (i + 0.5) * w / 5, -h / 2, 0.07), F.at(-w / 2 + (i + 0.5) * w / 5, h / 2, 0.07), 0.013, "ink", n=10) for i in range(5)]
        for s in (-1, 1):
            a = 1.92; G = Face(F.at(s * (w / 2 + 0.2), 0, 0.12), F.u * math.cos(a) * -s * s - F.n * 0 + F.u * 0 if 0 else (F.u * -s * math.cos(a) * 1.0 + F.n * math.sin(a)) * s, F.v); c = (w / 4 + 0.05) * s
            for k, (g, th) in enumerate(((0.0, 0.05), (0.05, 0.09), (0.1, 0.13))): fbox(p, G, c, 0, th / 2, (w / 2 + 0.1 - g, h + 0.2 - g * 2, th), "plaster", 0.012, 2)
    leaf_window(front(D / 2, 1, 1.6, 2.95), 0.7, 0.75); leaf_window(side(W / 2, 1, 0, 3.0), 0.7, 0.75); leaf_window(side(-W / 2, -1, 0, 3.0), 0.7, 0.75)
    # 戸口：三重の額縁、分厚い扉、中の格子戸、庇、石段、大きな錠
    F = front(D / 2, 1, -0.9, 1.45); w, h = 1.35, 1.95
    for k, o in enumerate((0.3, 0.19, 0.08)): p.panel(F, arc([(-w / 2 - o, -h / 2), (w / 2 + o, -h / 2), (w / 2 + o, h / 2 + o), (-w / 2 - o, h / 2 + o)], 0.02), [[(-w / 2 - o + 0.12, -h / 2 + 0.001), (w / 2 + o - 0.12, -h / 2 + 0.001), (w / 2 + o - 0.12, h / 2 + o - 0.12), (-w / 2 - o + 0.12, h / 2 + o - 0.12)]], 0.07 + k * 0.05, "plaster", 0.014, 3)
    fbox(p, F, 0, 0, 0.045, (w, h, 0.09), "plank", 0); [fbox(p, F, -w / 2 + (i + 0.5) * w / 9, 0.1, 0.1, (0.05, h - 0.25, 0.03), "beam", 0.004) for i in range(9)]; [fbox(p, F, 0, v, 0.118, (w, 0.07, 0.024), "beam", 0.004) for v in (-h / 2 + 0.12, 0.0, h / 2 - 0.08)]; fbox(f, F, 0.45, -0.1, 0.14, (0.12, 0.16, 0.05), "ink", 0.01); f.tube([F.at(0.41, -0.03, 0.14), F.at(0.41, 0.06, 0.14), F.at(0.49, 0.06, 0.14), F.at(0.49, -0.03, 0.14)], 0.01, "ink", 8)
    slope(p, -2.25, 0.45, D / 2 + 1.05, 2.72, D / 2 + 0.02, 3.12); [p.prism([(D / 2, 2.45), (D / 2, 2.6), (D / 2 + 0.85, 2.7), (D / 2 + 0.85, 2.6)], x - 0.05, x + 0.05, "beam", bevel=0.006) for x in (-1.95, 0.15)]
    pad(p, (-0.9, D / 2 + 0.5, 0.26), (1.7, 0.42, 0.3), "stone", 0.05, 0.006, n=6); pad(p, (-0.9, D / 2 + 0.85, 0.13), (1.9, 0.4, 0.2), "stone", 0.05, 0.006, n=6)
    # 妻の家紋がわりの丸
    for s in (-1, 1): p.lathe([(0, 0.34), (0.05, 0.34), (0.07, 0.31), (0.05, 0.28), (0.04, 0.02)], (s * W / 2 + s * 0.055, 0, z1 + 0.62), (s, 0, 0), "plaster", 40); words(p, side(s * (W / 2 + 0.1), s, 0, z1 + 0.62), "里", 0, 0, 0.34, "ink", c=0.0)
    for i in range(3): p.lathe([(0, 0.17), (0.02, 0.19), (0.38, 0.23), (0.4, 0.23), (0.4, 0.2), (0.35, 0.19)], (2.0 + i * 0.3 - (i // 2) * 0.45, D / 2 + 0.5 + (i // 2) * 0.35, 0.08), (0, 0, 1), "pot", 26)

def shrine():
    p = new("shrine"); f = p.f
    # 石の台：積んだ切石と段
    for r, (w, d, z) in enumerate(((2.0, 1.8, 0.1), (1.9, 1.7, 0.3))):
        for s in (-1, 1):
            for k in range(4): p.box((-w / 2 + w * (k + 0.5) / 4 + RND.uniform(-0.01, 0.01), s * (d / 2 - 0.16), z), (w / 4 - 0.012, 0.34, 0.2), "stone", 0.03); p.box((s * (w / 2 - 0.17), (-0.5 + (k + 0.5) / 4) * (d - 0.7), z), (0.34, (d - 0.7) / 4 - 0.012, 0.2), "stone", 0.03)
    p.box((0, 0, 0.36), (1.7, 1.5, 0.1), "stone", 0.03); p.box((0, 0, 0.55), (1.35, 1.15, 0.3), "stone", 0.04); p.box((0, 0.72, 0.5), (0.7, 0.24, 0.14), "stone", 0.03); p.box((0, 1.05, 0.15), (0.9, 0.34, 0.24), "stone", 0.04)
    # 社：板壁、柱、格子の扉、縁と高欄
    p.box((0, -0.05, 0.74), (1.16, 1.0, 0.05), "cedar_wall", 0.006); p.box((0, -0.05, 1.2), (0.84, 0.68, 0.86), "cedar_wall", 0.006)
    for s in (-1, 1): [p.box((s * 0.425, -0.32 + k * 0.11, 1.2), (0.012, 0.1, 0.84), "cedar_wall", 0.003, None, 1) for k in range(6)]
    for x in (-0.42, 0.42):
        for y in (-0.4, 0.32): p.cyl((x, y, 0.76), (x, y, 1.66), 0.042, "vermilion", n=14); p.box((x, y, 1.62), (0.13, 0.13, 0.05), "vermilion", 0.008)
    for z in (1.56, 0.82): p.box((0, 0.33, z), (0.94, 0.05, 0.07), "vermilion", 0.006); p.box((0, -0.41, z), (0.94, 0.05, 0.07), "vermilion", 0.006)
    p.box((0, 0.297, 1.18), (0.74, 0.01, 0.66), "shoji", 0)
    for k in range(9): p.box((-0.35 + k * 0.0875, 0.312, 1.18), (0.014, 0.02, 0.66), "beam", 0.002)
    for k in range(7): p.box((0, 0.312, 0.9 + k * 0.094), (0.74, 0.016, 0.012), "beam", 0.002)
    p.box((0, 0.33, 1.18), (0.04, 0.02, 0.68), "beam", 0.003); f.box((0.05, 0.345, 1.16), (0.03, 0.02, 0.05), "copper", 0.004)
    for s in (-1, 1): p.tube([(s * 0.55, -0.5, 0.94), (s * 0.55, 0.44, 0.94)], 0.014, "vermilion", 8, False); [p.cyl((s * 0.55, y, 0.76), (s * 0.55, y, 0.94), 0.016, "vermilion", n=8) for y in (-0.5, 0.0, 0.42)]; p.lathe([(0, 0.02), (0.02, 0.026), (0.05, 0.02), (0.07, 0.004)], (s * 0.55, 0.42, 0.94), (0, 0, 1), "copper", 10)
    slope(p, -0.85, 0.85, 0.85, 1.55, -0.05, 2.1, gap=0.2); slope(p, -0.85, 0.85, -0.75, 1.62, -0.05, 2.1, gap=0.2)
    p.box((0, -0.05, 2.12), (1.8, 0.2, 0.12), "kawara", 0.02); p.cyl((-0.95, -0.05, 2.2), (0.95, -0.05, 2.2), 0.055, "kawara", n=14)
    for x in (-0.8, 0.8):
        for s in (-1, 1): p.box((x, -0.05 + s * 0.16, 2.38), (0.05, 0.62, 0.07), "beam", 0.006, (s * 52, 0, 0))
    for x in (-0.4, 0, 0.4): p.cyl((x, -0.19, 2.29), (x, 0.09, 2.29), 0.045, "beam", n=12)
    # しめ縄と紙垂、鈴の緒、さい銭箱、灯籠
    rope = [Vector((x, 0.45 - 0.0 * x, 1.52 - 0.1 * (1 - (x / 0.5) ** 2))) for x in [-0.5 + k * 0.05 for k in range(21)]]
    for q in range(2): p.tube([v + Vector((0, math.cos(k * 1.3 + q * math.pi) * 0.016, math.sin(k * 1.3 + q * math.pi) * 0.016)) for k, v in enumerate(rope)], 0.02, "straw", 7, False)
    for x in (-0.3, 0.0, 0.3):
        for k in range(4): p.box((x + 0.022 * (-1) ** k, 0.465, 1.4 - k * 0.055 + 0.02 * abs(x)), (0.05, 0.003, 0.06), "cloth_w", 0, (0, 14 * (-1) ** k, 0))
    p.box((0, 0.56, 0.72), (0.5, 0.22, 0.2), "cedar_wall", 0.01); [p.box((-0.2 + k * 0.067, 0.56, 0.825), (0.03, 0.2, 0.02), "cedar_wall", 0.004) for k in range(7)]
    for s in (-1, 1):
        c = Vector((s * 1.25, 1.5, 0)); p.lathe([(0, 0.24), (0.1, 0.24), (0.12, 0.18), (0.18, 0.12), (0.7, 0.095), (0.74, 0.13), (0.8, 0.2), (0.88, 0.21)], c, (0, 0, 1), "stone", 6, 0.01); p.box(c + Vector((0, 0, 1.01)), (0.24, 0.24, 0.26), "stone", 0.012); [p.box(c + Vector((x, y, 1.01)), (0.13 if y == 0 else 0.13, 0.13, 0.15), "ink", 0.004) for x, y in ((0, 0.06), (0, -0.06), (0.06, 0), (-0.06, 0))]; p.lathe([(0, 0.34), (0.05, 0.35), (0.1, 0.22), (0.2, 0.09), (0.22, 0.05), (0.26, 0.075), (0.32, 0.06), (0.37, 0.01)], c + Vector((0, 0, 1.13)), (0, 0, 1), "stone", 6, 0.01)
    # 鳥居：転びのある柱、反りのある笠木、くさび、額
    for x in (-0.95, 0.95): p.cyl((x, 2.3, 0), (x * 0.94, 2.3, 2.25), 0.085, "vermilion", 0.078, n=20); p.lathe([(0, 0.15), (0.05, 0.15), (0.08, 0.125), (0.3, 0.115), (0.32, 0.1)], (x, 2.3, 0), (0, 0, 1), "ink", 22); p.box((x * 0.95 + math.copysign(0.13, x), 2.3, 1.95), (0.1, 0.05, 0.05), "vermilion", 0.006, (0, 10 if x > 0 else -10, 0))
    p.box((0, 2.3, 1.85), (2.35, 0.08, 0.15), "vermilion", 0.008)
    for a, z0, h, w, m, e in ((1.35, 2.2, 0.14, 0.14, "vermilion", 0.03), (1.47, 2.34, 0.1, 0.22, "ink", 0.05)):
        up = lambda x: 0.1 * (abs(x) / 1.4) ** 2.4; xs = [-a + 2 * a * k / 16 for k in range(17)]; p.prism([(x, z0 + up(x)) for x in xs] + [(x + (e if x > 0 else -e if x < 0 else 0) * 1.0, z0 + h + up(x)) for x in xs[::-1]], 2.3 - w / 2, 2.3 + w / 2, m, axis="y", bevel=0.008)
    p.box((0, 2.36, 2.06), (0.24, 0.05, 0.32), "ink", 0.012); p.box((0, 2.39, 2.06), (0.17, 0.012, 0.25), "cutwood", 0.004); words(p, front(2.397, 1, 0, 2.06), "山\n神", 0, 0, 0.1, "ink")

def busstop():
    p = new("busstop"); f = p.f
    p.box((0, 0, 0.06), (3.4, 1.9, 0.12), "concrete", 0.015)
    for x in (-1.45, 1.45):
        for y in (-0.7, 0.62): p.box((x, y, 1.2), (0.12, 0.12, 2.2), "beam", 0.01); p.box((x, y, 0.16), (0.2, 0.2, 0.1), "stone", 0.02)
        p.box((x, -0.04, 2.24), (0.1, 1.5, 0.12), "beam", 0.008); p.box((x, 0.42, 2.02), (0.06, 0.05, 0.5), "beam", 0.006, (-45, 0, 0))
    for y, z in ((-0.7, 2.4), (0.62, 2.22)): p.box((0, y, z), (3.5, 0.1, 0.12), "beam", 0.008)
    n = 17
    for k in range(n): p.box((-1.4 + 2.8 * (k + 0.5) / n, -0.72 + RND.uniform(-0.003, 0.003), 1.22), (2.8 / n - 0.008, 0.024, 2.05), "cedar_wall" if RND.random() < 0.75 else "plank", 0.004, None, 1)
    for x in (-1.47, 1.47):
        for k in range(7): p.box((x, -0.62 + k * 0.17, 0.75), (0.024, 0.162, 1.1), "cedar_wall" if RND.random() < 0.75 else "plank", 0.004, None, 1)
        for z in (0.3, 1.24): p.box((x, -0.1, z), (0.05, 1.2, 0.07), "beam", 0.004)
    slope(p, -1.95, 1.95, 1.15, 2.2, -1.0, 2.62, "tin", ribs=False)
    for k in range(4): p.box((0, -0.58 + k * 0.105, 0.52), (2.6, 0.095, 0.035), "cedar_wall", 0.008)
    for x in (-1.0, 0, 1.0): p.box((x, -0.42, 0.3), (0.07, 0.36, 0.4), "beam", 0.008)
    [p.box((x, -0.42 + y, 0.56), (0.36, 0.34, 0.05), m, 0.025, seg=3) for x, y, m in ((-0.7, 0, "green"), (0.55, 0.01, "persimmon"))]
    # 時刻表、貼り紙、灯り
    K = front(-0.7, 1, 0, 1.55); fbox(p, K, 0.55, 0, 0.012, (0.66, 0.5, 0.024), "sash", 0.004); fbox(p, K, 0.55, 0, 0.026, (0.61, 0.45, 0.003), "paper", 0); words(p, K, "時 刻 表", 0.55, 0.17, 0.055, "ink", c=0.029)
    for i in range(6): words(p, K, ("6 40", "8 15", "10 30", "13 05", "15 50", "17 45")[i], 0.55 + (-0.16 if i < 3 else 0.14), 0.07 - (i % 3) * 0.1, 0.045, "ink", c=0.029); fbox(f, K, 0.55, 0.115 - (i % 3) * 0.1, 0.0285, (0.56, 0.002, 0.0005), "ink", 0)
    fbox(p, K, -0.35, 0.03, 0.004, (0.36, 0.5, 0.003), "paper", 0, spin=0.03); words(p, K, "里まつり", -0.35, 0.18, 0.07, "signred", c=0.007); words(p, K, "八月十五日\n神社の境内", -0.35, 0.02, 0.035, "ink", c=0.007); f.cyl(K.at(-0.35, -0.12, 0.006), K.at(-0.35, -0.12, 0.007), 0.06, "persimmon", n=20)
    p.lathe([(0, 0.03), (0.03, 0.12), (0.05, 0.13), (0.055, 0.12)], (0, 0.0, 2.36), (0, 0, -1), "white", 20); p.ball((0, 0, 2.29), 0.04, "lamp", n=12)
    p.lathe([(0, 0.13), (0.28, 0.15), (0.28, 0.14), (0.02, 0.12)], (1.2, 0.2, 0.12), (0, 0, 1), "galva", 20)
    # 停留所の標識
    c = Vector((2.2, 0.75, 0)); p.lathe([(0, 0.27), (0.07, 0.27), (0.11, 0.22), (0.12, 0.04)], c, (0, 0, 1), "concrete", 26); p.cyl(c + Vector((0, 0, 0.1)), c + Vector((0, 0, 2.55)), 0.028, "galva", n=14); p.lathe([(-0.014, 0.27), (-0.014, 0.278), (0.014, 0.278), (0.014, 0.27)], c + Vector((0, 0.04, 2.3)), (0, 1, 0), "galva", 36); p.lathe([(-0.012, 0.268), (0.0145, 0.268)], c + Vector((0, 0.04, 2.3)), (0, 1, 0), "persimmon", 36); p.lathe([(0.0145, 0.19), (0.016, 0.19)], c + Vector((0, 0.04, 2.3)), (0, 1, 0), "cream", 32)
    S = front(0.806, 1, 2.2, 2.3); words(p, S, "バス", 0, 0.03, 0.15, "persimmon", c=0.002); words(p, S, "里道", 0, -0.09, 0.06, "ink", c=0.002); fbox(p, front(0.78, 1, 2.2, 1.78), 0, 0, 0.0, (0.44, 0.17, 0.014), "white", 0.006); words(p, front(0.788, 1, 2.2, 1.78), "峠口", 0, 0, 0.11, "ink"); fbox(p, front(0.78, 1, 2.2, 1.35), 0, 0, 0.0, (0.4, 0.5, 0.03), "sash", 0.006); fbox(p, front(0.78, 1, 2.2, 1.35), 0, 0, 0.0165, (0.35, 0.45, 0.002), "paper", 0); [fbox(f, front(0.78, 1, 2.2, 1.35), 0, 0.17 - k * 0.055, 0.018, (0.3, 0.003 if k % 2 else 0.018, 0.0005), "ink", 0) for k in range(7)]
    for z in (1.78, 1.2, 1.5): f.tube([c + Vector((-0.035, 0.0, z)), c + Vector((0, -0.04, z)), c + Vector((0.035, 0, z))], 0.006, "galva", 5); p.bolts([c + Vector((q * 0.05, 0.045, z)) for q in (-1, 1)], (0, 1, 0), 0.008, "steel")

# ---------------------------------------------------------------- 乗り物
def wheel(p, name, x, y, r, w):
    q = Part(name, (x, y, r), p); s = 1 if x > 0 else -1; o = (x, y, r); f = q.f
    q.lathe([(-w / 2, r * 0.6), (-w / 2 - 0.004, r * 0.8), (-w * 0.47, r * 0.93), (-w * 0.38, r * 0.99), (0, r), (w * 0.38, r * 0.99), (w * 0.47, r * 0.93), (w / 2 + 0.004, r * 0.8), (w / 2, r * 0.6)], o, (s, 0, 0), "rubber", 44)
    for k in (-0.27, -0.09, 0.09, 0.27): f.lathe([(k * w - 0.006, r * 0.985), (k * w - 0.006, r + 0.002), (k * w + 0.006, r + 0.002), (k * w + 0.006, r * 0.985)], o, (1, 0, 0), "ink", 44)
    f.batch(lambda t: bmesh.ops.create_cube(t, size=1), [Matrix.Translation((x + e * w * 0.42, y + math.cos(a) * r * 0.965, r + math.sin(a) * r * 0.965)) @ Matrix.Rotation(a, 4, "X") @ Matrix.Rotation(e * 0.5, 4, "Y") @ Matrix.Diagonal((w * 0.18, 0.006, 0.02, 1)) for e in (-1, 1) for a in [k * math.tau / 54 for k in range(54)]], "ink")
    # ホイール：縁、深い皿、丸い抜き穴、ナット、はみ出たハブ
    q.lathe([(w * 0.1, r * 0.61), (w * 0.47, r * 0.61), (w * 0.49, r * 0.585), (w * 0.44, r * 0.56), (w * 0.2, r * 0.54), (w * 0.12, r * 0.46), (w * 0.22, r * 0.36), (w * 0.24, r * 0.2)], o, (s, 0, 0), "galva", 36); q.lathe([(w * 0.2, r * 0.17), (w * 0.44, r * 0.15), (w * 0.47, r * 0.11), (w * 0.47, 0.01)], o, (s, 0, 0), "dark", 24)
    P = lambda a, k, d: (x + s * w * d, y + math.cos(a) * r * k, r + math.sin(a) * r * k)
    f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=True, segments=14, radius1=r * 0.062, radius2=r * 0.062, depth=0.01), [Matrix.Translation(P(k * math.tau / 10, 0.415, 0.165)) @ Matrix.Rotation(math.pi / 2, 4, "Y") for k in range(10)], "ink"); q.bolts([P(k * math.tau / 6 + 0.2, 0.265, 0.235) for k in range(6)], (s, 0, 0), r * 0.045, "steel")

def arch(ys, r, z0, y0, y1, ztop):
    """車輪の切り欠きのある横から見た輪郭。"""
    pts = [(y1, z0)]
    for y in sorted(ys, reverse=True): pts += [(y + r, z0)] + [(y + math.cos(a) * r, max(z0, 0.42 + math.sin(a) * r)) for a in [math.pi * k / 16 for k in range(1, 16)]] + [(y - r, z0)]
    return pts + [(y0, z0), (y0, ztop), (y1, ztop)]

def bus():
    """里を走る小さな路線バス。長さ7m。"""
    p = new("bus"); f = p.f; HW, Y0, Y1 = 1.05, -3.5, 3.5; ys = (2.3, -2.1); prof = arch(ys, 0.5, 0.36, Y0 + 0.1, Y1 - 0.1, 1.15)
    for s in (-1, 1):
        p.prism(prof, s * HW - 0.04, s * HW + 0.05, "persimmon", bevel=0.008); S = side(s * (HW + 0.05), s, 0, 0)
        p.box((s * HW, 0, 1.22), (0.112, 6.86, 0.14), "cream", 0.012); fbox(p, S, 0, 1.12, 0.006, (6.8, 0.09, 0.012), "cream", 0.003); fbox(p, S, 0, 1.055, 0.004, (6.8, 0.014, 0.01), "sash", 0.002); fbox(p, S, 0, 0.385, 0.006, (3.3, 0.03, 0.02), "sash", 0.004)
        # 板の継ぎ目とリベット、点検口、車輪のまわりのゴム
        for y in (-3.15, -1.45, -0.6, 0.25, 1.6, 3.0): fbox(f, S, s * y, 0.74, 0.0006, (0.005, 0.62, 0.0012), "ink", 0)
        f.batch(lambda t: bmesh.ops.create_icosphere(t, subdivisions=1, radius=0.005), [Matrix.Translation(S.at(s * (y + e), 0.44 + k * 0.06, 0.001)) for y in (-1.45, -0.6, 0.25, 1.6) for e in (-0.02, 0.02) for k in range(11)], "persimmon")
        for y in ys: f.tube([(s * (HW + 0.05), y + math.cos(a) * 0.51, 0.42 + math.sin(a) * 0.51) for a in [-0.12 + (math.pi + 0.24) * k / 20 for k in range(21)]], 0.014, "rubber", 7, False)
        for y, w in ((-0.15, 0.6), (0.92, 0.5)) if s > 0 else ((-0.15, 0.6),): door(p, Face(S.at(s * y, 0.62), S.u, S.v), w, 0.34, "persimmon", 0, None, True, 0.008)
        door(p, Face(S.at(s * -3.1, 0.78), S.u, S.v), 0.42, 0.46, "persimmon", 8, None, False, 0.01); f.box((s * (HW + 0.056), 2.95, 1.0), (0.02, 0.12, 0.05), "amber", 0.006); f.box((s * (HW + 0.054), -1.2, 0.5), (0.012, 0.09, 0.04), "amber", 0.004)
    p.box((0, 0, 0.5), (2.0, 6.7, 0.16), "dark", 0.01); p.box((0, 0, 0.62), (2.02, 6.8, 0.05), "cedar_wall", 0)
    # 床下：軸、ばね、燃料のタンク、排気
    for y in ys: p.cyl((-0.85, y, 0.42), (0.85, y, 0.42), 0.055, "dark", n=14); [f.tube([(s * 0.72, y - 0.55, 0.5), (s * 0.72, y, 0.36), (s * 0.72, y + 0.55, 0.5)], 0.03, "dark", 6) for s in (-1, 1)]
    p.lathe([(-0.12, 0.08), (-0.08, 0.17), (0.08, 0.17), (0.12, 0.08)], (0.1, -2.1, 0.42), (0, 1, 0), "dark", 20); p.box((0.6, 0.6, 0.36), (0.5, 0.9, 0.26), "dark", 0.04); p.tube([(-0.3, -1.4, 0.33), (-0.3, -2.8, 0.33), (-0.55, -3.52, 0.32)], 0.04, "worn", 10)
    # 屋根：丸い肩、雨どい、空調、換気口、車幅灯
    p.box((0, 0, 2.62), (2.2, 7.06, 0.3), "cream", 0.13, seg=5); [p.tube([(s * 1.1, -3.4, 2.53), (s * 1.1, 3.4, 2.53)], 0.014, "sash", 6, False) for s in (-1, 1)]
    p.box((0, -0.8, 2.86), (1.5, 2.0, 0.2), "white", 0.07, seg=3); [p.lathe([(0, 0.24), (0.02, 0.24), (0.02, 0.22), (0.0, 0.21)], (0, -1.25 + k * 0.9, 2.96), (0, 0, 1), "dark", 28) for k in range(2)]; [mesh_grille(p, top(2.958, 0, -1.25 + k * 0.9), 0.3, 0.3, 0.03) for k in range(2)]; [louvres(p, Face((s * 0.752, -0.8, 2.86), (0, s, 0), (0, 0, 1)), 1.5, 0.08, 3) for s in (-1, 1)]
    for y in (1.2, 2.3): p.box((0, y, 2.8), (0.6, 0.6, 0.09), "white", 0.03, seg=3); f.box((0, y, 2.85), (0.48, 0.48, 0.012), "cream", 0.004)
    for s in (-1, 1):
        for x in (-0.92, 0.92): f.lathe([(0, 0.03), (0.03, 0.028), (0.045, 0.01)], (x, s * 3.36, 2.75), (0, 0, 1), "amber" if s > 0 else "red", 12)
    # 窓：黒いゴムの縁、上の引き違い、柱
    for s in (-1, 1):
        S = side(s * (HW + 0.012), s, 0, 0)
        for y in (-3.36, -2.1, -0.85, 0.4, 1.65, 2.55, 3.36): p.box((s * HW, y, 1.9), (0.1, 0.13, 1.3), "cream", 0.015)
        p.box((s * HW, 0, 2.5), (0.112, 6.86, 0.12), "cream", 0.012)
        for a, b in ((-3.29, -2.17), (-2.03, -0.92), (-0.78, 0.33), (0.47, 1.58), (1.72, 2.48), (2.62, 3.29)):
            c, w = s * (a + b) / 2, b - a; p.box((s * (HW - 0.004), (a + b) / 2, 1.87), (0.012, w, 1.18), "window", 0)
            for u, v, x, z in ((0, 1.29, w, 0.03), (0, 2.44, w, 0.03), (-w / 2, 1.865, 0.03, 1.18), (w / 2, 1.865, 0.03, 1.18)): fbox(p, S, c + u, v, 0.016, (x + (0.03 if z == 0.03 else 0), z, 0.05), "rubber", 0.008, 2)
            if w > 0.9: fbox(p, S, c, 2.1, 0.006, (w, 0.03, 0.02), "sash", 0.002); fbox(p, S, c, 2.27, 0.004, (0.025, 0.32, 0.018), "sash", 0.002); [fbox(f, S, c + q * 0.05, 2.2, 0.018, (0.012, 0.04, 0.012), "dark", 0.002) for q in (-1, 1)]
    S = side(-(HW + 0.06), -1, 0, 0); fbox(p, S, 1.25, 2.28, 0.01, (0.85, 0.2, 0.03), "ink", 0.006); words(p, S, "里・峠口・里山", 1.25, 2.28, 0.11, "lamp", 0.75, 0.027)
    [words(p, side(s * (HW + 0.05), s, 0, 0), "さとみち交通", s * (-0.15 if s < 0 else -0.15), 0.94, 0.13, "cream", c=0.003) for s in (-1, 1)]
    # 前と後ろ
    for s in (-1, 1):
        y = s * 3.45; E = front(s * 3.5, s, 0, 0)
        p.box((0, y, 0.75), (2.2, 0.13, 0.82), "persimmon", 0.06, seg=4); p.box((0, y, 1.22), (2.2, 0.13, 0.15), "cream", 0.05, seg=3); p.box((0, y - s * 0.02, 1.9), (1.98, 0.03, 1.22), "window", 0)
        for x in (-1.03, 1.03): p.box((x, y - s * 0.01, 1.88), (0.12, 0.14, 1.32), "cream", 0.05, seg=3)
        for a, b, w, h in ((0, 1.31, 1.98, 0.035), (0, 2.4, 1.98, 0.035)): fbox(p, E, a, b, -0.03, (w, h, 0.06), "rubber", 0.01)
        p.box((0, y + s * 0.045, 0.43), (2.16, 0.14, 0.2), "cream" if s > 0 else "dark", 0.05, seg=4); fbox(f, E, 0, 0.43, 0.066, (1.9, 0.03, 0.012), "rubber", 0.004); fbox(p, E, 0, 0.47, 0.075, (0.44, 0.22, 0.008), "white", 0.004); words(p, E, "里 200\nみ 10-23", 0, 0.47, 0.07, "green", 0.36, 0.08); p.bolts([E.at(q * 0.13, 0.555, 0.079) for q in (-1, 1)], E.n, 0.007, "steel")
        p.box((0, y + s * 0.02, 2.55), (1.5, 0.1, 0.26), "dark", 0.03); fbox(p, E, 0, 2.55, 0.022, (1.36, 0.18, 0.006), "ink", 0.002); words(p, E, "里 山" if s > 0 else "里道バス", 0.12 if s > 0 else 0, 2.55, 0.15, "lamp", c=0.026)
        if s > 0: words(p, E, "1", -0.52, 2.55, 0.16, "amber", c=0.026)
        for x in (-0.8, 0.8):
            if s > 0:
                fbox(p, E, -x, 0.86, 0.004, (0.5, 0.27, 0.02), "galva", 0.02, 2)
                for q in (-1, 1): c = E.at(-x + q * 0.11, 0.86, 0.012); p.lathe([(0, 0.098), (0.018, 0.1), (0.022, 0.088), (0.01, 0.084), (-0.0, 0.05)], c, E.n, "chrome", 26); p.cyl(c + E.n * 0.004, c + E.n * 0.012, 0.082, "lamp", n=24)
                fbox(p, E, -x, 0.64, 0.01, (0.4, 0.07, 0.02), "amber", 0.008); c = E.at(-x * 0.86, 0.43, 0.07); p.lathe([(0, 0.055), (0.012, 0.055), (0.013, 0.045), (0.006, 0.043)], c, E.n, "chrome", 18); p.cyl(c, c + E.n * 0.006, 0.043, "lamp", n=16)
            else:
                for k, m in enumerate(("amber", "red", "white")): c = E.at(x * 1.06, 1.05 - k * 0.17, 0.0); p.lathe([(0, 0.075), (0.02, 0.075), (0.022, 0.066), (0.012, 0.064)], c, E.n, "chrome", 22); p.lathe([(0.0, 0.064), (0.018, 0.06), (0.024, 0.02)], c, E.n, m, 20)
                fbox(f, E, x * 0.98, 0.56, 0.004, (0.14, 0.05, 0.008), "red", 0.002)
    louvres(p, front(3.514, 1, 0, 0.86), 0.7, 0.2, 5); louvres(p, front(-3.514, -1, 0, 0.86), 1.2, 0.34, 9); fbox(p, front(3.5, 1, 0, 1.9), 0, 0, -0.005, (0.045, 1.1, 0.03), "rubber", 0.008)
    # ワイパー2本、鏡、日よけ
    for x in (-0.42, 0.42): a = Vector((x + 0.2, 3.52, 1.3)); b = Vector((x - 0.16, 3.5, 1.72)); f.cyl(a - Vector((0, 0.03, 0)), a + Vector((0, 0.016, 0)), 0.018, "dark", n=12); f.tube([a, a.lerp(b, 0.5) + Vector((0, 0.02, 0)), b], 0.007, "dark", 6); f.box(b, (0.6, 0.012, 0.018), "ink", 0.003, (0, 38, 0))
    for s in (-1, 1):
        p.tube([(s * 1.05, 3.3, 2.5), (s * 1.28, 3.7, 2.46), (s * 1.31, 3.8, 2.3), (s * 1.31, 3.8, 1.8)], 0.015, "dark", 8); p.box((s * 1.31, 3.76, 2.06), (0.21, 0.06, 0.36), "dark", 0.03, (0, 0, -s * 10), 3); f.box((s * 1.314, 3.728, 2.06), (0.18, 0.004, 0.32), "mirror", 0.001, (0, 0, -s * 10)); p.box((s * 1.31, 3.77, 1.78), (0.17, 0.05, 0.13), "dark", 0.022, (0, 0, -s * 10), 3)
    # 乗降口（左）：折り戸、ゴムの合わせ目、手すり、踏み段
    p.box((-HW - 0.03, 1.02, 1.4), (0.05, 1.08, 2.02), "ink", 0.006); D = side(-HW - 0.052, -1, 1.02, 1.42)
    for q in (-1, 1):
        for a, b, w, h in ((0, 0.92, 0.48, 0.06), (0, -0.92, 0.48, 0.1), (-0.22, 0, 0.045, 1.9), (0.22, 0, 0.045, 1.9), (0, -0.3, 0.44, 0.045)): fbox(p, D, q * 0.255 + a, b, 0.008, (w, h, 0.03), "dark", 0.004)
        fbox(p, D, q * 0.255, 0.3, 0.006, (0.42, 1.18, 0.01), "window", 0); fbox(p, D, q * 0.255, -0.6, 0.006, (0.42, 0.52, 0.01), "window", 0); f.tube([D.at(q * 0.12, -0.4, 0.02), D.at(q * 0.12, -0.38, 0.055), D.at(q * 0.12, 0.2, 0.055), D.at(q * 0.12, 0.22, 0.02)], 0.011, "stripe", 7)
    fbox(p, D, 0, 0, 0.02, (0.03, 1.94, 0.03), "rubber", 0.006); words(p, D, "入口", -0.255, 0.7, 0.08, "cloth_w", c=0.014); ribs_plate(p, top(0.42, -1.0, 1.02), 0.24, 0.96, "worn")
    # 車内：座席、つり革、握り棒、運転席
    for i in range(6):
        for x in (-0.72, 0.72):
            if x < 0 and i >= 4: continue
            y = -2.8 + i * 0.85; p.box((x, y, 1.0), (0.46, 0.42, 0.12), "green", 0.04, seg=3); p.box((x, y - 0.21, 1.32), (0.46, 0.09, 0.62), "green", 0.04, (-8, 0, 0), 3); p.box((x, y - 0.26, 1.56), (0.44, 0.1, 0.16), "cloth_w", 0.03, (-8, 0, 0)); f.tube([(x - 0.2, y - 0.26, 1.6), (x - 0.18, y - 0.29, 1.7), (x + 0.18, y - 0.29, 1.7), (x + 0.2, y - 0.26, 1.6)], 0.012, "stripe", 7); p.box((x, y, 0.8), (0.36, 0.3, 0.3), "dark", 0.02)
    for s in (-1, 1):
        f.cyl((s * 0.4, -3.0, 2.32), (s * 0.4, 2.0, 2.32), 0.014, "stripe", n=8)
        for k in range(9): y = -2.6 + k * 0.5; f.box((s * 0.4, y, 2.2), (0.006, 0.02, 0.22), "ink", 0); f.tube([(s * 0.4, y + math.cos(a) * 0.045, 2.05 + math.sin(a) * 0.045) for a in [i * math.tau / 10 for i in range(11)]], 0.007, "white", 6, False)
    for x, y in ((-0.45, 0.45), (0.45, 1.5), (0.45, -0.4)): f.cyl((x, y, 0.64), (x, y, 2.4), 0.016, "stripe", n=8)
    p.box((0.55, 2.35, 1.05), (0.48, 0.46, 0.12), "dark", 0.04, seg=3); p.box((0.55, 2.12, 1.4), (0.48, 0.1, 0.66), "dark", 0.04, (-8, 0, 0), 3); p.box((0.3, 3.18, 1.1), (1.4, 0.36, 0.3), "dark", 0.05, seg=3); p.lathe([(-0.012, 0.23), (0.012, 0.23), (0.014, 0.205), (-0.014, 0.205)], (0.55, 2.86, 1.34), (0, -0.35, 1), "rubber", 30); p.cyl((0.55, 3.05, 1.05), (0.55, 2.87, 1.33), 0.028, "dark", n=12); [f.cyl((0.55, 2.86, 1.34), Vector((0.55, 2.86, 1.34)) + Vector((math.cos(a), math.sin(a) * 0.94, math.sin(a) * 0.33)) * 0.21, 0.01, "dark", n=6) for a in (0.3, 2.84, -1.57)]; p.box((-0.05, 2.75, 0.95), (0.22, 0.26, 0.6), "white", 0.02)
    for i, y in enumerate(ys):
        for s in (-1, 1): wheel(p, f"wheel_{i}{'L' if s < 0 else 'R'}", s * 0.93, y, 0.42, 0.25)
    for i, x in enumerate((-0.82, 0.82)): e = Part(f"lamp_{i}", (x, 3.6, 0.86), p)

# ---------------------------------------------------------------- 小物
def reflector(p, at, d, m="amber", r=0.045):
    """丸い反射板。縁の輪と、細かい粒の面。"""
    a, d = Vector(at), Vector(d).normalized(); p.lathe([(-0.016, r * 0.9), (-0.012, r * 1.16), (0.006, r * 1.16), (0.008, r)], a, d, "dark", 20); p.lathe([(0.003, r), (0.006, r * 0.97), (0.008, 0.002)], a, d, m, 20)
    x = d.orthogonal().normalized(); y = d.cross(x); F = Face(a, x, y); p.f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=True, segments=6, radius1=r * 0.1, radius2=r * 0.03, depth=r * 0.06), [F.m(i * r * 0.22 + (j % 2) * r * 0.11, j * r * 0.19, 0.0085) for i in range(-4, 5) for j in range(-4, 5) if math.hypot(i * 0.22 + (j % 2) * 0.11, j * 0.19) < 0.88], m)

def smalls():
    p = new("guardrail")  # 長さ 4m、x の向き。2つ山の波形の板、継ぎ目の8本のボルト、支柱と受けの金具
    prof = [(-0.004, 0.515), (0.012, 0.52), (0.034, 0.545), (0.047, 0.565), (0.05, 0.59), (0.047, 0.615), (0.034, 0.635), (0.012, 0.655), (0.002, 0.672), (0.0, 0.69), (0.002, 0.708), (0.012, 0.725), (0.034, 0.745), (0.047, 0.765), (0.05, 0.79), (0.047, 0.815), (0.034, 0.835), (0.012, 0.86), (-0.004, 0.865)]
    p.prism(prof + [(y - 0.005, z) for y, z in prof[::-1]], -2.0, 2.0, "white", bevel=0); p.prism([(y + 0.004, z) for y, z in prof] + [(y - 0.001, z) for y, z in prof[::-1]], 1.84, 2.16, "white", bevel=0)
    p.bolts([(x, 0.012 + (0.006 if z == 0.69 else 0.026), z) for x in (1.9, 2.1) for z in (0.545, 0.655, 0.725, 0.835)], (0, 1, 0), 0.012, "galva")
    for x in (-1.0, 1.0):
        p.cyl((x, -0.12, -0.8), (x, -0.12, 0.88), 0.057, "white", n=22); p.lathe([(0, 0.06), (0.012, 0.06), (0.026, 0.045), (0.032, 0.006)], (x, -0.12, 0.88), (0, 0, 1), "white", 22); p.box((x, -0.035, 0.69), (0.07, 0.07, 0.008), "white", 0.002); p.box((x, -0.002, 0.69), (0.075, 0.006, 0.3), "white", 0.002)
        for q in (-1, 1): p.box((x + q * 0.036, -0.035, 0.69), (0.006, 0.07, 0.1), "white", 0.002)
        p.bolts([(x, 0.002, 0.69)], (0, 1, 0), 0.016, "galva"); p.bolts([(x, -0.178, 0.69)], (0, -1, 0), 0.013, "galva"); p.lathe([(0, 0.075), (0.012, 0.062)], (x, -0.12, 0.0), (0, 0, 1), "concrete", 18)
    reflector(p, (0, 0.05, 0.69), (0, 1, 0))
    p = new("pole"); f = p.f  # 電柱。先細りのコンクリートの柱に、腕金、碍子、変圧器、足場のボルト、街灯
    p.cyl((0, 0, -1), (0, 0, 9.6), 0.17, "concrete", 0.108, n=28); p.lathe([(0, 0.112), (0.03, 0.11), (0.05, 0.05)], (0, 0, 9.6), (0, 0, 1), "dark", 20); R = lambda z: 0.17 - (z + 1) * 0.00585
    def band(z, h=0.05, m="galva"): p.lathe([(0, R(z)), (0, R(z) + 0.007), (h, R(z) + 0.007), (h, R(z))], (0, 0, z), (0, 0, 1), m, 24); p.bolts([(q * (R(z) + 0.02), 0.0, z + h / 2) for q in (-1, 1)], (0, 1, 0), 0.012, "steel"); [f.box((q * (R(z) + 0.018), 0, z + h / 2), (0.03, 0.02, h), m, 0.003) for q in (-1, 1)]
    for z, w in ((9.1, 1.8), (8.3, 1.4)):
        p.box((0, 0.13, z), (w, 0.075, 0.075), "galva", 0.006); band(z - 0.025); [f.cyl((-w / 2 + 0.06 + k * 0.12, 0.092, z), (-w / 2 + 0.06 + k * 0.12, 0.0918, z), 0.012, "ink", n=10) for k in range(int(w / 0.12))]
        for s in (-1, 1): p.box((s * w * 0.21, 0.1, z - 0.2), (0.035, 0.008, 0.52), "galva", 0.002, (0, s * 44 if w > 1.5 else s * 38, 0)); p.f.box((s * w / 2, 0.13, z), (0.004, 0.07, 0.07), "ink", 0)
        band(z - 0.42, 0.04)
        for x in (-w / 2 + 0.1, 0.15, w / 2 - 0.1):
            p.lathe([(0, 0.022), (0.03, 0.026), (0.035, 0.05), (0.05, 0.062), (0.058, 0.055), (0.062, 0.032), (0.078, 0.03), (0.084, 0.048), (0.098, 0.058), (0.106, 0.05), (0.11, 0.03), (0.13, 0.028), (0.136, 0.044), (0.15, 0.05), (0.16, 0.042), (0.172, 0.03), (0.178, 0.02), (0.19, 0.026), (0.2, 0.024), (0.206, 0.008)], (x, 0.13, z + 0.045), (0, 0, 1), "white", 20); f.cyl((x, 0.13, z - 0.07), (x, 0.13, z + 0.05), 0.011, "steel", n=8); f.cyl((x, 0.13, z - 0.05), (x, 0.13, z - 0.036), 0.02, "steel", n=6); f.tube([(x - 0.035, 0.13, z + 0.22), (x, 0.09, z + 0.225), (x + 0.035, 0.13, z + 0.22), (x, 0.17, z + 0.215), (x - 0.03, 0.13, z + 0.22)], 0.004, "ink", 5)
    # 変圧器：放熱のひだ、つり耳、上下の口、配線
    c = Vector((0.44, 0.05, 6.9)); p.lathe([(0, 0.18), (0.03, 0.225), (0.7, 0.225), (0.72, 0.24), (0.75, 0.24), (0.77, 0.2), (0.82, 0.05)], c, (0, 0, 1), "galva", 30)
    p.batch(lambda t: bmesh.ops.create_cube(t, size=1), [Matrix.Translation(c + Vector((math.cos(a) * 0.25, math.sin(a) * 0.25, 0.36))) @ Matrix.Rotation(a, 4, "Z") @ Matrix.Diagonal((0.06, 0.008, 0.56, 1)) for a in [k * math.tau / 26 for k in range(26)] if abs(a - math.pi) > 0.5], "galva")
    for k, a in enumerate((0.6, 2.2, 3.9)): q = c + Vector((math.cos(a) * 0.12, math.sin(a) * 0.12, 0.78)); p.lathe([(0, 0.03), (0.02, 0.045), (0.04, 0.03), (0.06, 0.042), (0.08, 0.028), (0.1, 0.036), (0.12, 0.02), (0.16, 0.012)], q, (0, 0, 1), "white", 14); f.tube([q + Vector((0, 0, 0.16)), q + Vector((0.02, 0.05, 0.4)), (0.2 - k * 0.2, 0.16, 7.95), (0.15 + (k - 1) * 0.35, 0.13, 8.28)], 0.008, "ink", 6)
    for z in (7.0, 7.5): band(z, 0.06); p.box((0.2, 0.03, z + 0.03), (0.2, 0.09, 0.06), "galva", 0.006)
    words(p, front(0.302, 1, 0.44, 7.3), "20", 0, 0, 0.16, "ink"); [f.tube([c + Vector((0.1 * q, -0.2, 0.05)), c + Vector((0.12 * q, -0.24, -0.2)), (0.1, -0.16, 6.4), (0.05, -0.15, 5.8), (0.04, -0.16, 3.0)], 0.011, "ink", 6) for q in (-1, 0, 1)]
    # 引き込みの箱、足場のボルト、地面へ下りる線と保護の筒、番号の札、巻き付けの虎の縞
    p.box((0, -0.2, 5.6), (0.26, 0.16, 0.36), "galva", 0.02); band(5.5); band(5.7)
    for i in range(13): z = 2.2 + i * 0.4; s = (-1) ** i; f.cyl((s * R(z) * 0.9, 0, z), (s * (R(z) + 0.17), 0, z), 0.0095, "galva", n=8); f.cyl((s * (R(z) + 0.165), 0, z), (s * (R(z) + 0.178), 0, z), 0.018, "galva", n=6)
    p.tube([(-0.12, -0.13, -0.2), (-0.12, -0.13, 2.2)], 0.022, "dark", 9, False); f.tube([(-0.12, -0.13, 2.2), (-0.1, -0.11, 5.6)], 0.008, "ink", 6, False); [band(z, 0.03) for z in (0.5, 1.95)]
    p.lathe([(0, R(0.5) + 0.004), (0.7, R(1.2) + 0.004)], (0, 0, 0.75), (0, 0, 1), "stripe", 28); t = bmesh.new()
    for k in range(5):
        N = 14; z0 = 0.75 + k * 0.14
        for i in range(N):
            a, b = i * math.tau / N, (i + 1) * math.tau / N; g = lambda a, z: Vector((math.cos(a) * (R(z) + 0.0055), math.sin(a) * (R(z) + 0.0055), z)); u = lambda a: z0 + 0.07 * (a % (math.tau / 2)) / (math.tau / 2) if True else 0
            za, zb = z0 + 0.14 * i / N, z0 + 0.14 * (i + 1) / N; t.faces.new([t.verts.new(v) for v in (g(a, za), g(b, zb), g(b, min(zb + 0.07, 1.45)), g(a, min(za + 0.07, 1.45)))])
    bmesh.ops.remove_doubles(t, verts=t.verts, dist=1e-5); t.normal_update(); [fc.normal_flip() for fc in t.faces if fc.normal.dot(fc.calc_center_median() * Vector((1, 1, 0))) < 0]; p._take(t, "ink")
    p.box((0, 0.163, 2.0), (0.1, 0.012, 0.42), "white", 0.004); words(p, front(0.17, 1, 0, 2.0), "里\n山\n12", 0, 0, 0.075, "ink")
    p.tube([(0, 0.1, 5.3), (0, 0.6, 5.62), (0, 1.2, 5.75)], 0.021, "galva", 10); band(5.25); p.f.tube([(0, 0.12, 4.9), (0, 0.55, 5.55)], 0.011, "galva", 6, False)
    p.box((0, 1.5, 5.78), (0.17, 0.62, 0.07), "white", 0.03, (-4, 0, 0), 3); p.box((0, 1.52, 5.738), (0.13, 0.48, 0.02), "lamp", 0.006, (-4, 0, 0)); f.cyl((0, 1.28, 5.82), (0, 1.28, 5.86), 0.026, "dark", n=12)
    p = new("cone")  # 赤い三角コーン 高さ70cm と、黒いゴムの重し
    f = p.f; p.prism([(x * 0.2, y * 0.2) if q else (x * 0.2 - dx, y * 0.2 - dy) for x, y, dx, dy, q in ((1, -1, 0.03, 0, 0), (1, -1, 0, -0.03, 0), (1, 1, 0, 0.03, 0), (1, 1, 0.03, 0, 0), (-1, 1, -0.03, 0, 0), (-1, 1, 0, 0.03, 0), (-1, -1, 0, -0.03, 0), (-1, -1, -0.03, 0, 0))], 0.0, 0.05, "rubber", axis="z", bevel=0.008)
    p.lathe([(0.04, 0.175), (0.052, 0.176), (0.058, 0.172), (0.061, 0.15), (0.068, 0.139), (0.08, 0.134), (0.66, 0.0365), (0.695, 0.0325), (0.703, 0.028), (0.705, 0.02), (0.66, 0.018)], (0, 0, 0), (0, 0, 1), "conered", 40)
    # 用水路。原点は、壁の上端の高さで、水路の中心線の上（culvert）
    for name in ("culvert", "culvert_grate"):
        p = new(name); f = p.f  # 暗渠の口。前（y の正の向き）が土の中、後ろが水路
        t = bmesh.new(); N = 40; R = 0.36; C = -0.5; X, Z0, Z1 = 1.3, -1.05, 0.06  # 丸い穴のあいた壁
        ring = [t.verts.new((R * math.cos(a), 0.0, C + R * math.sin(a))) for a in [i * math.tau / N for i in range(N)]]
        box = []
        for i in range(N):
            c, s_ = math.cos(i * math.tau / N), math.sin(i * math.tau / N); k = min(X / abs(c) if abs(c) > 1e-6 else 1e9, ((Z1 - C) if s_ > 0 else (C - Z0)) / abs(s_) if abs(s_) > 1e-6 else 1e9); box.append(t.verts.new((c * k, 0.0, C + s_ * k)))
        for x, z in ((-X, Z0), (X, Z0), (X, Z1), (-X, Z1)): min(box, key=lambda v: (v.co.x - x) ** 2 + (v.co.z - z) ** 2).co = (x, 0, z)
        rows = [ring] + [[t.verts.new(a.co.lerp(b.co, k)) for a, b in zip(ring, box)] for k in (0.12, 0.3, 0.52, 0.76)] + [box]
        for a, b in zip(rows, rows[1:]):
            for i in range(N): t.faces.new((a[i], a[(i + 1) % N], b[(i + 1) % N], b[i]))
        bmesh.ops.recalc_face_normals(t, faces=t.faces); t.normal_update()
        if sum(q.normal.y for q in t.faces) > 0: bmesh.ops.reverse_faces(t, faces=t.faces)
        p._take(t, "flume")
        p.box((0, 0.29, 0.1), (2.66, 0.64, 0.12), "flume", 0.012); [p.box((s * 1.24, 0.3, -0.4), (0.12, 0.6, 1.0), "flume", 0.01) for s in (-1, 1)]; p.box((0, 0.72, -0.45), (2.5, 0.03, 1.0), "flume", 0)
        t = bmesh.new(); A = [[t.verts.new((r * math.cos(i * math.tau / N), y, C + r * math.sin(i * math.tau / N))) for i in range(N)] for y, r in ((-0.05, R + 0.045), (-0.05, R), (0.9, R))]
        for a, b in zip(A, A[1:]):
            for i in range(N): t.faces.new((a[i], a[(i + 1) % N], b[(i + 1) % N], b[i]))
        bmesh.ops.recalc_face_normals(t, faces=t.faces); q = max(t.faces, key=lambda g: g.calc_center_median().y); c = q.calc_center_median(); out = Vector((c.x, 0, c.z - C))
        if q.normal.dot(out) > 0: bmesh.ops.reverse_faces(t, faces=t.faces)
        p._take(t, "flume"); f.cyl((0, 0.66, C), (0, 0.662, C), R - 0.002, "rubber", n=32)
        if name.endswith("grate"):  # ごみよけの格子
            for i in range(13): x = -0.66 + i * 0.11; p.cyl((x, -0.42, -0.98), (x, -0.06, 0.06), 0.009, "worn", n=8)
            for z, y in ((-0.03, -0.09), (-0.5, -0.25)): p.box((0, y, z), (1.46, 0.02, 0.045), "worn", 0.003)
    p = new("weir")  # 角落とし。両わきの鉄の溝に、板を積む。原点は水面の高さ
    for k in range(4): p.box((0, 0, -0.075 - k * 0.125), (1.48, 0.05, 0.12), "plank", 0.006)
    for s in (-1, 1): p.box((s * 0.735, 0, -0.07), (0.03, 0.09, 0.92), "worn", 0.003)
    p = new("sluice"); f = p.f  # 水門。前が田。原点は壁の内側の面の上端
    for s in (-1, 1): p.box((s * 0.2, -0.015, 0.1), (0.04, 0.03, 1.0), "galva", 0.003)
    p.box((0, -0.015, 0.585), (0.48, 0.05, 0.05), "galva", 0.004); p.box((0, -0.012, -0.12), (0.37, 0.012, 0.42), "worn", 0.002); [p.box((0, -0.022, z), (0.37, 0.012, 0.03), "worn", 0.002) for z in (-0.02, -0.22)]
    p.cyl((0, -0.022, -0.02), (0, -0.022, 0.78), 0.011, "steel", n=10); p.f.tube([(0.11 * math.cos(i * math.tau / 20), -0.022 + 0.11 * math.sin(i * math.tau / 20), 0.7) for i in range(21)], 0.009, "vermilion", 8); [p.cyl((0, -0.022, 0.7), (0.105 * math.cos(a), -0.022 + 0.105 * math.sin(a), 0.7), 0.006, "vermilion", n=6) for a in (0.4, 2.5, 4.6)]; p.lathe([(0, 0.022), (0.04, 0.02)], (0, -0.022, 0.685), (0, 0, 1), "vermilion", 14)
    p.box((0, 0.35, -0.02), (0.5, 0.7, 0.07), "flume", 0.008); p.box((-0.22, 0.95, -0.05), (0.07, 0.6, 0.14), "flume", 0.006); p.box((0.22, 0.95, -0.05), (0.07, 0.6, 0.14), "flume", 0.006)
    p = new("plank_bridge"); f = p.f  # 足場板の橋。x の向きに渡る。原点は水路の中心で、壁の上端の高さ。後ろ側に単管の手すり
    for k, (y, r) in enumerate(((-0.135, 0.35), (0.13, -0.5))):
        p.box((0.02 * k, y, 0.021), (2.72, 0.24, 0.036), "plank", 0.004, rot=(0, 0, r)); [p.box((s * 1.33 + 0.02 * k, y + s * 1.33 * math.radians(r), 0.021), (0.05, 0.246, 0.041), "worn", 0.002, rot=(0, 0, r)) for s in (-1, 1)]
    for s in (-1, 1): p.cyl((s * 1.16, 0.31, -0.5), (s * 1.16, 0.31, 0.95), 0.0243, "galva", n=16); p.lathe([(0, 0.0243), (0.004, 0.0235), (0.004, 0.019), (-0.03, 0.018)], (s * 1.16, 0.31, 0.95), (0, 0, 1), "galva", 16)
    for z, d in ((0.88, 0.05), (0.46, 0.05)):
        p.cyl((-1.42, 0.31 - d, z), (1.42, 0.31 - d, z + 0.012), 0.0243, "galva", n=16)
        for s in (-1, 1): p.box((s * 1.16, 0.31 - d / 2, z), (0.06, 0.115, 0.062), "worn", 0.006); p.cyl((s * 1.16 + 0.045, 0.29, z), (s * 1.16 + 0.045, 0.24, z), 0.008, "worn", n=6)
    p = new("gauge")  # 量水標。壁の内側の面に付く。前が水路。原点は壁の上端
    p.box((0, 0.012, -0.42), (0.13, 0.024, 1.0), "plank", 0.003); p.box((0, 0.027, -0.42), (0.1, 0.006, 0.98), "white", 0.002)
    for k in range(48):
        z = -0.9 + k * 0.02; big = k % 5 == 0; ten = k // 5
        if k % 2 == 0: p.box((-0.034 + (0.012 if big else 0), 0.0308, z), (0.032 + (0.024 if big else 0), 0.0016, 0.02), "signred" if ten % 5 == 0 else "dark", 0)
    p = new("rungs"); f = p.f  # 足掛け。壁の内側の面。前が水路。原点は壁の上端
    for z in (-0.14, -0.42, -0.7): f.tube([(-0.16, -0.03, z), (-0.16, 0.1, z), (-0.15, 0.125, z), (0.15, 0.125, z), (0.16, 0.1, z), (0.16, -0.03, z)], 0.0105, "worn", 10); [p.cyl((s * 0.16, 0.0, z), (s * 0.16, 0.007, z), 0.021, "worn", n=12) for s in (-1, 1)]
    p = new("drain_pipe"); f = p.f  # 田の水を落とす塩ビ管。壁の内側の面から水路へ突き出す。前が水路
    f.lathe([(-0.2, 0.057), (0.13, 0.057), (0.131, 0.0555), (0.131, 0.0515), (0.12, 0.051), (-0.05, 0.051)], (0, 0, 0), (0, 1, -0.06), "vinyl", 28); f.cyl((0, -0.03, 0), (0, -0.028, 0), 0.052, "rubber", n=20); p.lathe([(0, 0.078), (0.006, 0.076), (0.012, 0.06)], (0, 0, 0), (0, 1, 0), "flume", 24)
    p = new("drain_box")  # 田の水尻のます。前が田。原点は地面の高さ
    for s in (-1, 1): p.box((s * 0.235, 0, -0.14), (0.07, 0.5, 0.42), "flume", 0.01); p.box((s * 0.19, 0.17, -0.12), (0.022, 0.05, 0.4), "worn", 0.002)
    p.box((0, -0.222, -0.142), (0.4, 0.07, 0.42), "flume", 0.01); p.box((0, 0, -0.33), (0.45, 0.46, 0.05), "flume", 0)
    for k in range(2): p.box((0, 0.17, -0.27 + k * 0.105), (0.385, 0.022, 0.1), "plank", 0.003)
    p = new("crates")  # 採集コンテナ
    def crate(o, r, m):
        R = Matrix.Rotation(r, 3, "Z"); q = lambda v: tuple(Vector(o) + R @ Vector(v)); W, D, H = 0.52, 0.365, 0.305; T = 0.012
        def bar(a, s): p.box(q(a), s, m, 0.002, rot=(0, 0, math.degrees(r)))
        bar((0, 0, 0.012), (W - 0.03, D - 0.03, 0.012))
        for s in (-1, 1):
            for z, h in ((0.03, 0.06), (0.16, 0.02), (H - 0.03, 0.06)): bar((0, s * (D / 2 - T / 2), z), (W, T, h)); bar((s * (W / 2 - T / 2), 0, z), (T, D, h))
            for k in range(9): bar((-W / 2 + 0.03 + k * (W - 0.06) / 8, s * (D / 2 - T / 2), H / 2), (0.022, T * 0.8, H - 0.06))
            for k in range(6): bar((s * (W / 2 - T / 2), -D / 2 + 0.03 + k * (D - 0.06) / 5, H / 2 - 0.02), (T * 0.8, 0.02, H - 0.1))
    crate((0, 0, 0), 0.05, "crate_y"); crate((0.02, 0.01, 0.3), -0.06, "crate_y"); crate((0.66, 0.08, 0), 0.42, "crate_b")
    p = new("barrow"); f = p.f  # 一輪車
    t = bmesh.new(); A = [[t.verts.new((x, y, z)) for x, y in ((-w, -l0), (w, -l0), (w * 0.86, l1), (-w * 0.86, l1))] for z, w, l0, l1 in ((0.34, 0.2, 0.2, 0.22), (0.56, 0.33, 0.42, 0.5), (0.565, 0.345, 0.435, 0.515), (0.552, 0.35, 0.44, 0.52), (0.548, 0.325, 0.415, 0.495), (0.335, 0.194, 0.194, 0.214))]
    for a, b in zip(A, A[1:]): [t.faces.new((a[i], a[(i + 1) % 4], b[(i + 1) % 4], b[i])) for i in range(4)]
    t.faces.new(A[0][::-1]); t.faces.new(A[-1]); bmesh.ops.recalc_face_normals(t, faces=t.faces); p._take(t, "tray")
    for s in (-1, 1):
        f.tube([(s * 0.3, -0.95, 0.6), (s * 0.29, -0.7, 0.58), (s * 0.24, -0.35, 0.36), (s * 0.2, 0.1, 0.32), (s * 0.08, 0.5, 0.2), (s * 0.075, 0.62, 0.185)], 0.0135, "galva", 12); f.tube([(s * 0.3, -0.98, 0.605), (s * 0.297, -0.84, 0.594)], 0.019, "rubber", 12)
        f.tube([(s * 0.235, -0.3, 0.34), (s * 0.25, -0.33, 0.05), (s * 0.25, -0.28, 0.015), (s * 0.25, -0.12, 0.015), (s * 0.21, -0.02, 0.32)], 0.012, "galva", 10)
    f.tube([(0.02 * math.cos(0) + 0, 0.6 + 0.145 * math.cos(i * math.tau / 28), 0.185 + 0.145 * math.sin(i * math.tau / 28)) for i in range(29)], 0.04, "rubber", 12); p.cyl((-0.03, 0.6, 0.185), (0.03, 0.6, 0.185), 0.1, "worn", n=24); p.cyl((-0.09, 0.6, 0.185), (0.09, 0.6, 0.185), 0.009, "worn", n=8)
    p = new("canal_rail")  # 転落防止の柵 2m。x の向き
    for x in (-0.95, 0.95): p.cyl((x, 0, -0.35), (x, 0, 0.9), 0.0303, "galva", n=16); p.lathe([(0, 0.0303), (0.012, 0.027), (0.016, 0.004)], (x, 0, 0.9), (0, 0, 1), "galva", 16)
    for z in (0.42, 0.82): p.cyl((-1.0, 0.035, z), (1.0, 0.035, z), 0.0213, "galva", n=14); [p.f.lathe([(-0.02, 0.0213), (-0.02, 0.026), (0.02, 0.026), (0.02, 0.0213)], (x, 0.035, z), (1, 0, 0), "galva", 14) for x in (-0.95, 0.95)]
    p = new("worklight"); f = p.f  # 三脚つきの作業灯
    for k in range(3):
        a = k * math.tau / 3 + 0.5; u = Vector((math.cos(a), math.sin(a), 0)); p.cyl(u * 0.55 + Vector((0, 0, 0.02)), u * 0.05 + Vector((0, 0, 0.98)), 0.0155, "stripe", n=12); p.cyl(u * 0.3 + Vector((0, 0, 0.5)), u * 0.04 + Vector((0, 0, 0.42)), 0.008, "steel", n=8); p.lathe([(-0.02, 0.024), (0.05, 0.022), (0.06, 0.016)], u * 0.56, -u * 0.5 + Vector((0, 0, 0.96)), "rubber", 14); p.box(u * 0.055 + Vector((0, 0, 0.97)), (0.05, 0.05, 0.06), "dark", 0.008); p.bolts([u * 0.3 + Vector((0, 0, 0.5)) + Vector((-u.y, u.x, 0)) * 0.016], (-u.y, u.x, 0), 0.008, "steel")
    p.lathe([(0, 0.036), (0.1, 0.036), (0.11, 0.028)], (0, 0, 0.92), (0, 0, 1), "dark", 18); p.lathe([(0, 0.032), (0.06, 0.032)], (0, 0, 0.39), (0, 0, 1), "dark", 16); p.cyl((0, 0, 0.36), (0, 0, 1.45), 0.022, "steel", n=14); p.cyl((0, 0, 1.4), (0, 0, 1.75), 0.017, "steel", n=12); p.lathe([(0, 0.028), (0.06, 0.028)], (0, 0, 1.4), (0, 0, 1), "dark", 14)
    for q in (0.97, 1.43): f.cyl((0.02, 0, q), (0.075, 0, q), 0.006, "steel", n=8); f.lathe([(0, 0.02), (0.016, 0.022), (0.02, 0.012)], (0.07, 0, q), (1, 0, 0), "dark", 10)
    p.box((0, 0, 1.75), (0.85, 0.04, 0.04), "dark", 0.006); p.box((0, 0, 1.745), (0.08, 0.06, 0.07), "dark", 0.01)
    for x in (-0.25, 0.25):
        F = Face((x, 0.095, 1.9), (-1, 0, 0), Vector((0, 0.2, 0.98))); fbox(p, F, 0, 0, -0.04, (0.34, 0.25, 0.08), "stripe", 0.018, 3); fbox(p, F, 0, 0, 0.002, (0.31, 0.22, 0.012), "dark", 0.006); fbox(p, F, 0, 0, 0.007, (0.27, 0.18, 0.006), "lamp", 0.002)
        for k in range(13): fbox(f, F, -0.144 + k * 0.024, 0, -0.095, (0.006, 0.21, 0.035), "dark", 0.001)
        for k in range(6): fbox(f, F, -0.125 + k * 0.05, 0, 0.026, (0.003, 0.24, 0.003), "steel", 0)
        for k in range(4): fbox(f, F, 0, -0.09 + k * 0.06, 0.029, (0.33, 0.003, 0.003), "steel", 0)
        for s in (-1, 1): p.tube([F.at(s * 0.178, 0, -0.04), F.at(s * 0.182, -0.13, -0.05), F.at(s * 0.1, -0.155, -0.06)], 0.008, "dark", 7, False); f.lathe([(0, 0.022), (0.016, 0.024), (0.022, 0.014)], F.at(s * 0.18, 0, -0.04), F.u * s, "dark", 10)
        p.bolts([F.at(a * 0.148, b * 0.102, 0.008) for a in (-1, 1) for b in (-1, 1)], F.n, 0.005, "steel"); f.tube([F.at(0, -0.06, -0.09), F.at(0, -0.12, -0.14), (x * 0.4, -0.03, 1.7), (0.02, -0.04, 1.3), (0.0, -0.05, 0.9), (0.08, -0.12, 0.3), (0.3, -0.5, 0.015), (0.6, -0.75, 0.012)], 0.0065, "ink", 6)
    Part("lamp_0", (0, 0.14, 1.9), p)
    p = new("cavelamp"); f = p.f  # 坑内の壁に付ける灯り
    p.box((0, 0.035, 0), (0.62, 0.07, 0.13), "galva", 0.014); p.lathe([(-0.27, 0.02), (-0.268, 0.045), (0.268, 0.045), (0.27, 0.02)], (0, 0.11, 0), (1, 0, 0), "lamp", 18); [p.lathe([(-0.02, 0.055), (0.02, 0.055), (0.025, 0.03)], (s * 0.275, 0.1, 0), (s, 0, 0), "dark", 18) for s in (-1, 1)]
    for k in range(7): x = -0.24 + k * 0.08; f.tube([(x, 0.06, -0.06)] + [(x, 0.11 + math.sin(a) * 0.062, -math.cos(a) * 0.062) for a in [i * math.pi / 8 for i in range(9)]] + [(x, 0.06, 0.06)], 0.0028, "steel", 5, False)
    for z in (-0.035, 0, 0.035): f.cyl((-0.27, 0.17 - abs(z) * 0.3, z), (0.27, 0.17 - abs(z) * 0.3, z), 0.0025, "steel", n=5)
    f.tube([(0.31, 0.03, 0), (0.42, 0.03, 0.03), (0.7, 0.01, 0.12), (1.0, 0.0, 0.16)], 0.008, "ink", 6); [p.box((x, 0.012, 0.09), (0.04, 0.024, 0.06), "galva", 0.004) for x in (-0.2, 0.2)]; p.bolts([(x, 0.024, 0.1) for x in (-0.2, 0.2)], (0, 1, 0), 0.01, "steel")
    p = new("conveyor"); f = p.f  # 長さ 3m、y の向き。ベルトの上面は z=1.0。溝形鋼の桁に、三つ割りのローラーが並ぶ
    for s in (-1, 1):
        x = s * 0.47; p.box((x, 0, 0.84), (0.007, 3.0, 0.15), "frame", 0.002); [p.box((x + s * 0.024, 0, z), (0.05, 3.0, 0.008), "frame", 0.002) for z in (0.768, 0.912)]; fbox(p, side(x + s * 0.0045, s, 0, 0.84), 0, 0, 0, (2.99, 0.05, 0.002), "persimmon", 0)
        # 桁の継ぎ手
        p.box((x + s * 0.009, 1.5, 0.84), (0.01, 0.3, 0.12), "frame", 0.002); p.bolts([(x + s * 0.014, 1.5 + a * 0.05, 0.84 + b * 0.032) for a in (-2.2, -1, 1, 2.2) for b in (-1, 1)], (s, 0, 0), 0.0105, "steel"); weld(p, [(x + s * 0.004, -1.42, 0.771), (x + s * 0.004, 1.42, 0.771)], 0.004, "frame")
    for y in (-1.0, 0, 1.0):
        # 受けの枠：下の山形鋼から4本の腕
        p.box((0, y + 0.05, 0.875), (1.0, 0.05, 0.006), "frame", 0.001); p.box((0, y + 0.073, 0.855), (0.96, 0.006, 0.045), "frame", 0.001)
        for s in (-1, 1): p.box((s * 0.185, y + 0.05, 0.905), (0.008, 0.045, 0.062), "frame", 0.002); p.box((s * 0.425, y + 0.05, 0.965), (0.008, 0.045, 0.19), "frame", 0.002, (0, s * 14, 0)); p.bolts([(s * 0.495, y + 0.05, 0.916)], (0, 0, 1), 0.01, "steel")
        ROLL = [(-1.0, 0.012), (-0.985, 0.043), (0.985, 0.043), (1.0, 0.012)]
        def roll(a, b): a, b = Vector(a), Vector(b); L = (b - a).length / 2; p.lathe([(L * k, r) for k, r in ROLL], (a + b) / 2, b - a, "worn", 18); [f.lathe([(0, 0.03), (0.004, 0.028), (0.006, 0.012), (0.014, 0.011)], c, d, "rubber", 14) for c, d in ((b, b - a), (a, a - b))]
        roll((-0.17, y, 0.928), (0.17, y, 0.928)); [roll((s * 0.195, y, 0.934), (s * 0.41, y, 1.05)) for s in (-1, 1)]
        # 下の戻りローラーと、つり金具
        p.lathe([(-0.4, 0.012), (-0.395, 0.038), (0.395, 0.038), (0.4, 0.012)], (0, y + 0.5, 0.672), (1, 0, 0), "worn", 16); [p.box((s * 0.44, y + 0.5, 0.72), (0.008, 0.05, 0.13), "frame", 0.002) for s in (-1, 1)]; [f.cyl((s * 0.4, y + 0.5, 0.672), (s * 0.45, y + 0.5, 0.672), 0.011, "steel", n=8) for s in (-1, 1)]
    p.box((0, 0, 0.717), (0.8, 3.0, 0.011), "belt", 0); [p.box((0, y, 0.79), (0.94, 0.045, 0.045), "frame", 0.004) for y in (-1.45, 0.5)]
    f.tube([(-0.5, -1.5, 0.93), (-0.51, -0.5, 0.918), (-0.505, 0.5, 0.925), (-0.5, 1.5, 0.93)], 0.004, "signred", 5); [f.tube([(-0.48, y, 0.9), (-0.5, y, 0.945), (-0.515, y, 0.92)], 0.004, "steel", 5) for y in (-1.2, 0.2, 1.3)]
    p = new("conveyor_foot"); p.box((0, 0, 0.066), (1.2, 0.2, 0.012), "galva", 0.003); [p.box((0, y, 0.09), (1.2, 0.008, 0.05), "galva", 0.002) for y in (-0.095, 0.095)]
    for s in (-1, 1): [p.box((s * 0.47 + a, 0, z), (0.14, 0.5, 0.055) if z > 0 else (0.34, 0.2, 0.06), "plank", 0.008, (0, 0, s * 2)) for a, z in ((-0.08, 0.03), (0.08, 0.03), (0, -0.026))]; p.bolts([(s * 0.47 + a, b, 0.072) for a in (-0.06, 0.06) for b in (-0.06, 0.06)], (0, 0, 1), 0.012, "steel")
    p = new("conveyor_leg")  # 高さ1mの脚。使うときに縦へ伸び縮みさせる
    for s in (-1, 1): p.box((s * 0.47, 0.0, 0.5), (0.006, 0.075, 1.0), "galva", 0.001); p.box((s * 0.434, 0.036, 0.5), (0.075, 0.006, 1.0), "galva", 0.001); p.bolts([(s * 0.474, 0, z) for z in (0.05, 0.1, 0.9, 0.95)], (s, 0, 0), 0.011, "steel")
    for a, b in (((-0.45, 0.045, 0.12), (0.45, 0.045, 0.86)), ((0.45, 0.052, 0.12), (-0.45, 0.052, 0.86))): p.cyl(a, b, 0.013, "galva", n=8)
    p.box((0, 0.04, 0.5), (0.92, 0.006, 0.05), "galva", 0.001); p.bolts([(0, 0.058, 0.49)], (0, 1, 0), 0.012, "steel")
    p = new("conveyor_tower")  # 高い支柱の1段。山形鋼の4本の柱と、斜めの筋かい、当て板
    def angle(a, b, w=0.05, m="galva"): a, b = Vector(a), Vector(b); hw = w / 2; d = (b - a).normalized(); x = d.orthogonal().normalized(); y = d.cross(x); [p.prism([(0, 0), (w, 0), (w, 0.006), (0.006, 0.006), (0.006, w), (0, w)], 0, 1, m, bevel=0) for _ in ()]; t = bmesh.new(); S = [(0, 0), (w, 0), (w, 0.005), (0.005, 0.005), (0.005, w), (0, w)]; A = [t.verts.new(a + x * (q[0] - hw) + y * (q[1] - hw)) for q in S]; B = [t.verts.new(b + x * (q[0] - hw) + y * (q[1] - hw)) for q in S]; [t.faces.new((A[i], A[(i + 1) % 6], B[(i + 1) % 6], B[i])) for i in range(6)]; bmesh.ops.recalc_face_normals(t, faces=t.faces); p._take(t, m)
    for a in (-1, 1):
        for b in (-1, 1): p.box((a * 0.47, b * 0.33, 0.5), (0.007, 0.08, 1.0), "galva", 0.001); p.box((a * 0.434, b * 0.366, 0.5), (0.078, 0.007, 1.0), "galva", 0.001); p.box((a * 0.476, b * 0.31, 0.5), (0.006, 0.14, 0.16), "galva", 0.001); p.bolts([(a * 0.48, b * 0.33, z) for z in (0.03, 0.08, 0.44, 0.5, 0.56, 0.92, 0.97)] + [(a * 0.48, b * 0.27, z) for z in (0.45, 0.55)], (a, 0, 0), 0.011, "steel")
        angle((a * 0.478, -0.3, 0.04), (a * 0.478, 0.3, 0.96)); angle((a * 0.486, 0.3, 0.04), (a * 0.486, -0.3, 0.96)); angle((-0.44, a * 0.372, 0.04), (0.44, a * 0.372, 0.96)); angle((0.44, a * 0.38, 0.04), (-0.44, a * 0.38, 0.96)); angle((a * 0.475, -0.34, 0.985), (a * 0.475, 0.34, 0.985)); angle((-0.47, a * 0.37, 0.985), (0.47, a * 0.37, 0.985))
    p = new("conveyor_belt"); up = [(-0.455, 1.142), (-0.44, 1.128), (-0.3, 1.052), (-0.2, 1.003), (-0.15, 0.988), (0, 0.984), (0.15, 0.988), (0.2, 1.003), (0.3, 1.052), (0.44, 1.128), (0.455, 1.142)]
    p.prism(up + [(x, z - 0.013) for x, z in up[::-1]], -1.5, 1.5, "belt", axis="y", bevel=0)
    p = new("conveyor_head"); f = p.f  # 出口。溝のある滑車、モーターと減速機、ベルトの掃除、シュート
    p.lathe([(-0.42, 0.05), (-0.42, 0.165), (-0.38, 0.17), (0.38, 0.17), (0.42, 0.165), (0.42, 0.05)], (0, 0, 0.9), (1, 0, 0), "rubber", 34); f.batch(lambda t: bmesh.ops.create_cube(t, size=1), [Matrix.Translation((e * 0.19, math.cos(a) * 0.1715, 0.9 + math.sin(a) * 0.1715)) @ Matrix.Rotation(a, 4, "X") @ Matrix.Rotation(e * 0.35, 4, "Y") @ Matrix.Diagonal((0.36, 0.006, 0.02, 1)) for e in (-1, 1) for a in [k * math.tau / 18 for k in range(18)]], "ink")
    for s in (-1, 1): p.box((s * 0.47, -0.2, 0.9), (0.012, 0.95, 0.36), "persimmon", 0.004); [p.box((s * 0.49, -0.2, z), (0.04, 0.95, 0.01), "persimmon", 0.002) for z in (0.725, 1.075)]; p.box((s * 0.5, 0, 0.9), (0.06, 0.22, 0.12), "dark", 0.014); p.lathe([(0, 0.055), (0.05, 0.055), (0.06, 0.03)], (s * 0.5, 0, 0.9), (s, 0, 0), "dark", 20); p.bolts([(s * 0.532, a, 0.9 + b) for a in (-0.085, 0.085) for b in (-0.035, 0.035)], (s, 0, 0), 0.012, "steel"); label(p, side(s * 0.477, s, -0.45, 0.93), 0, 0, 0.26, 0.09, "巻込み注意")
    p.box((0.68, 0, 0.9), (0.2, 0.3, 0.3), "blue", 0.03, seg=3); p.lathe([(0, 0.1), (0.03, 0.12), (0.34, 0.12), (0.36, 0.13), (0.42, 0.125), (0.44, 0.08)], (0.68, -0.15, 0.95), (0, -1, 0), "blue", 26); f.batch(lambda t: bmesh.ops.create_cube(t, size=1), [Matrix.Translation((0.68 + math.cos(a) * 0.125, -0.34, 0.95 + math.sin(a) * 0.125)) @ Matrix.Rotation(-a, 4, "Y") @ Matrix.Diagonal((0.018, 0.26, 0.004, 1)) for a in [k * math.tau / 26 for k in range(26)]], "blue"); p.box((0.68, -0.33, 1.09), (0.12, 0.12, 0.07), "blue", 0.01); f.tube([(0.74, -0.33, 1.09), (0.86, -0.4, 1.0), (0.8, -0.8, 0.8), (0.55, -1.1, 0.8)], 0.011, "ink", 6)
    p.box((0.68, -0.2, 0.71), (0.3, 0.75, 0.02), "frame", 0.004); [f.prism([(0.5, 0.7), (0.8, 0.7), (0.5, 0.45)], y - 0.006, y + 0.006, "frame", axis="y", bevel=0.001) for y in (-0.5, 0.1)]; p.box((0, -0.2, 0.75), (0.8, 0.02, 0.07), "belt", 0.004, (-30, 0, 0)); p.box((0, -0.21, 0.71), (0.96, 0.04, 0.04), "frame", 0.004)
    p.prism([(0.16, 1.35), (0.55, 1.15), (0.6, 0.2), (0.588, 0.2), (0.538, 1.135), (0.16, 1.335)], -0.46, 0.46, "persimmon", bevel=0.002)
    for s in (-1, 1): p.prism([(-0.1, 1.08), (0.16, 1.35), (0.55, 1.15), (0.6, 0.2), (0.3, 0.2), (0.24, 0.7)], s * 0.46 - 0.006, s * 0.46 + 0.006, "persimmon", bevel=0.002); p.bolts([(s * 0.467, 0.52 + 0.004 * k, 1.05 - k * 0.12) for k in range(7)], (s, 0, 0), 0.01, "steel")
    for z in (0.35, 0.65, 0.95): p.box((0, 0.6 - (z - 0.2) * 0.054, z), (0.94, 0.03, 0.03), "persimmon", 0.003)
    p.box((0, 0.44, 0.12), (0.9, 0.012, 0.24), "rubber", 0.003); p.box((0, 0.59, 0.14), (0.9, 0.012, 0.24), "rubber", 0.003); lamp_ = Vector((-0.4, 0.2, 1.5)); p.cyl((-0.46, 0.1, 1.1), (-0.46, 0.1, 1.7), 0.014, "galva", n=8); beacon(p, (-0.46, 0.1, 1.7), "amber", 0.9) if "amber" in MATS else None
    p = new("mirror"); f = p.f  # 曲がり角の鏡
    p.cyl((0, 0, -0.6), (0, 0, 3.0), 0.038, "cone", n=18); p.lathe([(0, 0.04), (0.012, 0.036), (0.02, 0.004)], (0, 0, 3.0), (0, 0, 1), "dark", 16); d = Vector((0, 1, -0.12)).normalized(); c = Vector((0, 0.14, 2.6)); p.lathe([(-0.07, 0.06), (-0.05, 0.3), (-0.03, 0.4), (-0.005, 0.415), (0.02, 0.415), (0.028, 0.4), (0.02, 0.385)], c, d, "cone", 44); p.lathe([(0.02, 0.386), (0.04, 0.32), (0.057, 0.22), (0.067, 0.11), (0.07, 0.004)], c, d, "mirror", 44)
    p.prism([(-0.42, 2.9), (-0.3, 3.03), (-0.12, 3.09), (0.12, 3.09), (0.3, 3.03), (0.42, 2.9), (0.41, 2.88), (0.29, 3.01), (0.12, 3.07), (-0.12, 3.07), (-0.29, 3.01), (-0.41, 2.88)], 0.05, 0.36, "cone", axis="y", bevel=0.003)
    for z in (2.42, 2.78): p.box((0, 0.045, z), (0.1, 0.05, 0.05), "galva", 0.006); f.tube([(-0.045, 0.02, z), (-0.03, -0.045, z), (0.03, -0.045, z), (0.045, 0.02, z)], 0.007, "galva", 6); p.bolts([(x, 0.07, z) for x in (-0.034, 0.034)], (0, 1, 0), 0.009, "steel")
    p.box((0, 0.046, 1.85), (0.2, 0.008, 0.56), "stripe", 0.004); words(p, front(0.051, 1, 0, 1.85), "注\n意", 0, 0, 0.17, "ink"); p.lathe([(0, 0.13), (0.03, 0.12), (0.04, 0.04)], (0, 0, 0), (0, 0, 1), "concrete", 20)
    p = new("sign_curve"); f = p.f
    def signpost(p, zs, w, x=0.0): p.cyl((x, 0, -0.6), (x, 0, 2.75), 0.03, "white", n=16); p.lathe([(0, 0.032), (0.01, 0.028), (0.016, 0.004)], (x, 0, 2.75), (0, 0, 1), "dark", 14); [(p.box((x, 0.042, z), (w, 0.02, 0.035), "galva", 0.004), p.f.tube([(x - 0.036, 0.03, z), (x - 0.026, -0.036, z), (x + 0.026, -0.036, z), (x + 0.036, 0.03, z)], 0.007, "galva", 6), p.bolts([(x - 0.036, 0.054, z), (x + 0.036, 0.054, z)], (0, 1, 0), 0.008, "steel")) for z in zs]; p.lathe([(0, 0.12), (0.03, 0.11), (0.04, 0.03)], (x, 0, 0), (0, 0, 1), "concrete", 18)
    signpost(p, (2.14, 2.5), 0.3); K = Face((0, 0.06, 2.32), (-1, 0, 1), (1, 0, 1)); fbox(p, K, 0, 0, 0, (0.6, 0.6, 0.012), "stripe", 0.03, 3); fbox(p, K, 0, 0, -0.008, (0.602, 0.602, 0.006), "galva", 0.03, 3); [fbox(p, K, a, b, 0.0066, (x, y, 0.0006), "ink", 0) for a, b, x, y in ((0, 0.265, 0.545, 0.014), (0, -0.265, 0.545, 0.014), (0.265, 0, 0.014, 0.545), (-0.265, 0, 0.014, 0.545))]
    A = [(0.055, 2.08), (0.055, 2.3), (0.03, 2.38), (-0.05, 2.46)]; t = bmesh.new(); L, Rr = [], []
    for i, (x, z) in enumerate(A): a = Vector((A[min(i + 1, 3)][0] - A[max(i - 1, 0)][0], A[min(i + 1, 3)][1] - A[max(i - 1, 0)][1])).normalized(); L.append(t.verts.new((x - a.y * 0.026, 0.0672, z + a.x * 0.026))); Rr.append(t.verts.new((x + a.y * 0.026, 0.0672, z - a.x * 0.026)))
    for i in range(3): t.faces.new((L[i], L[i + 1], Rr[i + 1], Rr[i]))
    t.faces.new([t.verts.new(v) for v in ((-0.115, 0.0672, 2.53), (-0.105, 0.0672, 2.42), (0.005, 0.0672, 2.51))]); t.normal_update(); [fc.normal_flip() for fc in t.faces if fc.normal.y < 0]; p._take(t, "ink"); fbox(p, front(0.06, 1, 0, 1.78), 0, 0, 0, (0.4, 0.2, 0.01), "white", 0.012); words(p, front(0.066, 1, 0, 1.78), "この先 500m", 0, 0, 0.07, "ink", 0.36)
    p = new("sign_guide"); [signpost(p, (1.62, 2.05, 2.45), 0.5, x) for x in (-0.8, 0.8)]
    p.box((0, 0.058, 2.0), (2.4, 0.014, 1.1), "galva", 0.05, seg=3); G = front(0.066, 1, 0, 2.0); fbox(p, G, 0, 0, 0, (2.38, 1.08, 0.003), "white", 0.001); fbox(p, G, 0, 0, 0.002, (2.33, 1.03, 0.002), "signblue", 0.001)
    t = bmesh.new(); t.faces.new([t.verts.new((x, y, 0)) for x, y in ((-0.86, -0.36), (-0.74, -0.36), (-0.74, 0.12), (-0.62, 0.12), (-0.8, 0.36), (-0.98, 0.12), (-0.86, 0.12))]); p._take(t, "white", mtx=G.m(0, 0, 0.0036)); fbox(p, G, -0.62, -0.16, 0.0034, (0.24, 0.08, 0.0006), "white", 0)
    words(p, G, "奥の集落", 0.32, 0.27, 0.26, "white", 1.2, 0.0036); words(p, G, "Oku Village", 0.32, 0.06, 0.12, "white", 1.0, 0.0036); words(p, G, "里 の 田", 0.24, -0.18, 0.2, "white", 0.9, 0.0036); words(p, G, "3km", 0.95, -0.18, 0.15, "white", 0.3, 0.0036); words(p, G, "Satomichi", 0.24, -0.36, 0.1, "white", 0.9, 0.0036)
    p = new("stake")  # 目標を示す杭と旗
    p.box((0, 0, 0.9), (0.045, 0.045, 2.6), "white", 0.004); p.prism([(-0.022, 2.2), (0.022, 2.2), (0, 2.24)], -0.022, 0.022, "white", axis="y", bevel=0); N = 12
    g = [[Vector((0.022 + 0.75 * i / N, 0.05 * math.sin(i * 0.9) * i / N, 2.15 - 0.45 * j / 5 * (1 - 0.8 * i / N) - 0.18 * i / N)) for i in range(N + 1)] for j in range(6)]
    for s in (1, -1): sheet(p, [([v + Vector((0, s * 0.001, 0)) for v in a], [v + Vector((0, s * 0.001, 0)) for v in b]) for a, b in zip(g, g[1:])], "persimmon", (0, s, 0))
    for z in (0.3, 0.9, 1.5): p.box((0, 0, z + 0.075), (0.047, 0.047, 0.15), "signred", 0.004)
    [p.f.tube([(0.024 * math.cos(a) * 1.3, 0.024 * math.sin(a) * 1.3, z + a * 0.002) for a in [k * 0.6 for k in range(22)]], 0.0035, "galva", 4, False) for z in (1.72, 2.1)]
    p = new("chunk"); t = bmesh.new(); bmesh.ops.create_icosphere(t, subdivisions=1, radius=0.5); rnd = random.Random(5)
    for v in t.verts: v.co *= 1 + rnd.uniform(-0.28, 0.2); v.co.z *= 0.75
    p._take(t, "stone")

if "village" in want: house_main(); house_small(); barn(); house_thatch(); house_two(); house_kura(); shrine(); busstop(); flush("village", (4096, 0.03, 40))
if "try" in want: house_thatch(); house_two(); house_kura(); flush("try")
if "vehicles" in want: bus(); flush("vehicles", (2048,))
if "props" in want: smalls(); flush("props", (4096, 0.008, 40))
finish(None)
