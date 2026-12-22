"""里の建物と道の小物。すべて創作で、実在の会社や製品は写していない。
village.glb = 家、納屋、祠、バス停など　vehicles.glb = バスと軽トラ　props.glb = 道と工事の小物。
材質名 window は夜に明かりがつく窓。前は y（ゲームでは -z）。"""
exec(compile(open(__file__.replace("props.py", "kit.py"), encoding="utf8").read(), "kit.py", "exec"))
want = ARGS or ["village", "vehicles", "props"]
for n, c, r, m in [("plaster", "#DAD3C2", 0.9, 0), ("plank", "#4B382A", 0.8, 0), ("cedar_wall", "#7A6248", 0.82, 0), ("beam", "#3A2A1F", 0.7, 0), ("kawara", "#4A5157", 0.38, 0), ("tin", "#7E3B2C", 0.45, 0.2), ("tin_blue", "#4E6B7C", 0.45, 0.2),
                   ("concrete", "#A8A49B", 0.92, 0), ("stone", "#7C7A72", 0.95, 0), ("sash", "#B9BDBF", 0.35, 0.8), ("shoji", "#EDE6D3", 0.9, 0), ("white", "#E9E8E2", 0.45, 0), ("cream", "#E6DCC0", 0.35, 0), ("persimmon", "#B9481B", 0.4, 0), ("green", "#2E5E48", 0.4, 0),
                   ("rubber", "#1A1A1A", 0.88, 0), ("dark", "#2B2D2E", 0.62, 0), ("steel", "#9DA2A4", 0.38, 0.9), ("galva", "#A9AEB0", 0.42, 0.8), ("vermilion", "#B23A1E", 0.55, 0), ("stripe", "#D9A514", 0.5, 0), ("cone", "#D9481C", 0.5, 0), ("belt", "#222220", 0.85, 0), ("mirror", "#DDE4E8", 0.03, 1.0), ("signblue", "#1F4E8C", 0.4, 0), ("straw", "#B79C5E", 0.95, 0)]:
    mat(n, c, r, m)
mat("window", "#26323A", 0.06, 0.0, emit=(1, 0.72, 0.4), power=0.02); mat("glass", "#9DB4B0", 0.05, 0.0, alpha=0.22); mat("lamp", "#FFF4DC", 0.2, emit=(1, 0.93, 0.8), power=1.0); mat("red", "#A01010", 0.3, emit=(1, 0.05, 0.02), power=0.4)
LIST = []
def new(name): p = Part(name); LIST.append(p); return p
def flush(file):
    global LIST
    sc = scene(file); objs = []
    for i, p in enumerate(LIST):
        o = build(p, sc)
        for k in o:
            if k.parent is None: k.location.x += i * 60
        shade(o, 22, 1.4); objs += o
    for o in objs:
        if o.parent is None: o.location = (0, 0, 0)
    export(file, objs); LIST = []

# ---------------------------------------------------------------- 屋根
def slope(p, x0, x1, ye, ze, yr, zr, m="kawara", gap=0.3, ribs=True):
    """軒 (ye, ze) から棟 (yr, zr) まで、段のある瓦を葺く。"""
    L = math.hypot(yr - ye, zr - ze); n = max(2, int(L / 0.27)); d = ((yr - ye) / L, (zr - ze) / L); u = (-d[1], d[0]) if d[0] > 0 else (d[1], -d[0])
    top = []
    for i in range(n):
        a, b = L * i / n, L * (i + 1) / n
        top += [(ye + d[0] * a + u[0] * 0.055, ze + d[1] * a + u[1] * 0.055), (ye + d[0] * b + u[0] * 0.015, ze + d[1] * b + u[1] * 0.015)]
    pts = top + [(yr - u[0] * 0.06, zr - u[1] * 0.06), (ye - u[0] * 0.06, ze - u[1] * 0.06)]
    p.prism(pts, x0, x1, m, bevel=0)
    if ribs:
        k = int((x1 - x0) / gap)
        for i in range(k + 1):
            x = x0 + 0.06 + (x1 - x0 - 0.12) * i / k
            p.cyl((x, ye + u[0] * 0.05 - d[0] * 0.02, ze + u[1] * 0.05 - d[1] * 0.02), (x, yr + u[0] * 0.02, zr + u[1] * 0.02), 0.05, m, n=8)
    # 垂木と鼻隠し
    s = 1 if d[0] > 0 else -1
    p.box(((x0 + x1) / 2, ye + s * 0.05, ze - 0.12), (x1 - x0 - 0.1, 0.04, 0.12), "beam", 0.006)
    r = int((x1 - x0) / 0.45)
    for i in range(r + 1):
        x = x0 + 0.12 + (x1 - x0 - 0.24) * i / r; a = Vector((x, ye + s * 0.06, ze - 0.11)); q = Vector((x, ye + (yr - ye) * 0.35, ze - 0.11 + (zr - ze) * 0.35)); p.cyl(a, q, 0.03, "beam", n=4)

