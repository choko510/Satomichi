"""古い峠道のもの：石積みの石、迫石、要石、笠石、扁額、駒止めの石、カーブミラー。oldroad.glb になる。
明治の石積みの隧道と、山道のカーブミラーの写真を見て、形と寸法を決めた創作。前は y（ゲームでは -z）。"""
src = open(__file__.replace("oldroad.py", "site.py"), encoding="utf8").read()
exec(compile(src[:src.index("def portal():")].replace('"site.py", "props.py"', '"oldroad.py", "props.py"').replace('"site.py", "kit.py"', '"oldroad.py", "kit.py"'), "site.py", "exec"))
from mathutils import noise as N
mat("mirror", "#C9D3D8", 0.06, 1.0); mat("orange", "#E8641A", 0.4, 0)

def block(p, size, m, seed, corners=None, rough=0.036, bulge=0.045, n=9, bev=0.022):
    """切り石。面はのみで荒く割ったままで、角が少し欠けている。corners は前から見た四隅（横、縦）。"""
    w, d, h = size; c = corners or [(-w / 2, -h / 2), (w / 2, -h / 2), (w / 2, h / 2), (-w / 2, h / 2)]
    o = Vector((seed * 7.3, seed * 3.1, seed * 1.7)); t = bmesh.new(); g = {}
    def at(a, b): return ((c[0][0] * (1 - a) + c[1][0] * a) * (1 - b) + (c[3][0] * (1 - a) + c[2][0] * a) * b, (c[0][1] * (1 - a) + c[1][1] * a) * (1 - b) + (c[3][1] * (1 - a) + c[2][1] * a) * b)
    cx = sum(q[0] for q in c) / 4; cz = sum(q[1] for q in c) / 4
    cut = lambda i: [0, 0.045][i] if i < 2 else ([1, 0.955][n - i] if n - i < 2 else i / n)
    for i in range(n + 1):
        for j in range(n + 1):
            x, z = at(cut(i), cut(j)); e = min(i, j, n - i, n - j); corner = (i in (0, n)) and (j in (0, n))
            v = Vector((x, 0, z)); k = N.noise(v * 5 + o); q = N.noise(v * 13 + o * 2)
            y = d / 2 + (0 if e == 0 else bulge * min(1, e / 2) + rough * k + rough * 0.6 * q); y -= bev if e == 0 else 0
            s = 1 - (0.012 if e == 0 else 0) - (0.04 if corner else 0) - 0.01 * abs(q) * (e == 0)
            g[i, j] = t.verts.new((cx + (x - cx) * s, y, cz + (z - cz) * s))
    F = [t.faces.new((g[i, j], g[i, j + 1], g[i + 1, j + 1], g[i + 1, j])) for i in range(n) for j in range(n)]
    rim = [(i, 0) for i in range(n)] + [(n, j) for j in range(n)] + [(i, n) for i in range(n, 0, -1)] + [(0, j) for j in range(n, 0, -1)]
    back = [t.verts.new((cx + (g[q].co.x - cx) * 0.94, -d / 2, cz + (g[q].co.z - cz) * 0.94)) for q in rim]
    for a in range(len(rim)):
        b = (a + 1) % len(rim); t.faces.new((g[rim[a]], g[rim[b]], back[b], back[a]))
    t.faces.new(back[::-1]); bmesh.ops.recalc_face_normals(t, faces=t.faces)
    p._take(t, m)