def gable(p, cx, w, cy, half, ze, rise, m="kawara", over=0.75, wall="plaster", ribs=True):
    x0, x1 = cx - w / 2 - over * 0.8, cx + w / 2 + over * 0.8; k = rise / half; ey = half + over; e = ze - over * k
    slope(p, x0, x1, cy - ey, e, cy, ze + rise, m, ribs=ribs); slope(p, x0, x1, cy + ey, e, cy, ze + rise, m, ribs=ribs)
    # 棟
    if ribs:
        for i in range(3): p.box((cx, cy, ze + rise + 0.07 + i * 0.075), (x1 - x0, 0.3 - i * 0.05, 0.065), m, 0.012)
        p.cyl((x0 - 0.03, cy, ze + rise + 0.3), (x1 + 0.03, cy, ze + rise + 0.3), 0.085, m, n=12)
        for s, x in ((-1, x0), (1, x1)): p.prism([(-0.26, ze + rise - 0.1), (-0.2, ze + rise + 0.32), (0, ze + rise + 0.52), (0.2, ze + rise + 0.32), (0.26, ze + rise - 0.1)] if cy == 0 else [(cy - 0.26, ze + rise - 0.1), (cy - 0.2, ze + rise + 0.32), (cy, ze + rise + 0.52), (cy + 0.2, ze + rise + 0.32), (cy + 0.26, ze + rise - 0.1)], x - 0.05, x + 0.05, m, bevel=0.02)
    else: p.box((cx, cy, ze + rise + 0.05), (x1 - x0, 0.4, 0.05), m, 0.015)
    for s in (-1, 1):
        x = cx + s * w / 2
        p.prism([(cy - half, ze - 0.02), (cy + half, ze - 0.02), (cy, ze + rise - 0.1)], x - 0.06, x + 0.06, wall, bevel=0)
        p.prism([(cy - ey, e - 0.02), (cy, ze + rise - 0.03), (cy, ze + rise - 0.25), (cy - ey, e - 0.22)], cx + s * (w / 2 + over * 0.78) - 0.02, cx + s * (w / 2 + over * 0.78) + 0.02, "beam", bevel=0)
        p.prism([(cy + ey, e - 0.02), (cy, ze + rise - 0.03), (cy, ze + rise - 0.25), (cy + ey, e - 0.22)], cx + s * (w / 2 + over * 0.78) - 0.02, cx + s * (w / 2 + over * 0.78) + 0.02, "beam", bevel=0)
        p.box((x + s * 0.07, cy, ze + 0.02), (0.05, half * 2, 0.16), "beam", 0.008); p.box((x + s * 0.07, cy, ze + rise * 0.42), (0.05, 0.14, rise * 0.8), "beam", 0.008)

def walls(p, cx, w, cy, d, z0, z1, low="plank", hi="plaster", split=0.95):
    """柱と貫の見える真壁。腰は板張り。"""
    p.box((cx, cy, (z0 + split + z1) / 2), (w, d, z1 - z0 - split), hi, 0); p.box((cx, cy, z0 + split / 2), (w + 0.05, d + 0.05, split), low, 0)
    p.box((cx, cy, z0 + split), (w + 0.1, d + 0.1, 0.06), "beam", 0.008)
    for a, b, ax in ((w, d, 0), (d, w, 1)):
        n = max(2, round(a / 1.85))
        for i in range(n + 1):
            t = -a / 2 + a * i / n
            for s in (-1, 1):
                q = (cx + t, cy + s * b / 2, (z0 + z1) / 2) if ax == 0 else (cx + s * b / 2, cy + t, (z0 + z1) / 2); p.box(q, (0.13, 0.13, z1 - z0), "beam", 0.008)
        k = int(a / 0.24)
        for i in range(k):
            t = -a / 2 + a * (i + 0.5) / k
            for s in (-1, 1):
                q = (cx + t, cy + s * (b / 2 + 0.03), z0 + split / 2) if ax == 0 else (cx + s * (b / 2 + 0.03), cy + t, z0 + split / 2); p.box(q, (0.025, 0.02, split - 0.04) if ax == 0 else (0.02, 0.025, split - 0.04), low, 0)

def window(p, x, y, z, w, h, side="y", s=1, n=2, frame="sash"):
    """引き違いの窓。side は面の向き、s は外向きの符号。"""
    def put(u, v, o, a, b, t, m, bv=0.004):
        c = (x + u, y + s * o, z + v) if side == "y" else (x + s * o, y + u, z + v); p.box(c, (a, t, b) if side == "y" else (t, a, b), m, bv)
    put(0, 0, 0.03, w, h, 0.02, "window", 0)
    for v in (-h / 2, h / 2): put(0, v, 0.055, w + 0.1, 0.055, 0.09, frame)
    for u in (-w / 2, w / 2): put(u, 0, 0.055, 0.055, h, 0.09, frame)
    for i in range(1, n): put(-w / 2 + w * i / n, 0, 0.05, 0.045, h, 0.06, frame)
    put(0, h / 2 + 0.16, 0.2, w + 0.35, 0.03, 0.42, "tin"); put(0, -h / 2 - 0.06, 0.08, w + 0.16, 0.04, 0.12, frame)