for k in range(6): p = new(f"old_stone_{k}"); block(p, (0.62, 0.40, 0.34), ["stone", "stone", "ash", "stone", "old", "stone"][k], k + 1)
# 迫石。内側の半径 1.5m の半円を 13 に割る。原点は円の中心
R0, R1, K = 1.485, 2.02, 13; a = math.pi / K / 2 - 0.004
def wedge(r0, r1, a): return [(-math.sin(a) * r0, math.cos(a) * r0), (math.sin(a) * r0, math.cos(a) * r0), (math.sin(a) * r1, math.cos(a) * r1), (-math.sin(a) * r1, math.cos(a) * r1)]
for k in range(3): p = new(f"old_arch_{k}"); block(p, (0.4, 0.52, 0.5), "stone", 11 + k, wedge(R0, R1, a), 0.02, 0.03)
p = new("old_key"); block(p, (0.4, 0.66, 0.6), "ash", 17, wedge(R0 - 0.03, R1 + 0.16, a * 1.04), 0.012, 0.03)
for k in range(2): p = new(f"old_cap_{k}"); block(p, (0.92, 0.62, 0.22), ["ash", "stone"][k], 21 + k, None, 0.01, 0.012)
# 扁額：右から左へ読む、彫り込んだ文字
p = new("old_plaque"); block(p, (1.9, 0.24, 0.66), "ash", 31, None, 0.004, 0.0, 9, 0.02)
for x, z, w, h in ((0, 0.285, 1.78, 0.05), (0, -0.285, 1.78, 0.05), (0.865, 0, 0.05, 0.62), (-0.865, 0, 0.05, 0.62)): p.box((x, 0.125, z), (w, 0.05, h), "ash", 0.012)
text(p, "道 隧 里 古", (0, 0.127, 0.03), 0.37, "ink", depth=0.003, wide=1.5); text(p, "明治三十四年竣功", (0.0, 0.127, -0.205), 0.075, "ink", depth=0.003)
# 駒止めの石：崖の側に並ぶ、角のとれた低い石柱
for k in range(2): p = new(f"old_guard_{k}"); block(p, (0.32, 0.30, 0.95), ["stone", "old"][k], 41 + k, [(-0.16, -0.3), (0.16, -0.3), (0.13, 0.62 - 0.05 * k), (-0.12, 0.6)], 0.014, 0.02)

# カーブミラー：橙の柱、うすいひさしの付いた丸い鏡、注意の札
p = new("curve_mirror"); H = 2.75
p.cyl((0, 0, -0.35), (0, 0, H + 0.25), 0.0382, "orange", n=20); p.f.lathe([(0, 0.0385), (0.01, 0.036), (0.022, 0.0)], (0, 0, H + 0.25), (0, 0, 1), "orange", 20)
p.lathe([(0, 0.2), (0.03, 0.2), (0.05, 0.17), (0.055, 0.0)], (0, 0, -0.02), (0, 0, 1), "concrete", 24)
C = Vector((0, 0.13, H - 0.12)); D = Vector((0, 1, -0.12)).normalized()
R = 0.4; dome = [(0.07 * (1 - (r / R) ** 2), r) for r in [R * i / 16 for i in range(16, -1, -1)]]
p.lathe([(-0.05, 0.05), (-0.05, 0.12), (-0.02, 0.30), (-0.004, R + 0.012), (0.012, R + 0.03), (0.02, R + 0.022), (0.016, R)], C, D, "orange", 56, cap=False)
p.lathe([(z + 0.012, max(r, 0.001)) for z, r in dome], C, D, "mirror", 56, cap=False)
# ひさし。鏡の上半分を覆う
up = Vector((0, 0.12, 1)).normalized(); X = Vector((1, 0, 0)); t = bmesh.new(); rows = []
for y in (-0.01, 0.10, 0.19):
    rows.append([[t.verts.new(C + D * (y * (0.35 + 0.65 * math.sin(a))) + (X * math.cos(a) + up * math.sin(a)) * (R + 0.034 + o)) for a in [math.radians(8 + 164 * i / 28) for i in range(29)]] for o in (0, 0.005)])
for r0, r1 in zip(rows, rows[1:]):
    for s in (0, 1): [t.faces.new((r0[s][i], r0[s][i + 1], r1[s][i + 1], r1[s][i])) for i in range(28)]
[t.faces.new((rows[2][0][i], rows[2][0][i + 1], rows[2][1][i + 1], rows[2][1][i])) for i in range(28)]
bmesh.ops.recalc_face_normals(t, faces=t.faces); p._take(t, "orange")
for z in (H - 0.02, H - 0.24): p.f.lathe([(-0.018, 0.05), (0.018, 0.05)], (0, 0, z), (0, 0, 1), "galva", 20); p.f.box((0, 0.06, z), (0.05, 0.07, 0.034), "galva", 0.004); p.bolts([(0.046, 0.045, z), (-0.046, 0.045, z)], (0, 1, 0), 0.008, "steel")
E = Face((0, 0.052, 1.95), (-1, 0, 0), (0, 0, 1)); fbox(p, E, 0, 0, 0, (0.16, 0.5, 0.008), "white", 0.003); text(p, "注\n意", (0, 0.0575, 1.96), 0.13, "signred", depth=0.0008)
for z in (1.78, 2.13): p.f.box((0, 0.043, z), (0.09, 0.012, 0.022), "galva", 0.003)
flush("oldroad", (2048, 0.012, 32))
finish(None)