def house_main():
    p = new("house_0"); W, D = 10.4, 7.2
    p.box((0, 0, 0.1), (W + 0.3, D + 0.3, 0.7), "concrete", 0.02); walls(p, 0, W, 0, D, 0.42, 3.15)
    # 2階は少し小さい
    walls(p, 0.7, 7.2, -0.3, 5.0, 3.6, 5.75, low="cedar_wall", split=0.6); gable(p, 0.7, 7.2, -0.3, 2.5, 5.75, 1.35)
    # 1階の屋根：四方の下屋
    for s in (-1, 1): slope(p, -W / 2 - 0.65, W / 2 + 0.65, s * (D / 2 + 0.85), 2.72, s * 2.1, 3.98)
    for s in (-1, 1):
        x = s * (W / 2 - 0.02)
        p.prism([(-D / 2, 3.1), (D / 2, 3.1), (2.1, 3.95), (-2.1, 3.95)], x - 0.05, x + 0.05, "plaster", bevel=0)
        for q in (-1, 1): p.prism([(q * (D / 2 + 0.85), 2.68), (q * 2.1, 3.94), (q * 2.1, 3.7), (q * (D / 2 + 0.85), 2.48)], s * (W / 2 + 0.6) - 0.02, s * (W / 2 + 0.6) + 0.02, "beam", bevel=0)
    p.box((0, 0, 3.98), (W + 1.2, 4.3, 0.1), "kawara", 0.02)
    # 縁側：ガラス戸がならぶ
    for i in range(4): window(p, -3.95 + i * 1.62, D / 2, 1.72, 1.5, 2.1, "y", 1, 2, "beam")
    p.box((-1.5, D / 2 + 0.55, 0.62), (6.7, 0.95, 0.06), "cedar_wall", 0.01)
    for i in range(5): p.box((-4.7 + i * 1.6, D / 2 + 0.92, 0.3), (0.12, 0.12, 0.6), "beam", 0.008)
    p.box((-1.5, D / 2 + 1.35, 0.14), (1.4, 0.55, 0.3), "stone", 0.05)
    # 玄関
    window(p, 3.6, D / 2, 1.5, 1.8, 2.0, "y", 1, 4, "beam"); slope(p, 2.35, 4.85, D / 2 + 1.75, 2.55, D / 2 + 0.02, 3.05)
    for s in (-1, 1): p.box((3.6 + s * 1.05, D / 2 + 1.45, 1.35), (0.13, 0.13, 2.4), "beam", 0.01)
    p.box((3.6, D / 2 + 1.0, 0.12), (2.6, 1.9, 0.24), "stone", 0.03)
    for x in (-1.6, 0.7, 3.0): window(p, x, -0.3 + 2.5, 4.85, 1.6, 1.05, "y", 1)
    for x in (-3.4, 0.2, 3.4): window(p, x, -D / 2, 1.95, 1.3, 0.9, "y", -1)
    for y in (-1.6, 1.4): window(p, W / 2, y, 1.95, 1.4, 1.0, "x", 1); window(p, -W / 2, y, 1.95, 1.4, 1.0, "x", -1)
    for x, y in ((-5.0, 3.75), (5.0, 3.75), (-5.0, -3.75), (5.0, -3.75)): p.cyl((x, y, 0.1), (x, y, 2.75), 0.035, "sash", n=8)
    p.box((-5.65, -1.5, 0.95), (0.55, 0.75, 1.5), "white", 0.05); p.box((-5.6, -1.5, 0.12), (0.8, 1.0, 0.16), "concrete", 0.02)

def house_small():
    p = new("house_1"); W, D = 8.2, 6.2
    p.box((0, 0, 0.08), (W + 0.3, D + 0.3, 0.6), "concrete", 0.02); walls(p, 0, W, 0, D, 0.36, 3.05, low="cedar_wall"); gable(p, 0, W, 0, D / 2, 3.05, 1.75)
    for i in range(3): window(p, -2.75 + i * 1.75, D / 2, 1.65, 1.6, 2.0, "y", 1, 2)
    window(p, 2.85, D / 2, 1.42, 1.6, 1.95, "y", 1, 2, "beam"); slope(p, -4.2, 4.2, D / 2 + 1.25, 2.52, D / 2 + 0.03, 2.95, "tin_blue", ribs=False)
    p.box((2.85, D / 2 + 0.7, 0.1), (2.0, 1.2, 0.2), "stone", 0.03); p.box((-1.9, D / 2 + 0.4, 0.55), (5.0, 0.65, 0.05), "cedar_wall", 0.01)
    for x in (-2.4, 1.2): window(p, x, -D / 2, 1.9, 1.4, 0.95, "y", -1)
    for s in (-1, 1): window(p, s * W / 2, 0.6, 1.9, 1.5, 1.0, "x", s)
    # 物干し
    for x in (-3.4, -0.6): p.cyl((x, D / 2 + 2.6, 0), (x, D / 2 + 2.6, 1.9), 0.025, "sash", n=8)
    p.cyl((-3.8, D / 2 + 2.6, 1.8), (-0.2, D / 2 + 2.6, 1.8), 0.017, "sash", n=8)

def barn():
    p = new("house_2"); W, D = 7.0, 5.4
    p.box((0, 0, 0.05), (W + 0.3, D + 0.3, 0.5), "concrete", 0.02)
    p.box((0, 0, 1.75), (W, D, 2.9), "cedar_wall", 0)
    for s in (-1, 1):
        for i in range(28): p.box((-W / 2 + W * (i + 0.5) / 28, s * D / 2, 1.75), (0.22, 0.05, 2.9), "cedar_wall" if i % 3 else "plank", 0.006)
        for i in range(21): p.box((s * W / 2, -D / 2 + D * (i + 0.5) / 21, 1.75), (0.05, 0.22, 2.9), "cedar_wall" if i % 4 else "plank", 0.006)
    gable(p, 0, W, 0, D / 2, 3.2, 1.45, "tin", 0.6, "cedar_wall", False)
    p.box((-1.2, D / 2 + 0.05, 1.45), (3.4, 0.06, 2.5), "dark", 0); p.box((-2.9, D / 2 + 0.09, 1.45), (1.7, 0.06, 2.5), "plank", 0.01); p.box((-0.6, D / 2 + 0.12, 2.78), (6.0, 0.05, 0.1), "steel", 0.01)
    window(p, 2.2, D / 2, 1.9, 1.1, 0.8)
    for i in range(6): p.cyl((2.6 + (i % 3) * 0.32, D / 2 + 0.55, 0.12 + (i // 3) * 0.26), (2.6 + (i % 3) * 0.32, D / 2 + 1.35, 0.12 + (i // 3) * 0.26), 0.15, "straw", n=10)

def shrine():
    p = new("shrine")
    p.box((0, 0, 0.18), (2.0, 1.8, 0.4), "stone", 0.05); p.box((0, 0, 0.55), (1.35, 1.15, 0.4), "stone", 0.04)
    p.box((0, -0.05, 1.15), (0.9, 0.75, 0.85), "cedar_wall", 0.01)
    for x in (-0.42, 0.42):
        for y in (-0.4, 0.32): p.box((x, y, 1.15), (0.08, 0.08, 0.9), "vermilion", 0.008)
    p.box((0, 0.34, 1.12), (0.6, 0.02, 0.62), "shoji", 0); p.box((0, 0.355, 1.12), (0.03, 0.02, 0.62), "vermilion", 0)
    slope(p, -0.85, 0.85, 0.85, 1.55, -0.05, 2.1, gap=0.2); slope(p, -0.85, 0.85, -0.75, 1.62, -0.05, 2.1, gap=0.2); p.cyl((-0.9, -0.05, 2.14), (0.9, -0.05, 2.14), 0.055, "kawara", n=10)
    p.tube([(-0.5, 0.42, 1.55), (0, 0.44, 1.45), (0.5, 0.42, 1.55)], 0.03, "straw", 8)
    # 鳥居
    for x in (-0.95, 0.95): p.cyl((x, 2.3, 0), (x * 0.94, 2.3, 2.25), 0.085, "vermilion", n=14); p.cyl((x, 2.3, 0), (x, 2.3, 0.2), 0.12, "dark", n=14)
    p.box((0, 2.3, 1.85), (2.15, 0.09, 0.14), "vermilion", 0.01); p.box((0, 2.3, 2.28), (2.7, 0.14, 0.14), "vermilion", 0.02); p.box((0, 2.3, 2.39), (2.9, 0.2, 0.08), "dark", 0.02)

def busstop():
    p = new("busstop")
    p.box((0, 0, 0.06), (3.4, 1.9, 0.12), "concrete", 0.015)
    for x in (-1.45, 1.45):
        for y in (-0.7, 0.62): p.box((x, y, 1.2), (0.12, 0.12, 2.2), "beam", 0.01)
    p.box((0, -0.72, 1.2), (3.0, 0.05, 2.0), "cedar_wall", 0.005)
    for x in (-1.47, 1.47): p.box((x, -0.1, 0.75), (0.05, 1.2, 1.1), "cedar_wall", 0.005)
    slope(p, -1.95, 1.95, 1.15, 2.2, -1.0, 2.62, "tin", ribs=False)
    p.box((0, -0.42, 0.52), (2.6, 0.4, 0.05), "cedar_wall", 0.01)
    for x in (-1.0, 1.0): p.box((x, -0.42, 0.3), (0.08, 0.34, 0.4), "beam", 0.008)
    p.box((-0.6, -0.68, 1.55), (0.9, 0.02, 0.6), "shoji", 0); p.cyl((2.2, 0.75, 0), (2.2, 0.75, 2.35), 0.03, "galva", n=10); p.cyl((2.2, 0.72, 2.3), (2.2, 0.78, 2.3), 0.27, "persimmon", n=28); p.cyl((2.2, 0.71, 2.3), (2.2, 0.79, 2.3), 0.17, "cream", n=28); p.box((2.2, 0.75, 1.55), (0.42, 0.03, 0.62), "white", 0.01); p.cyl((2.2, 0.75, 0), (2.2, 0.75, 0.12), 0.26, "concrete", n=20)

# ---------------------------------------------------------------- 乗り物
def wheel(p, name, x, y, r, w):
    q = Part(name, (x, y, r), p); s = 1 if x > 0 else -1
    q.lathe([(-w / 2, r * 0.62), (-w / 2, r * 0.93), (-w * 0.36, r), (w * 0.36, r), (w / 2, r * 0.93), (w / 2, r * 0.62)], (x, y, r), (s, 0, 0), "rubber", 28)
    q.lathe([(w * 0.1, r * 0.64), (w * 0.44, r * 0.62), (w * 0.4, r * 0.54), (w * 0.12, r * 0.4), (w * 0.2, r * 0.2), (w * 0.34, r * 0.16)], (x, y, r), (s, 0, 0), "galva", 24)

def arch(ys, r, z0, y0, y1, ztop):
    """車輪の切り欠きのある横から見た輪郭。"""
    pts = [(y1, z0)]
    for y in sorted(ys, reverse=True): pts += [(y + r, z0)] + [(y + math.cos(a) * r, max(z0, 0.42 + math.sin(a) * r)) for a in [math.pi * k / 10 for k in range(1, 10)]] + [(y - r, z0)]
    return pts + [(y0, z0), (y0, ztop), (y1, ztop)]

def bus():
    """里を走る小さな路線バス。長さ7m。"""
    p = new("bus"); HW, Y0, Y1 = 1.05, -3.5, 3.5; ys = (2.3, -2.1); prof = arch(ys, 0.55, 0.36, Y0, Y1, 1.15)
    for s in (-1, 1): p.prism(prof, s * HW - 0.05, s * HW + 0.05, "persimmon", bevel=0.012); p.box((s * (HW + 0.055), 0, 1.13), (0.012, 6.96, 0.09), "cream", 0.003); p.box((s * HW, 0, 1.24), (0.1, 7.0, 0.16), "cream", 0.02)
    p.box((0, 0, 0.5), (2.0, 6.9, 0.16), "dark", 0.01); p.box((0, 0, 0.62), (2.02, 6.9, 0.05), "cedar_wall", 0)
    p.box((0, 0, 2.62), (2.2, 7.06, 0.3), "cream", 0.12, seg=4); p.box((0, -0.8, 2.86), (1.5, 2.0, 0.2), "white", 0.07, seg=3)
    # 窓の柱と窓
    for s in (-1, 1):
        for y in (-3.42, -2.1, -0.85, 0.4, 1.65, 2.55, 3.42): p.box((s * HW, y, 1.9), (0.1, 0.12, 1.3), "cream", 0.015)
        for a, b in ((-3.36, -2.16), (-2.04, -0.91), (-0.79, 0.34), (0.46, 1.59), (1.71, 2.49), (2.61, 3.36)): p.box((s * HW, (a + b) / 2, 1.9), (0.02, b - a, 1.24), "window", 0); p.box((s * (HW + 0.015), (a + b) / 2, 2.15), (0.02, b - a, 0.03), "dark", 0)
        p.box((s * (HW + 0.012), 0, 2.53), (0.09, 6.9, 0.07), "cream", 0.01)
    # 前後
    for s in (-1, 1):
        y = s * 3.48; p.box((0, y, 0.75), (2.14, 0.1, 0.82), "persimmon", 0.04, seg=3); p.box((0, y, 1.24), (2.14, 0.1, 0.18), "cream", 0.02); p.box((0, y - s * 0.02, 1.9), (1.96, 0.03, 1.2), "window", 0); p.box((0, y + s * 0.04, 0.44), (2.1, 0.14, 0.2), "dark", 0.04, seg=3); p.box((0, y + s * 0.02, 2.55), (1.4, 0.06, 0.24), "dark", 0.02); p.box((0, y + s * 0.055, 2.55), (1.2, 0.01, 0.17), "lamp", 0)
        for x in (-0.82, 0.82):
            if s > 0: p.lathe([(0, 0.13), (0.03, 0.135), (0.04, 0.11)], (x, 3.52, 0.86), (0, 1, 0), "galva", 22); p.cyl((x, 3.53, 0.86), (x, 3.565, 0.86), 0.105, "lamp", n=22)
            else: p.box((x, -3.54, 0.9), (0.14, 0.03, 0.34), "red", 0.01)
    for x in (-0.45, 0.45): p.cyl((x - 0.3, 3.56, 1.33), (x + 0.32, 3.55, 1.62), 0.01, "dark", n=6)
    for s in (-1, 1): p.tube([(s * 1.05, 3.3, 2.5), (s * 1.3, 3.75, 2.4), (s * 1.3, 3.78, 2.2)], 0.016, "dark", 8); p.box((s * 1.3, 3.76, 2.02), (0.2, 0.07, 0.36), "dark", 0.03)
    # 乗降口（左）
    p.box((-HW - 0.03, 1.02, 1.45), (0.04, 1.05, 2.0), "dark", 0.01)
    for y in (0.77, 1.27): p.box((-HW - 0.055, y, 1.55), (0.02, 0.4, 1.7), "window", 0)
    # 座席
    for i in range(6):
        for x in (-0.72, 0.72): p.box((x, -2.8 + i * 0.85, 1.0), (0.45, 0.42, 0.12), "green", 0.04); p.box((x, -3.0 + i * 0.85, 1.32), (0.45, 0.1, 0.6), "green", 0.04)
    for i, y in enumerate(ys):
        for s in (-1, 1): wheel(p, f"wheel_{i}{'L' if s < 0 else 'R'}", s * 0.93, y, 0.42, 0.26)
    for i, x in enumerate((-0.82, 0.82)): e = Part(f"lamp_{i}", (x, 3.6, 0.86), p)

def kei():
    """軽トラ。"""
    p = new("kei"); ys = (1.05, -0.95)
    p.box((0, 0, 0.42), (1.1, 3.1, 0.14), "dark", 0.02)
    p.prism([(0.55, 0.36), (0.62, 0.36), (0.62, 0.72), (1.48, 0.72), (1.48, 0.36), (1.66, 0.36), (1.7, 0.95), (1.62, 1.12), (1.28, 1.78), (0.62, 1.8), (0.55, 1.75)], -0.72, 0.72, "white", bevel=0.045, seg=3)
    p.prism([(1.64, 1.14), (1.33, 1.72), (1.3, 1.7), (1.6, 1.12)], -0.63, 0.63, "window", bevel=0)
    for s in (-1, 1): p.prism([(0.7, 1.14), (1.48, 1.14), (1.24, 1.66), (0.7, 1.67)], s * 0.722 - 0.006, s * 0.722 + 0.006, "window", bevel=0); p.box((s * 0.73, 0.8, 0.98), (0.02, 0.12, 0.03), "dark", 0.005); p.tube([(s * 0.7, 1.45, 1.2), (s * 0.86, 1.52, 1.22)], 0.012, "dark", 6); p.box((s * 0.88, 1.52, 1.27), (0.12, 0.05, 0.2), "dark", 0.02)
    p.box((0, 0.545, 1.35), (1.2, 0.01, 0.5), "window", 0)
    for s in (-1, 1): p.box((s * 0.55, 1.69, 0.8), (0.24, 0.05, 0.15), "lamp", 0.02); p.box((s * 0.58, -1.62, 0.6), (0.2, 0.04, 0.1), "red", 0.01)
    p.box((0, 1.7, 0.45), (1.42, 0.1, 0.18), "white", 0.04, seg=3); p.box((0, 1.755, 0.48), (0.34, 0.01, 0.17), "stripe", 0.003); p.box((0, 1.705, 0.8), (0.76, 0.03, 0.12), "dark", 0.01)
    p.box((0, -0.55, 0.7), (1.42, 2.1, 0.06), "white", 0.01)
    for s in (-1, 1): p.box((s * 0.7, -0.55, 0.88), (0.035, 2.1, 0.32), "white", 0.01); [p.box((s * 0.72, -1.4 + i * 0.42, 0.88), (0.02, 0.04, 0.3), "white", 0.004) for i in range(5)]
    p.box((0, -1.6, 0.88), (1.42, 0.035, 0.32), "white", 0.01); p.tube([(-0.66, 0.48, 0.75), (-0.66, 0.48, 1.8), (0.66, 0.48, 1.8), (0.66, 0.48, 0.75)], 0.02, "white", 8); p.box((0, 0.48, 1.45), (1.3, 0.025, 0.03), "white", 0.005)
    for i in range(3): p.box((-0.3 + i * 0.32, -0.9, 0.86), (0.28, 0.5, 0.26), "stripe" if i == 1 else "tin_blue", 0.02)
    for i, y in enumerate(ys):
        for s in (-1, 1): wheel(p, f"wheel_{i}{'L' if s < 0 else 'R'}", s * 0.63, y, 0.27, 0.15)

# ---------------------------------------------------------------- 小物
def smalls():
    p = new("guardrail")  # 長さ 4m、x の向き
    prof = [(0.0, 0.52), (0.045, 0.56), (0.045, 0.62), (0.0, 0.67), (0.0, 0.71), (0.045, 0.76), (0.045, 0.82), (0.0, 0.86)]
    p.prism(prof + [(y - 0.012, z) for y, z in prof[::-1]], -2.0, 2.0, "white", bevel=0)
    for x in (-1.0, 1.0): p.cyl((x, -0.09, -0.8), (x, -0.09, 0.9), 0.057, "white", n=12); p.box((x, -0.03, 0.69), (0.1, 0.07, 0.22), "white", 0.01); p.cyl((x, -0.03, 0.69), (x, 0.06, 0.69), 0.014, "steel", n=6)
    p.box((0, 0.05, 0.69), (0.07, 0.02, 0.07), "stripe", 0.006)
    p = new("pole")  # 電柱
    p.cyl((0, 0, -1), (0, 0, 9.5), 0.17, "concrete", 0.11, n=18)
    for z, w in ((9.1, 1.8), (8.3, 1.4)):
        p.box((0, 0.13, z), (w, 0.075, 0.075), "galva", 0.005)
        for x in (-w / 2 + 0.1, 0.15, w / 2 - 0.1): p.lathe([(0, 0.02), (0.02, 0.05), (0.06, 0.035), (0.08, 0.055), (0.12, 0.035), (0.15, 0.03)], (x, 0.13, z + 0.04), (0, 0, 1), "white", 12)
    p.lathe([(0, 0.2), (0.03, 0.24), (0.62, 0.24), (0.68, 0.19), (0.72, 0.05)], (0.42, 0.05, 7.0), (0, 0, 1), "galva", 20); p.box((0.2, 0.05, 7.35), (0.3, 0.1, 0.08), "galva", 0.01)
    for i in range(12): p.cyl((0.12 * (-1) ** i, 0, 2.2 + i * 0.42), (0.34 * (-1) ** i, 0, 2.2 + i * 0.42), 0.01, "galva", n=6)
    p.box((0, 0.165, 1.6), (0.24, 0.02, 0.9), "stripe", 0.004); p.tube([(0, 0.1, 5.6), (0, 0.9, 5.95), (0, 1.35, 5.95)], 0.022, "galva", 8); p.box((0, 1.5, 5.93), (0.16, 0.5, 0.08), "white", 0.03); p.box((0, 1.5, 5.885), (0.12, 0.42, 0.01), "lamp", 0)
    p = new("cone"); p.box((0, 0, 0.02), (0.38, 0.38, 0.04), "cone", 0.012); p.lathe([(0, 0.15), (0.2, 0.115), (0.68, 0.032), (0.7, 0.02)], (0, 0, 0.035), (0, 0, 1), "cone", 24)
    for a, b in ((0.24, 0.36), (0.46, 0.56)): p.lathe([(a, 0.117 - (a - 0.2) * 0.173), (b, 0.117 - (b - 0.2) * 0.173)], (0, 0, 0.037), (0, 0, 1), "white", 24)
    p = new("worklight")  # 三脚つきの作業灯
    for k in range(3): a = k * math.tau / 3 + 0.5; p.cyl((math.cos(a) * 0.55, math.sin(a) * 0.55, 0), (0, 0, 0.95), 0.016, "stripe", n=8); p.cyl((math.cos(a) * 0.28, math.sin(a) * 0.28, 0.46), (0, 0, 0.4), 0.009, "steel", n=6)
    p.cyl((0, 0, 0.4), (0, 0, 1.75), 0.022, "steel", n=10); p.box((0, 0, 1.75), (0.85, 0.05, 0.05), "dark", 0.008)
    for i, x in enumerate((-0.25, 0.25)): p.box((x, 0.05, 1.9), (0.34, 0.09, 0.25), "stripe", 0.02, (-12, 0, 0)); p.box((x, 0.1, 1.89), (0.3, 0.012, 0.21), "lamp", 0.003, (-12, 0, 0)); [p.box((x - 0.12 + k * 0.06, -0.015, 1.91), (0.012, 0.06, 0.22), "dark", 0.002, (-12, 0, 0)) for k in range(5)]
    Part("lamp_0", (0, 0.14, 1.9), p)
    p = new("cavelamp")  # 坑内の壁に付ける灯り
    p.box((0, 0.05, 0), (0.62, 0.1, 0.13), "galva", 0.02); p.box((0, 0.115, 0), (0.54, 0.05, 0.085), "lamp", 0.02); [p.tube([(x, 0.08, -0.07), (x, 0.17, -0.05), (x, 0.17, 0.05), (x, 0.08, 0.07)], 0.004, "steel", 5) for x in (-0.18, 0, 0.18)]
    p = new("conveyor")  # 長さ 3m、y の向き。ベルトの上面は z=1.0
    for s in (-1, 1): p.box((s * 0.42, 0, 0.86), (0.06, 3.0, 0.12), "persimmon", 0.008)
    for y in (-1.0, 0, 1.0):
        p.cyl((-0.16, y, 0.93), (0.16, y, 0.93), 0.045, "steel", n=12)
        for s in (-1, 1): p.cyl((s * 0.17, y, 0.94), (s * 0.4, y, 1.06), 0.045, "steel", n=12)
        p.cyl((-0.36, y + 0.5, 0.66), (0.36, y + 0.5, 0.66), 0.04, "steel", n=10)
    p.box((0, 0, 0.71), (0.7, 3.0, 0.012), "belt", 0)
    p = new("conveyor_foot"); p.box((0, 0, 0.03), (1.15, 0.22, 0.06), "galva", 0.008); [p.box((s * 0.42, 0, 0.0), (0.3, 0.42, 0.08), "plank", 0.01) for s in (-1, 1)]
    p = new("conveyor_leg")  # 高さ1mの脚。使うときに縦へ伸び縮みさせる
    for s in (-1, 1): p.cyl((s * 0.42, 0, 0), (s * 0.42, 0, 1), 0.034, "galva", n=10)
    p.cyl((-0.42, 0, 0.45), (0.42, 0, 0.45), 0.02, "galva", n=8)
    p = new("conveyor_tower")  # 高い支柱の1段。4本の柱と、斜めの筋かい
    for a in (-1, 1):
        for b in (-1, 1): p.cyl((a * 0.42, b * 0.32, 0), (a * 0.42, b * 0.32, 1), 0.034, "galva", n=10)
        p.cyl((a * 0.42, -0.32, 0.02), (a * 0.42, 0.32, 0.98), 0.018, "galva", n=8); p.cyl((-0.42, a * 0.32, 0.02), (0.42, a * 0.32, 0.98), 0.018, "galva", n=8); p.cyl((0.42, a * 0.32, 0.02), (-0.42, a * 0.32, 0.98), 0.018, "galva", n=8)
        p.cyl((a * 0.42, -0.32, 1), (a * 0.42, 0.32, 1), 0.022, "galva", n=8); p.cyl((-0.42, a * 0.32, 1), (0.42, a * 0.32, 1), 0.022, "galva", n=8)
    p = new("conveyor_belt"); p.prism([(-0.4, 1.12), (-0.17, 0.995), (0.17, 0.995), (0.4, 1.12), (0.4, 1.105), (0.17, 0.98), (-0.17, 0.98), (-0.4, 1.105)], -1.5, 1.5, "belt", axis="y", bevel=0)
    p = new("conveyor_head")  # 出口。先端の滑車とシュート
    p.cyl((-0.42, 0, 0.9), (0.42, 0, 0.9), 0.17, "steel", n=20); [p.box((s * 0.46, -0.2, 0.9), (0.06, 0.9, 0.34), "persimmon", 0.02) for s in (-1, 1)]; p.box((0.62, -0.1, 0.9), (0.3, 0.36, 0.3), "dark", 0.04)
    p.prism([(0.16, 1.35), (0.55, 1.15), (0.6, 0.2), (0.56, 0.2), (0.5, 1.1), (0.16, 1.3)], -0.46, 0.46, "persimmon", bevel=0.006)
    p = new("mirror"); p.cyl((0, 0, -0.6), (0, 0, 2.9), 0.045, "cone", n=12); p.lathe([(-0.05, 0.1), (-0.03, 0.4), (0.0, 0.42), (0.03, 0.4)], (0, 0.06, 2.6), (0, 1, -0.12), "cone", 32); p.lathe([(0.028, 0.385), (0.06, 0.25), (0.075, 0.02)], (0, 0.06, 2.6), (0, 1, -0.12), "mirror", 32); p.box((0, 0.1, 3.05), (0.6, 0.3, 0.03), "cone", 0.01)
    p = new("sign_curve"); p.cyl((0, 0, -0.6), (0, 0, 2.6), 0.032, "white", n=10); p.box((0, 0.04, 2.3), (0.62, 0.012, 0.62), "stripe", 0.03, (0, 45, 0)); p.tube([(-0.02, 0.055, 2.05), (-0.02, 0.055, 2.3), (0.1, 0.055, 2.42), (0.1, 0.055, 2.5)], 0.025, "dark", 6)
    p = new("sign_guide"); [p.cyl((x, 0, -0.6), (x, 0, 2.6), 0.045, "galva", n=12) for x in (-0.8, 0.8)]; p.box((0, 0.06, 2.0), (2.4, 0.03, 1.1), "signblue", 0.02); p.box((0, 0.078, 2.0), (2.3, 0.004, 1.0), "white", 0); p.box((0, 0.082, 2.0), (2.26, 0.004, 0.96), "signblue", 0); p.box((0.3, 0.086, 2.2), (0.9, 0.003, 0.12), "white", 0); p.box((0.3, 0.086, 1.85), (1.1, 0.003, 0.1), "white", 0); p.prism([(-0.85, 1.75), (-0.7, 1.75), (-0.7, 2.1), (-0.6, 2.1), (-0.775, 2.32), (-0.95, 2.1), (-0.85, 2.1)], 0.084, 0.088, "white", axis="y", bevel=0)
    p = new("portal_ring")  # 開通した坑口に付くコンクリートの縁（幅8m、高さ6m）
    out = [(-4.9, -0.6), (-4.9, 2.4)] + [(math.cos(a) * 4.9, 2.4 + math.sin(a) * 4.5) for a in [math.pi - math.pi * k / 20 for k in range(1, 20)]] + [(4.9, 2.4), (4.9, -0.6)]
    inn = [(-4.2, -0.6), (-4.2, 2.4)] + [(math.cos(a) * 4.2, 2.4 + math.sin(a) * 3.75) for a in [math.pi - math.pi * k / 20 for k in range(1, 20)]] + [(4.2, 2.4), (4.2, -0.6)]
    for (a, b), (c, d) in zip(zip(out, out[1:]), zip(inn, inn[1:])): p.prism([a, b, d, c], -0.5, 0.9, "concrete", axis="y", bevel=0)
    p.box((0, 0.92, 7.25), (2.4, 0.06, 0.55), "stone", 0.02)
    p = new("stake")  # 目標を示す杭と旗
    p.cyl((0, 0, -0.4), (0, 0, 2.2), 0.028, "white", n=8); p.prism([(0.03, 2.15), (0.75, 1.95), (0.03, 1.7)], -0.004, 0.004, "persimmon", axis="y", bevel=0)
    for z in (0.3, 0.9, 1.5): p.cyl((0, 0, z), (0, 0, z + 0.15), 0.03, "red", n=8)
    p = new("rock_0"); rnd = random.Random(5)
    import bmesh as B; from mathutils import noise as N
    t = B.new(); B.ops.create_icosphere(t, subdivisions=3, radius=0.5)
    for v in t.verts: d = v.co.normalized(); v.co = d * (0.5 + 0.22 * N.noise(d * 1.4 + Vector((3, 1, 2))) + 0.07 * N.noise(d * 4.0)); v.co.z *= 0.72
    p._take(t, "stone")
    p = new("chunk"); t = B.new(); B.ops.create_icosphere(t, subdivisions=1, radius=0.5)
    for v in t.verts: v.co *= 1 + rnd.uniform(-0.28, 0.2); v.co.z *= 0.75
    p._take(t, "stone")

if "village" in want: house_main(); house_small(); barn(); shrine(); busstop(); flush("village")
if "vehicles" in want: bus(); kei(); flush("vehicles")
if "props" in want: smalls(); flush("props")
finish(None)
