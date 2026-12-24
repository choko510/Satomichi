"""モデル作りの共通の道具。利用者の開いているシーンには触れず、専用のシーンを作って使う。
座標は Blender の向き（x 右、y 前、z 上）で書き、glTF で y 上・-z 前になる。"""
import bpy, bmesh, math, os, random
from mathutils import Vector, Matrix, Euler
from mathutils.bvhtree import BVHTree

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))) if "__file__" in globals() else "."
OUT = os.path.join(ROOT, "assets", "models")

def scene(name):
    """自分で作った古いシーン（satomichi_*）だけを片づけて、新しく作る。"""
    import logging; logging.disable(logging.INFO)
    for old in [x for x in bpy.data.scenes if x.name.startswith("satomichi_")]:
        for o in list(old.objects):
            d = o.data; bpy.data.objects.remove(o, do_unlink=True)
            if isinstance(d, bpy.types.Mesh) and d.users == 0: bpy.data.meshes.remove(d)
        bpy.data.scenes.remove(old)
    s = bpy.data.scenes.new("satomichi_" + name)
    bpy.context.window.scene = s
    return s

def finish(home):
    """もとのシーンへ戻し、使い終わったメッシュを片づける。"""
    own = [s for s in bpy.data.scenes if not s.name.startswith("satomichi_")]
    if own: bpy.context.window.scene = own[0]

MATS = {}
def mat(name, color, rough=0.5, metal=0.0, emit=None, power=0.0, alpha=1.0, tex=None, nor=None, rmo=None, double=False, cut=None):
    m = bpy.data.materials.get("sm_" + name)
    if m: bpy.data.materials.remove(m)
    m = bpy.data.materials.new("sm_" + name)
    m.use_nodes = True
    nt = m.node_tree
    b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    if isinstance(color, str):
        c = [int(color[i:i+2], 16) / 255 for i in (1, 3, 5)]
        color = [((v + 0.055) / 1.055) ** 2.4 if v > 0.04045 else v / 12.92 for v in c]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    b.inputs["Alpha"].default_value = alpha
    if alpha < 1: m.surface_render_method = "BLENDED"
    if emit:
        b.inputs["Emission Color"].default_value = (*emit, 1)
        b.inputs["Emission Strength"].default_value = power
    def image(path, data=False):
        n = nt.nodes.new("ShaderNodeTexImage"); n.image = bpy.data.images.load(path, check_existing=True)
        if data: n.image.colorspace_settings.name = "Non-Color"
        return n
    if tex:
        n = image(tex); nt.links.new(n.outputs["Color"], b.inputs["Base Color"])
        if cut is not None: nt.links.new(n.outputs["Alpha"], b.inputs["Alpha"])
    if nor:
        n = image(nor, True); k = nt.nodes.new("ShaderNodeNormalMap")
        nt.links.new(n.outputs["Color"], k.inputs["Color"]); nt.links.new(k.outputs["Normal"], b.inputs["Normal"])
    m.use_backface_culling = not double
    MATS[name] = m
    return m

def round_(n, r):
    """丸い物の分割数。多角形と円のずれを 0.6mm までに抑える。ナットのような角の物（9以下）は、そのまま。"""
    return n if n < 10 else max(n, min(80, math.ceil(math.pi / math.acos(1 - min(0.5, 0.0006 / max(r, 1e-4))))))

class Part:
    """1つの部品。形を足していき、最後に1つのメッシュにする。原点は回転の軸に置く。"""
    def __init__(self, name, at=(0, 0, 0), parent=None):
        self.name, self.at, self.parent = name, Vector(at), parent
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("UVMap")
        self.mats, self.kids = [], []
        self.obj = None
        if parent: parent.kids.append(self)
    @property
    def f(self):
        """ボルトやホースなどの細部を入れる子の部品。離れると描かれず、影も落とさない（props.rs の `fine_`）。"""
        if self.name.startswith("fine_"): return self
        if not getattr(self, "_fine", None): self._fine = Part("fine_" + self.name, (0, 0, 0), self)
        return self._fine
    def lod(self, kind):
        """近く用（near_）と遠く用（far_）の形。離れると入れ替わる（props.rs）。"""
        q = next((c for c in self.kids if c.name == f"{kind}_{self.name}"), None); return q or Part(f"{kind}_{self.name}", (0, 0, 0), self)
    def world(self):
        return self.at + (self.parent.world() if self.parent else Vector())
    def _mi(self, m):
        if m not in self.mats: self.mats.append(m)
        return self.mats.index(m)
    def _take(self, tmp, m, bevel=0.0, seg=2, smooth=None, mtx=None, local=False):
        """tmp を部品へ移す。座標は全体座標で書き、部品の原点の分を引く。"""
        if bevel > 0:
            # 大きな丸みほど細かく割る。近くで見ても角ばらない
            seg = max(seg, 5 if bevel >= 0.05 else 4 if bevel >= 0.03 else 3 if bevel >= 0.012 else seg)
            es = [e for e in tmp.edges if len(e.link_faces) == 2 and e.calc_face_angle(0) > 0.6]
            bmesh.ops.bevel(tmp, geom=es, offset=bevel, segments=seg, profile=0.6, affect="EDGES", clamp_overlap=True)
        if mtx: bmesh.ops.transform(tmp, matrix=mtx, verts=tmp.verts)
        if not local: bmesh.ops.translate(tmp, vec=-self.world(), verts=tmp.verts)
        me = bpy.data.meshes.new("tmp"); tmp.to_mesh(me); tmp.free()
        n = len(self.bm.faces)
        self.bm.from_mesh(me); bpy.data.meshes.remove(me)
        self.bm.faces.ensure_lookup_table()
        i = self._mi(m)
        for f in self.bm.faces[n:]:
            f.material_index = i; f.smooth = True
        return self
    def box(self, c, s, m, bevel=0.02, rot=None, seg=2, taper=None):
        t = bmesh.new(); bmesh.ops.create_cube(t, size=1)
        for v in t.verts:
            if taper and v.co.z > 0: v.co.x *= taper[0]; v.co.y *= taper[1]
            v.co = Vector(v.co[i] * s[i] for i in range(3))
        r = Euler([math.radians(a) for a in rot]).to_matrix().to_4x4() if rot else Matrix()
        return self._take(t, m, min(bevel, min(s) * 0.45), seg, mtx=Matrix.Translation(c) @ r)
    def cyl(self, a, b, r, m, r2=None, n=20, bevel=0.0, caps=True):
        a, b = Vector(a), Vector(b); d = b - a; n = round_(n, max(r, r2 or 0))
        t = bmesh.new()
        bmesh.ops.create_cone(t, cap_ends=caps, cap_tris=False, segments=n, radius1=r, radius2=r if r2 is None else r2, depth=d.length)
        q = Vector((0, 0, 1)).rotation_difference(d.normalized()).to_matrix().to_4x4()
        return self._take(t, m, bevel, 2, mtx=Matrix.Translation((a + b) / 2) @ q)
    def ball(self, c, r, m, s=(1, 1, 1), n=16):
        n = round_(n, r); t = bmesh.new(); bmesh.ops.create_uvsphere(t, u_segments=n, v_segments=n // 2, radius=r)
        return self._take(t, m, mtx=Matrix.Translation(c) @ Matrix.Diagonal((*s, 1)))
    def prism(self, pts, x0, x1, m, axis="x", bevel=0.015, seg=2):
        """横から見た輪郭（y, z）を x0〜x1 に押し出す。axis='y' なら輪郭は (x, z)、'z' なら (x, y)。"""
        t = bmesh.new()
        f = {"x": lambda p, k: (k, p[0], p[1]), "y": lambda p, k: (p[0], k, p[1]), "z": lambda p, k: (p[0], p[1], k)}[axis]
        a = [t.verts.new(f(p, x0)) for p in pts]; b = [t.verts.new(f(p, x1)) for p in pts]
        t.faces.new(a); t.faces.new(b[::-1])
        for i in range(len(pts)):
            j = (i + 1) % len(pts); t.faces.new((a[j], a[i], b[i], b[j]))
        bmesh.ops.recalc_face_normals(t, faces=t.faces)
        return self._take(t, m, bevel, seg)
    def tube(self, pts, r, m, n=10, smooth=True):
        """折れ線に沿った管。手すりやホースに使う。"""
        P = [Vector(p) for p in pts]; n = round_(n, r)
        if smooth and len(P) > 2:
            for _ in range(2):
                Q = [P[0]]
                for a, b in zip(P, P[1:]): Q += [a.lerp(b, 0.25), a.lerp(b, 0.75)]
                P = Q + [P[-1]]
        t = bmesh.new(); rings = []
        up = Vector((0.3, 0.2, 1)).normalized()
        for i, p in enumerate(P):
            d = (P[min(i + 1, len(P) - 1)] - P[max(i - 1, 0)]).normalized()
            x = d.cross(up)
            if x.length < 1e-3: x = d.cross(Vector((1, 0, 0)))
            x.normalize(); y = d.cross(x); up = -y if (-y).dot(up) > 0 else y
            rings.append([t.verts.new(p + (x * math.cos(k * 2 * math.pi / n) + y * math.sin(k * 2 * math.pi / n)) * r) for k in range(n)])
        for A, B in zip(rings, rings[1:]):
            for k in range(n): t.faces.new((A[k], A[(k + 1) % n], B[(k + 1) % n], B[k]))
        t.faces.new(rings[0][::-1]); t.faces.new(rings[-1])
        bmesh.ops.recalc_face_normals(t, faces=t.faces)
        return self._take(t, m)
    def lathe(self, prof, a, d, m, n=28, bevel=0.0, cap=True):
        """輪郭（軸方向の位置、半径）を軸のまわりに回す。"""
        a, d = Vector(a), Vector(d).normalized(); n = round_(n, max(r for _, r in prof))
        t = bmesh.new(); rings = []
        q = Vector((0, 0, 1)).rotation_difference(d).to_matrix()
        for z, r in prof:
            rings.append([t.verts.new(a + q @ Vector((r * math.cos(k * 2 * math.pi / n), r * math.sin(k * 2 * math.pi / n), z))) for k in range(n)])
        for A, B in zip(rings, rings[1:]):
            for k in range(n): t.faces.new((A[k], A[(k + 1) % n], B[(k + 1) % n], B[k]))
        if cap: t.faces.new(rings[0][::-1]); t.faces.new(rings[-1])
        else:
            for k in range(n): t.faces.new((rings[-1][k], rings[-1][(k + 1) % n], rings[0][(k + 1) % n], rings[0][k]))
        bmesh.ops.recalc_face_normals(t, faces=t.faces)
        return self._take(t, m, bevel)
    def batch(self, make, places, m):
        """同じ形をたくさん置く。make(bmesh) で1つ作り、places の行列ごとに写す。"""
        t = bmesh.new(); make(t); me = bpy.data.meshes.new("one"); t.to_mesh(me); t.free()
        a = bmesh.new()
        for q in places:
            n = len(a.verts); a.from_mesh(me); a.verts.ensure_lookup_table(); bmesh.ops.transform(a, matrix=q, verts=a.verts[n:])
        bpy.data.meshes.remove(me); return self._take(a, m)
    def panel(self, F, outer, holes, th, m, bevel=0.006, seg=3, c=0.0):
        """穴のある板。輪郭（面 F の上の u, v）と穴を、縁を丸めて厚み th の板にする。運転室の枠や扉に使う。"""
        from mathutils.geometry import tessellate_polygon
        def turn(P): return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(P, P[1:] + P[:1]))
        loops = [list(outer) if turn(outer) > 0 else list(outer)[::-1]] + [list(h) if turn(h) < 0 else list(h)[::-1] for h in holes]
        def inset(P, o):
            """進む向きの左へ o だけ寄せる。外の輪郭は縮み、穴は広がる"""
            Q = []
            for i, p in enumerate(P):
                a, b = Vector(P[i - 1]), Vector(P[(i + 1) % len(P)]); p = Vector(p); e, g = (p - a).normalized(), (b - p).normalized(); n = Vector((-e.y - g.y, e.x + g.x))
                n = n.normalized() if n.length > 1e-6 else Vector((-e.y, e.x)); Q.append(p + n * o / max(0.5, n.dot(Vector((-e.y, e.x)))))
            return Q
        steps = [(bevel * (1 - math.cos(k * math.pi / 2 / seg)), th - bevel + bevel * math.sin(k * math.pi / 2 / seg)) for k in range(seg + 1)] if bevel else [(0, th)]
        t = bmesh.new(); rows = [[[t.verts.new((q.x, q.y, z)) for q in (inset(P, o) if o else [Vector(p) for p in P])] for P in loops] for o, z in [(0, 0.0)] + steps]
        for A, B in zip(rows, rows[1:]):
            for a, b in zip(A, B):
                for i in range(len(a)): j = (i + 1) % len(a); t.faces.new((a[i], a[j], b[j], b[i]))
        for row, up in ((rows[-1], 1), (rows[0], 0)):
            flat = [v for l in row for v in l]
            for tri in tessellate_polygon([[v.co.copy() for v in l] for l in row]):
                q = [flat[i] for i in tri]
                if len(set(q)) < 3: continue
                n = (q[1].co - q[0].co).cross(q[2].co - q[0].co).z
                if abs(n) < 1e-12: continue
                try: t.faces.new(q if (n > 0) == bool(up) else q[::-1])
                except ValueError: pass
        return self._take(t, m, mtx=F.m(0, 0, c))
    def rim(self, F, loop, w, th, m, c=0.0):
        """輪郭に沿う、断面が丸い帯。窓を押さえるゴムや、折り返した縁に使う。"""
        n = len(loop); t = bmesh.new(); R = []
        for i in range(n):
            a, p, b = Vector(loop[i - 1]), Vector(loop[i]), Vector(loop[(i + 1) % n]); e, g = (p - a).normalized(), (b - p).normalized(); k = Vector((-e.y - g.y, e.x + g.x)); k = k.normalized() if k.length > 1e-6 else Vector((-e.y, e.x))
            R.append([t.verts.new((p.x + k.x * math.cos(q) * w / 2, p.y + k.y * math.cos(q) * w / 2, math.sin(q) * th)) for q in [math.pi * j / 6 for j in range(7)]])
        for a, b in zip(R, R[1:] + R[:1]):
            for j in range(6): t.faces.new((a[j], a[j + 1], b[j + 1], b[j]))
        t.normal_update()
        if sum(f.normal.z * f.calc_area() for f in t.faces) < 0: bmesh.ops.reverse_faces(t, faces=t.faces)
        return self._take(t, m, mtx=F.m(0, 0, c))
    def quad(self, pts, m, uv=((0, 0), (1, 0), (1, 1), (0, 1))):
        vs = [self.bm.verts.new(Vector(p) - self.world()) for p in pts]
        f = self.bm.faces.new(vs); f.material_index = self._mi(m); f.smooth = True
        for l, c in zip(f.loops, uv): l[self.uv].uv = c
        return f
    def bolts(self, pts, d, r, m):
        d = Vector(d).normalized()
        q = Vector((0, 0, 1)).rotation_difference(d).to_matrix().to_4x4(); rnd = random.Random(len(pts))
        # 座金と六角の頭。向きは1本ずつ違う
        def washer(t): bmesh.ops.create_cone(t, cap_ends=True, segments=12, radius1=r * 1.5, radius2=r * 1.4, depth=r * 0.3)
        def head(t): bmesh.ops.create_cone(t, cap_ends=True, segments=6, radius1=r, radius2=r * 0.93, depth=r * 0.8)
        spots = [Matrix.Translation(Vector(p)) @ q @ Matrix.Rotation(rnd.random() * 2, 4, "Z") for p in pts]
        f = self.f; f.batch(washer, [s @ Matrix.Translation((0, 0, r * 0.1)) for s in spots], m); f.batch(head, [s @ Matrix.Translation((0, 0, r * 0.55)) for s in spots], m)
        return self

def build(part, sc, top=None):
    """部品をオブジェクトにする。鋭い角はそのまま、丸い所はなめらかに見せる。"""
    if part.parent is None: build.all = []
    me = bpy.data.meshes.new(part.name)
    for f in part.bm.faces: f.normal_update()
    for e in part.bm.edges:
        if len(e.link_faces) == 2 and e.calc_face_angle(0) > math.radians(38): e.smooth = False
    part.bm.to_mesh(me); part.bm.free()
    for m in part.mats: me.materials.append(m if not isinstance(m, str) else MATS[m])
    o = bpy.data.objects.new(part.name, me if len(me.vertices) else None)
    sc.collection.objects.link(o)
    o.location = part.at
    if part.parent: o.parent = part.parent.obj
    part.obj = o; build.all.append(o)
    if len(me.vertices):
        w = o.modifiers.new("w", "WEIGHTED_NORMAL"); w.keep_sharp = True; w.weight = 80
    for k in part.kids: build(k, sc)
    return build.all

def shade(objs, rays=24, reach=1.6, floor=True, only=None):
    """頂点色に R=遮蔽（すき間の暗さ）、G=角の出っぱり（塗装のはげ）を焼き込む。"""
    bpy.context.view_layer.update()
    # 近く用と遠く用の形は、同じ所に重なっている。互いに影にならないよう、別々に焼く
    pair = [o for o in objs if o.name.startswith(("near_", "far_"))]
    if pair and not getattr(shade, "split", False):
        shade.split = True
        try:
            shade([o for o in objs if not o.name.startswith("far_")], rays, reach, floor); shade([o for o in objs if not o.name.startswith("near_")], rays, reach, floor, [o for o in objs if o.name.startswith("far_")])
        finally: shade.split = False
        return
    V, F = [], []
    for o in objs:
        if o.type != "MESH": continue
        b = len(V); V += [o.matrix_world @ v.co for v in o.data.vertices]
        F += [[b + i for i in p.vertices] for p in o.data.polygons]
    if floor:
        z = min(v.z for v in V) - 0.02; b = len(V)
        V += [Vector((x, y, z)) for x, y in ((-30, -30), (30, -30), (30, 30), (-30, 30))]; F.append([b, b + 1, b + 2, b + 3])
    tree = BVHTree.FromPolygons(V, F)
    rnd = random.Random(1); dirs = []
    for k in range(rays):
        z = 1 - (k + 0.5) / rays; a = k * 2.39996
        dirs.append(Vector((math.sqrt(1 - z * z) * math.cos(a), math.sqrt(1 - z * z) * math.sin(a), z)))
    for o in only or objs:
        if o.type != "MESH": continue
        me = o.data; mw = o.matrix_world
        bm = bmesh.new(); bm.from_mesh(me)
        # 大きな面は、角だけでは陰のつき方が分からないので、細かく割っておく
        if not o.name.startswith(("fine_", "far_")):
            for lim in (3.2, 1.6, 0.9):
                es = [e for e in bm.edges if e.calc_length() > lim]
                if es: bmesh.ops.subdivide_edges(bm, edges=es, cuts=1, use_grid_fill=True)
        layer = bm.loops.layers.float_color.new("Color")
        def open_(p, n):
            q = Vector((0, 0, 1)).rotation_difference(n); hit = 0.0
            for d in dirs:
                h = tree.ray_cast(p, q @ d, reach)
                if h[0] is not None: hit += 1 - h[3] / reach * 0.8
            return max(0.0, 1 - hit / rays * 1.15)
        for v in bm.verts:
            n = v.normal.normalized() if v.normal.length > 0 else Vector((0, 0, 1))
            ao = None
            edge = max((e.calc_face_angle(0) for e in v.link_edges if len(e.link_faces) == 2 and e.is_convex), default=0)
            size = min((e.calc_length() for e in v.link_edges), default=1)
            g = min(1.0, max(0.0, (edge - 0.25) * 1.6)) if size < 0.06 else 0.0
            for l in v.link_loops:
                # はげるのは、面取りなどの細い面だけ。広い面にも付けると、はげが迷彩のように面いっぱいに広がる
                wide = l.face.calc_area() / max(1e-6, max(e.calc_length() for e in l.face.edges)) > 0.03
                # 広い面の角は、柱などに埋まっていることが多い。面の内側へ少し寄った所で計る
                c = l.face.calc_center_median() - v.co
                if c.length > 0.22 and l.face.calc_area() > 0.05: a = open_(mw @ (v.co + c * min(0.3, 0.13 / c.length)) + l.face.normal * 0.01, l.face.normal)
                else: ao = open_(mw @ v.co + n * 0.01, n) if ao is None else ao; a = ao
                l[layer] = (a, 0.0 if wide else g, 0, 1)
        bm.to_mesh(me); bm.free()
        me.color_attributes.active_color_index = 0; me.color_attributes.render_color_index = 0

# 絵に焼かない素材：透ける物、光る物、薄い字や札
BARE = {"glass", "window", "lamp", "screen", "ui_white", "ui_amber", "ui_green", "red", "amber", "ink", "tag", "mirror", "petal", "leaf"}
def atlas(name, size=4096, edge=0.012, spp=48):
    """大きな部品の陰、角のすり減り、すき間の汚れを、1枚の絵に焼く。頂点だけでは粗くて、大きな鉄板がのっぺりする。
    R 空の見え方、G 出っぱった角、B すき間。小さな部品と、離れて見る形は、今までどおり頂点色を使う（2つめの UV が負）。"""
    import subprocess, time
    objs = [o for o in bpy.context.scene.objects if o.type == "MESH"]; use = []; t0 = time.time()
    for o in objs:
        me = o.data; uv = me.uv_layers.new(name="atlas") if "atlas" not in me.uv_layers else me.uv_layers["atlas"]
        uv.data.foreach_set("uv", [-1.0] * (len(me.loops) * 2)); me.uv_layers.active = uv
        if o.name.startswith(("fine_", "far_", "near_")): continue
        bm = bmesh.new(); bm.from_mesh(me); bm.faces.ensure_lookup_table(); seen = set(); n = 0
        bad = {i for i, m in enumerate(me.materials) if m and m.name[3:].split(".")[0] in BARE}
        for f in bm.faces: f.select_set(False)
        for f in bm.faces:
            if f.index in seen: continue
            stack, own = [f], []; seen.add(f.index)
            while stack:
                g = stack.pop(); own.append(g)
                for e in g.edges:
                    for h in e.link_faces:
                        if h.index not in seen: seen.add(h.index); stack.append(h)
            P = [v.co for g in own for v in g.verts]; s = Vector(max(p[i] for p in P) - min(p[i] for p in P) for i in range(3))
            if s.length < 0.16 or f.material_index in bad: continue
            for g in own: g.select_set(True); n += 1
        bm.select_flush_mode(); bm.to_mesh(me); bm.free()
        if n: use.append(o)
    if not use: return
    bpy.ops.object.select_all(action="DESELECT")
    for o in use: o.select_set(True)
    bpy.context.view_layer.objects.active = use[0]
    bpy.ops.object.mode_set(mode="EDIT"); bpy.context.tool_settings.mesh_select_mode = (False, False, True)
    bpy.ops.uv.smart_project(angle_limit=math.radians(60), island_margin=0.0, area_weight=0.0, correct_aspect=False, scale_to_bounds=False)
    bpy.ops.uv.select_all(action="SELECT"); bpy.ops.uv.average_islands_scale()
    bpy.ops.uv.pack_islands(rotate=True, rotate_method="CARDINAL", margin_method="FRACTION", margin=1.6 / size, shape_method="AABB")
    bpy.ops.object.mode_set(mode="OBJECT"); t1 = time.time()
    img = bpy.data.images.new("atlas_" + name, size, size, alpha=False, float_buffer=False); img.colorspace_settings.name = "Non-Color"
    m = bpy.data.materials.new("bake"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear(); N = nt.nodes.new
    out, em, mix, tex = N("ShaderNodeOutputMaterial"), N("ShaderNodeEmission"), N("ShaderNodeCombineColor"), N("ShaderNodeTexImage"); tex.image = img; nt.nodes.active = tex
    def ao(dist, inside=False):
        q = N("ShaderNodeAmbientOcclusion"); q.samples = 1; q.inside = inside; q.only_local = inside; q.inputs["Distance"].default_value = dist; return q.outputs["AO"]
    def math_(op, a, b):
        q = N("ShaderNodeMath"); q.operation = op
        for i, v in enumerate((a, b)):
            if isinstance(v, (int, float)): q.inputs[i].default_value = v
            else: nt.links.new(v, q.inputs[i])
        return q.outputs[0]
    def turned(r):
        """まわりで面の向きが変わっているか。薄い板の広い面は裏が近いだけなので、角に数えない。"""
        b, g, d = N("ShaderNodeBevel"), N("ShaderNodeNewGeometry"), N("ShaderNodeVectorMath"); b.samples = 8; b.inputs["Radius"].default_value = r; d.operation = "DOT_PRODUCT"
        nt.links.new(b.outputs[0], d.inputs[0]); nt.links.new(g.outputs["Normal"], d.inputs[1]); return math_("MULTIPLY", math_("SUBTRACT", 1.0, d.outputs["Value"]), 2.5)
    nt.links.new(math_("MULTIPLY", math_("ADD", ao(0.4), ao(1.4)), 0.5), mix.inputs[0]); nt.links.new(math_("MULTIPLY", math_("SUBTRACT", 1.0, ao(edge, True)), turned(edge)), mix.inputs[1]); nt.links.new(math_("SUBTRACT", 1.0, ao(0.05)), mix.inputs[2])
    nt.links.new(mix.outputs[0], em.inputs[0]); nt.links.new(em.outputs[0], out.inputs[0])
    keep = {o: [s.material for s in o.material_slots] for o in objs}
    for o in objs:
        for s in o.material_slots: s.material = m
    s = bpy.context.scene; s.view_settings.view_transform = "Raw"; s.render.use_persistent_data = True; s.render.engine = "CYCLES"; s.cycles.samples = spp; s.cycles.use_denoising = False; s.render.threads_mode = "FIXED"; s.render.threads = 8
    # 遊んでいる間は画面を引っかけないよう、GPU を使わない
    busy = b"game.exe" in subprocess.run(["tasklist"], capture_output=True).stdout
    s.cycles.device = "CPU"
    if not busy:
        c = bpy.context.preferences.addons["cycles"].preferences; c.compute_device_type = "OPTIX"; c.get_devices()
        for d in c.devices: d.use = d.type == "OPTIX"
        s.cycles.device = "GPU"
    def root(o):
        while o.parent: o = o.parent
        return o
    groups = {}
    for o in objs: groups.setdefault(root(o).name, []).append(o)
    P = [o.matrix_world @ Vector(c) for o in objs for c in o.bound_box]
    me = bpy.data.meshes.new("floor"); me.from_pydata([(x * 40, y * 40, 0) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))], [], [(0, 1, 2, 3)]); floor = bpy.data.objects.new("floor", me); s.collection.objects.link(floor)
    s.render.bake.margin = 3; s.render.bake.use_clear = False
    for g, own in groups.items():
        sel = [o for o in own if o in use]
        if not sel: continue
        for o in objs: o.hide_render = o not in own or o.name.startswith("far_") or any(k and k.name[3:].split(".")[0] == "glass" for k in keep[o]) and len(keep[o]) == 1
        floor.location.z = min((o.matrix_world @ Vector(c)).z for o in own for c in o.bound_box) - 0.01
        bpy.ops.object.select_all(action="DESELECT")
        for o in sel: o.select_set(True)
        bpy.context.view_layer.objects.active = sel[0]; bpy.ops.object.bake(type="EMIT", margin=3, use_clear=False)
    bpy.data.objects.remove(floor)
    for o in objs:
        o.hide_render = False
        for q, k in zip(o.material_slots, keep[o]): q.material = k
    q = s.render.image_settings; q.file_format = "JPEG"; q.quality = 93; q.color_mode = "RGB"; img.save_render(os.path.join(OUT, f"atlas_{name}.jpg"), scene=s, quality=93)
    fill = sum(abs(sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(u, u[1:] + u[:1]))) / 2 for o in use for u in [[tuple(o.data.uv_layers["atlas"].data[i].uv) for i in p.loop_indices] for p in o.data.polygons] if u[0][0] >= 0)
    print(f"atlas {name}: 展開 {t1 - t0:.0f}秒、焼き込み {time.time() - t1:.0f}秒（{s.cycles.device}）、使っている面 {fill * 100:.0f}%")

def export(name, objs, draco=False, bake=None):
    if bake: atlas(name, *bake)
    # 使わない UV を外す。瓦の1枚ずつのような点の多い形が、3割ほど軽くなる
    for me in {o.data for o in objs if o.type == "MESH"}:
        for l in list(me.uv_layers):
            a = [0.0] * (len(me.loops) * 2); l.data.foreach_get("uv", a)
            if max(a, default=0) <= 0 and min(a, default=0) >= -1: me.uv_layers.remove(l)
    os.makedirs(OUT, exist_ok=True)
    for o in bpy.context.view_layer.objects: o.select_set(False)
    for o in objs: o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    path = os.path.join(OUT, name + ".glb")
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", use_selection=True, use_active_scene=True, export_apply=True, export_yup=True,
        export_vertex_color="ACTIVE", export_all_vertex_colors=False, export_animations=False, export_skins=False, export_morph=False,
        export_image_format="AUTO", export_extras=True)
    tris = sum(sum(len(p.vertices) - 2 for p in o.data.polygons) for o in objs if o.type == "MESH")
    print(f"{name}: {tris} 面 {os.path.getsize(path)//1024} KB")

# ================================================================ 細部の部品集
# 実物の写真で見られる作りをもとにした、どの品目にも使う細かい部品。会社名や商品名は入れない。
for n_, c_, r_, m_ in [("dark", "#2B2D2E", 0.62, 0), ("frame", "#3A3D3F", 0.55, 0.3), ("steel", "#8C8F90", 0.34, 0.95), ("worn", "#6B665F", 0.5, 0.85), ("chrome", "#D4D6D8", 0.12, 1.0), ("rubber", "#1A1A1A", 0.88, 0),
                       ("galva", "#A9AEAF", 0.45, 0.8), ("tag", "#E3B21C", 0.5, 0), ("ink", "#17181A", 0.6, 0), ("copper", "#8A5A34", 0.45, 0.8)]: mat(n_, c_, r_, m_)
FONT_ = os.path.join(ROOT, "assets", "fonts", "ZenKakuGothicNew-Bold.ttf")

class Face:
    """部品の面。o が原点、u が右、v が上、n が外向き。面の上の位置で細部を置く。"""
    def __init__(self, o, u, v):
        self.o, self.u, self.v = Vector(o), Vector(u).normalized(), Vector(v).normalized(); self.n = self.u.cross(self.v)
    def at(self, a, b, c=0.0): return self.o + self.u * a + self.v * b + self.n * c
    def m(self, a, b, c=0.0):
        q = Matrix((self.u, self.v, self.n)).transposed().to_4x4(); q.translation = self.at(a, b, c); return q
def side(x, s, y, z):
    """左右の面。s = 1 で右。u は外から見て右を向く。"""
    return Face((x, y, z), (0, s, 0), (0, 0, 1))
def front(y, s, x, z): return Face((x, y, z), (-s, 0, 0), (0, 0, 1))
def top(z, x, y): return Face((x, y, z), (1, 0, 0), (0, 1, 0))

def fbox(p, F, a, b, c, s, m, bevel=0.004, seg=1, spin=0.0):
    """面の上の箱。c は面から中心までの高さ、s は（横、縦、厚み）。"""
    t = bmesh.new(); bmesh.ops.create_cube(t, size=1)
    for v in t.verts: v.co = Vector(v.co[i] * s[i] for i in range(3))
    return p._take(t, m, min(bevel, min(s) * 0.45), seg, mtx=F.m(a, b, c) @ Matrix.Rotation(spin, 4, "Z"))

def weld(p, pts, r=0.007, m=None):
    """溶接の盛り上がり。うろこ状の細かい波がある。"""
    P = [Vector(q) for q in pts]; Q = []
    for a, b in zip(P, P[1:]):
        n = max(1, int((b - a).length / 0.016)); Q += [a.lerp(b, i / n) for i in range(n)]
    Q.append(P[-1])
    def bead(t): bmesh.ops.create_icosphere(t, subdivisions=1, radius=r)
    p.f.batch(bead, [Matrix.Translation(q) for q in Q], m or (p.mats[0] if p.mats else "worn"))

def door(p, F, w, h, m, grille=0, hinge="l", latch=True, th=0.02):
    """点検口のふた。まわりのすき間、蝶番、掛け金、放熱の切り込み。F は、ふたの真ん中。"""
    f = p.f; fbox(p, F, 0, 0, 0.001, (w + 0.022, h + 0.022, 0.004), "ink", 0); fbox(p, F, 0, 0, th / 2, (w, h, th), m, 0.007, 2)
    s = -1 if hinge == "l" else 1
    if hinge:
        for b in (-h * 0.32, h * 0.32): f.cyl(F.at(s * (w / 2 + 0.006), b - 0.035, th * 0.8), F.at(s * (w / 2 + 0.006), b + 0.035, th * 0.8), 0.009, m, n=8); fbox(f, F, s * (w / 2 - 0.018), b, th + 0.002, (0.04, 0.05, 0.004), m, 0.001)
    if latch:
        fbox(f, F, -s * (w / 2 - 0.05), 0, th + 0.001, (0.056, 0.085, 0.004), "ink", 0.001); fbox(f, F, -s * (w / 2 - 0.05), 0.004, th + 0.006, (0.036, 0.06, 0.008), "steel", 0.003); f.cyl(F.at(-s * (w / 2 - 0.05), -0.03, th), F.at(-s * (w / 2 - 0.05), -0.03, th + 0.008), 0.008, "chrome", n=10)
    if grille: slots(p, Face(F.at(-0.03 * (-s if latch else 0), 0, th), F.u, F.v), w - 0.18 if latch else w - 0.08, h - 0.1)

def louvres(p, F, w, h, n, m="dark"):
    """よろい窓。黒い穴の上に、下向きに起きた羽根が並ぶ。"""
    fbox(p, F, 0, 0, 0.0015, (w, h, 0.003), "ink", 0)
    for k in range(n):
        b = -h / 2 + (k + 0.5) * h / n; t = bmesh.new(); H = h / n
        v = [t.verts.new(q) for q in [(-w / 2, H * 0.42, 0.002), (w / 2, H * 0.42, 0.002), (w / 2, -H * 0.3, 0.016), (-w / 2, -H * 0.3, 0.016), (-w / 2, -H * 0.36, 0.013), (w / 2, -H * 0.36, 0.013)]]
        t.faces.new((v[0], v[3], v[2], v[1])); t.faces.new((v[3], v[4], v[5], v[2])); bmesh.ops.recalc_face_normals(t, faces=t.faces)
        for q in t.faces:
            if q.normal.z < 0: q.normal_flip()
        p._take(t, m, mtx=F.m(0, b))

def mesh_grille(p, F, w, h, pitch=0.03, m="dark", r=0.0022):
    """金網。放熱口やのぞき窓に。"""
    fbox(p, F, 0, 0, 0.0015, (w, h, 0.003), "ink", 0); f = p.f; c = []
    for k in range(int(w / pitch) + 1): c.append((F.m(-w / 2 + k * pitch, 0, 0.007) @ Matrix.Diagonal((r * 2, h, r * 2, 1))))
    for k in range(int(h / pitch) + 1): c.append((F.m(0, -h / 2 + k * pitch, 0.01) @ Matrix.Diagonal((w, r * 2, r * 2, 1))))
    f.batch(lambda t: bmesh.ops.create_cube(t, size=1), c, m)
    for a, b, x, y in ((0, h / 2, w, 0.016), (0, -h / 2, w, 0.016), (w / 2, 0, 0.016, h + 0.016), (-w / 2, 0, 0.016, h + 0.016)): fbox(p, F, a, b, 0.008, (x, y, 0.016), m, 0.003)

def ribs_plate(p, F, w, h, m="worn", pitch=0.05):
    """縞鋼板。すべり止めの細長い突起が、互い違いに並ぶ。"""
    fbox(p, F, 0, 0, 0.004, (w, h, 0.008), m, 0.002); q = []
    for i in range(int(w / pitch)):
        for j in range(int(h / pitch)): q.append(F.m(-w / 2 + (i + 0.5) * pitch, -h / 2 + (j + 0.5) * pitch, 0.008) @ Matrix.Rotation(math.radians(45 if (i + j) % 2 else -45), 4, "Z") @ Matrix.Diagonal((pitch * 0.62, pitch * 0.16, 0.004, 1)))
    p.f.batch(lambda t: bmesh.ops.create_cube(t, size=1), q, m)

def grating(p, F, w, h, m="galva", pitch=0.035):
    """溝ふたのような、すき間のある床。"""
    q = [F.m(-w / 2 + (i + 0.5) * w / int(w / pitch), 0, 0) @ Matrix.Diagonal((0.004, h, 0.028, 1)) for i in range(int(w / pitch))] + [F.m(0, -h / 2 + (i + 0.5) * h / max(1, int(h / 0.1)), 0.008) @ Matrix.Diagonal((w, 0.006, 0.01, 1)) for i in range(max(1, int(h / 0.1)))]
    p.batch(lambda t: bmesh.ops.create_cube(t, size=1), q, m)
    for a, b, x, y in ((0, h / 2, w, 0.006), (0, -h / 2, w, 0.006), (w / 2, 0, 0.006, h), (-w / 2, 0, 0.006, h)): fbox(p, F, a, b, 0, (x, y, 0.034), m, 0.001)

def handrail(p, pts, m, r=0.017, feet=True):
    p.tube(pts, r, m, 8)
    if feet:
        for a, b in ((pts[0], pts[1]), (pts[-1], pts[-2])):
            d = (Vector(b) - Vector(a)).normalized(); p.f.cyl(Vector(a), Vector(a) + d * 0.008, r * 2.1, m, n=14, bevel=0.002)
            x = d.orthogonal().normalized(); y = d.cross(x); p.bolts([Vector(a) + d * 0.008 + (x * math.cos(k * 2.094) + y * math.sin(k * 2.094)) * r * 1.6 for k in range(3)], d, 0.005, "steel")

def fitting(p, a, d, r):
    """ホースの口金：かしめた筒と六角のナット。"""
    a, d = Vector(a), Vector(d).normalized(); p.f.lathe([(0, r * 1.1), (0.004, r * 1.35), (0.035, r * 1.35), (0.04, r * 1.2), (0.05, r * 1.2)], a, d, "steel", 12); p.f.cyl(a + d * 0.048, a + d * 0.07, r * 1.7, "steel", n=6)

def hose(p, pts, r=0.016, ends=True, guard=False):
    """油圧ホース。両端に口金。guard なら、すれよけのらせんを巻く。"""
    P = [Vector(q) for q in pts]; p.tube(P, r, "rubber", 8)
    if ends: fitting(p, P[0], P[0] - P[1], r); fitting(p, P[-1], P[-1] - P[-2], r)
    if guard:
        n = 0; q = []
        for a, b in zip(P, P[1:]):
            L = (b - a).length; d = (b - a).normalized(); rot = Vector((0, 0, 1)).rotation_difference(d).to_matrix().to_4x4()
            for i in range(int(L / 0.022)): q.append(Matrix.Translation(a + d * (i * 0.022)) @ rot)
        p.f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=False, segments=9, radius1=r * 1.28, radius2=r * 1.28, depth=0.013), q, "ink")

def pipes(p, pts, off, r=0.011, m="steel", clamp=2):
    """並べて走る鋼管と、束ねる留め具。off は管ごとの、横のずれ。"""
    P = [Vector(q) for q in pts]
    for o in off: p.tube([q + Vector(o) for q in P], r, m, 8)
    c = sum((Vector(o) for o in off), Vector()) / len(off); w = max((Vector(o) - c).length for o in off) * 2 + r * 3
    along = (Vector(off[-1]) - Vector(off[0])); along = along.normalized() if along.length else Vector((1, 0, 0))
    for k in range(clamp):
        i = (k + 1) * (len(P) - 1) / (clamp + 1); a, b = P[int(i)], P[min(int(i) + 1, len(P) - 1)]; q = a.lerp(b, i - int(i)) + c; d = (P[-1] - P[0] if (b - a).length < 1e-5 else b - a).normalized()
        n = d.cross(along).normalized(); F = Face(q, along, n.cross(along)); fbox(p.f, F, 0, 0, 0, (w, 0.035, r * 2.8), "dark", 0.003); fbox(p.f, F, 0, 0, r * 1.6, (w, 0.03, 0.004), "steel", 0.001); p.bolts([F.at(0, 0, r * 1.7)], F.n, 0.008, "steel")

def valve(p, F, w, h, n):
    """油圧の弁のかたまり。口金と、四角い弁、電磁石が並ぶ。"""
    fbox(p, F, 0, 0, 0.04, (w, h, 0.08), "frame", 0.006); f = p.f
    for k in range(n):
        a = -w / 2 + (k + 0.5) * w / n; fbox(f, F, a, 0, 0.1, (w / n * 0.7, h * 0.7, 0.05), "dark", 0.004); f.cyl(F.at(a, h * 0.5, 0.05), F.at(a, h * 0.5 + 0.05, 0.05), w / n * 0.27, "steel", n=12); f.cyl(F.at(a, -h * 0.5, 0.05), F.at(a, -h * 0.5 - 0.03, 0.05), w / n * 0.24, "steel", n=6)
        p.bolts([F.at(a + x * w / n * 0.25, y * h * 0.26, 0.125) for x in (-1, 1) for y in (-1, 1)], F.n, 0.005, "steel")

def nipple(p, a, d):
    """給脂口"""
    a, d = Vector(a), Vector(d).normalized(); p.f.cyl(a, a + d * 0.012, 0.008, "steel", n=6); p.f.lathe([(0.01, 0.005), (0.018, 0.003), (0.024, 0.005), (0.03, 0.002)], a, d, "copper", 8)

def eye_bolt(p, a, d, r=0.035, m="dark"):
    """つり上げ用の輪"""
    a, d = Vector(a), Vector(d).normalized(); x = d.orthogonal().normalized(); c = a + d * r * 1.2
    p.f.tube([c + (x * math.cos(k * math.tau / 14) + d * math.sin(k * math.tau / 14)) * r for k in range(15)], r * 0.28, m, 7, False); p.f.cyl(a, a + d * r * 0.4, r * 0.7, m, n=12)

def words(p, F, s, a, b, size, m, wide=None, c=0.0015):
    """面に貼る文字。"""
    if not getattr(words, "font", None): words.font = bpy.data.fonts.load(FONT_, check_existing=True)
    u = bpy.data.curves.new("t", "FONT"); u.body = s; u.font = words.font; u.size = size; u.align_x = "CENTER"; u.align_y = "CENTER"; u.resolution_u = 1; u.space_line = 0.95
    o = bpy.data.objects.new("t", u); bpy.context.scene.collection.objects.link(o); bpy.context.view_layer.update()
    t = bmesh.new(); t.from_mesh(o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()); o.to_mesh_clear(); bpy.data.objects.remove(o); bpy.data.curves.remove(u)
    if wide: w = max(v.co.x for v in t.verts) - min(v.co.x for v in t.verts); k = min(1, wide / max(w, 1e-4)); bmesh.ops.scale(t, vec=(k, 1, 1), verts=t.verts)
    p.f._take(t, m, mtx=F.m(a, b, c))

def label(p, F, a, b, w, h, s="", kind="warn"):
    """注意の札。黄色い地に、三角の印と短い言葉。"""
    f = p.f; ground, ink = {"warn": ("tag", "ink"), "plate": ("steel", "ink"), "white": ("galva", "ink")}[kind]
    fbox(f, F, a, b, 0.0006, (w, h, 0.0012), ground, 0)
    if kind == "warn":
        t = bmesh.new(); k = h * 0.36; t.faces.new([t.verts.new((x * k, y * k, 0)) for x, y in ((-1, -0.75), (1, -0.75), (0, 0.95))]); f._take(t, ink, mtx=F.m(a - w * 0.5 + h * 0.5, b, 0.0018))
        t = bmesh.new(); k = h * 0.25; t.faces.new([t.verts.new((x * k, y * k, 0)) for x, y in ((-1, -0.75), (1, -0.75), (0, 0.95))]); f._take(t, ground, mtx=F.m(a - w * 0.5 + h * 0.5, b, 0.0022)); fbox(f, F, a - w * 0.5 + h * 0.5, b + h * 0.01, 0.0025, (h * 0.045, h * 0.2, 0.0004), ink, 0)
        if s: words(p, F, s, a + h * 0.45, b, h * 0.36, ink, w - h * 1.15, 0.0018)
    else:
        for k in range(4): fbox(f, F, a, b + h * (0.3 - k * 0.2), 0.0014, (w * (0.8 - 0.1 * (k % 2)), h * 0.06, 0.0005), ink, 0)
        p.bolts([F.at(a + x * w * 0.45, b + y * h * 0.4, 0.001) for x in (-1, 1) for y in (-1, 1)], F.n, 0.003, "steel")

def beacon(p, at, m="amber", s=1.0):
    a = Vector(at); p.lathe([(0, 0.062 * s), (0.02 * s, 0.066 * s), (0.03 * s, 0.055 * s)], a, (0, 0, 1), "dark", 20)
    p.lathe([(0.03 * s, 0.054 * s), (0.05 * s, 0.056 * s), (0.055 * s, 0.052 * s), (0.075 * s, 0.054 * s), (0.08 * s, 0.05 * s), (0.1 * s, 0.05 * s), (0.125 * s, 0.03 * s), (0.13 * s, 0.01 * s)], a, (0, 0, 1), m, 20)
def stack(p, at, h, r=0.06, lean=(0, -0.2, 1)):
    """排気筒。穴あきの熱よけ、締め金、雨よけのふた。"""
    a, d = Vector(at), Vector(lean).normalized(); p.lathe([(0, r), (h * 0.12, r), (h * 0.13, r * 1.45), (h * 0.72, r * 1.45), (h * 0.74, r), (h, r), (h, r * 0.86), (h * 0.9, r * 0.86)], a, d, "dark", 22)
    q = Vector((0, 0, 1)).rotation_difference(d).to_matrix().to_4x4(); c = [Matrix.Translation(a) @ q @ Matrix.Rotation(i * math.tau / 12 + (j % 2) * 0.26, 4, "Z") @ Matrix.Translation((r * 1.45, 0, h * (0.2 + j * 0.075))) @ Matrix.Diagonal((0.004, r * 0.34, h * 0.045, 1)) for i in range(12) for j in range(7)]
    p.f.batch(lambda t: bmesh.ops.create_cube(t, size=1), c, "ink")
    for z in (0.09, 0.78): p.f.lathe([(h * z, r * 1.02), (h * z, r * 1.12), (h * z + 0.018, r * 1.12), (h * z + 0.018, r * 1.02)], a, d, "steel", 20)
    t = a + d * (h + 0.006); x = Vector((1, 0, 0)); p.f.cyl(t, t + (d * 0.7 + Vector((0, 0.0, 0.05))) * 0.012, r * 1.12, "worn", n=18); p.f.cyl(t + x * 0.03 - Vector((0, r, 0)), t - x * 0.03 - Vector((0, r, 0)), 0.01, "worn", n=8)
def cap(p, at, d=(0, 0, 1), r=0.05, m="dark"):
    """燃料や油の口のふた。縁に指かけのぎざぎざ。"""
    a, d = Vector(at), Vector(d).normalized(); p.lathe([(0, r * 0.7), (0.018, r * 0.7), (0.02, r), (0.05, r), (0.056, r * 0.88)], a, d, m, 20)
    q = Vector((0, 0, 1)).rotation_difference(d).to_matrix().to_4x4(); p.f.batch(lambda t: bmesh.ops.create_cube(t, size=1), [Matrix.Translation(a) @ q @ Matrix.Rotation(i * math.tau / 14, 4, "Z") @ Matrix.Translation((r, 0, 0.036)) @ Matrix.Diagonal((0.008, 0.008, 0.026, 1)) for i in range(14)], m)
def ladder(p, F, w, n, gap, m):
    """乗り降りの段。踏み面はぎざぎざの穴あき板。"""
    for s in (-1, 1): p.f.tube([F.at(s * w / 2, 0.02, 0.01), F.at(s * w / 2, -gap * n, 0.03)], 0.012, m, 7, False)
    for k in range(n):
        b = -gap * (k + 1) + 0.02; fbox(p, F, 0, b, 0.06, (w, 0.018, 0.1), m, 0.003); p.f.batch(lambda t: bmesh.ops.create_cone(t, cap_ends=True, segments=8, radius1=0.013, radius2=0.01, depth=0.008), [F.m(-w / 2 + (i + 0.5) * w / 6, b + 0.011, 0.035 + j * 0.05) @ Matrix.Rotation(-math.pi / 2, 4, "X") for i in range(6) for j in range(2)], "ink")

# ================================================================ 丸みのある形
def arc(pts, r, n=7):
    """折れ線の輪郭の角を丸める。r は全部の角の半径か、角ごとの並び。"""
    R = r if isinstance(r, (list, tuple)) else [r] * len(pts); out = []
    for i, p in enumerate(pts):
        a, p, b = Vector(pts[i - 1]), Vector(p), Vector(pts[(i + 1) % len(pts)]); u, v = (a - p), (b - p); k = min(R[i], u.length * 0.49, v.length * 0.49)
        if k < 1e-4: out.append(tuple(p)); continue
        u, v = p + u.normalized() * k, p + v.normalized() * k
        out += [tuple(u.lerp(p, t).lerp(p.lerp(v, t), t)) for t in [j / (n - 1) for j in range(n)]]
    return out
def curve(pts, n=6):
    """点を通るなめらかな曲線（開いた線）。"""
    P = [Vector(p) for p in pts]; P = [P[0] * 2 - P[1]] + P + [P[-1] * 2 - P[-2]]; out = []
    for i in range(1, len(P) - 2):
        a, b, c, d = P[i - 1:i + 3]
        for j in range(n): t = j / n; out.append((b * 2 + (c - a) * t + (a * 2 - b * 5 + c * 4 - d) * t * t + (b * 3 - a - c * 3 + d) * t ** 3) * 0.5)
    return [tuple(v) for v in out + [P[-2]]]

def loft(p, rings, m, n=18, power=2.0, up=(0, 0, 1), cap=True):
    """中心、横の半径、縦の半径の並びをつないだ形。握り、蛇腹、曲がったカバーに使う。power が大きいほど四角い。"""
    C = [Vector(r[0]) for r in rings]; t = bmesh.new(); R = []; x = None
    for i, (c, a, b) in enumerate(rings):
        d = (C[min(i + 1, len(C) - 1)] - C[max(i - 1, 0)]); d = d.normalized() if d.length > 1e-7 else Vector((0, 0, 1))
        x = Vector(up).cross(d) if x is None else x - d * x.dot(d)
        if x.length < 1e-3: x = d.orthogonal()
        x.normalize(); y = d.cross(x); f = lambda q: math.copysign(abs(q) ** (2 / power), q)
        R.append([t.verts.new(C[i] + x * f(math.cos(k * math.tau / n)) * a + y * f(math.sin(k * math.tau / n)) * b) for k in range(n)])
    for a, b in zip(R, R[1:]):
        for k in range(n): t.faces.new((a[k], a[(k + 1) % n], b[(k + 1) % n], b[k]))
    if cap: t.faces.new(R[0][::-1]); t.faces.new(R[-1])
    bmesh.ops.recalc_face_normals(t, faces=t.faces); return p._take(t, m)

def pad(p, c, s, m, r=0.04, puff=0.012, rot=(0, 0, 0), n=7, dish=0.0):
    """詰め物の入った座面や、樹脂の丸いカバー。角を半径 r で丸め、面を puff だけふくらませる。dish で上の面の真ん中をくぼませる。"""
    t = bmesh.new(); bmesh.ops.create_cube(t, size=2); bmesh.ops.subdivide_edges(t, edges=t.edges[:], cuts=n, use_grid_fill=True); h = Vector(s) / 2; r = min(r, min(h) * 0.98)
    for v in t.verts:
        q = Vector(math.sin(max(-1, min(1, v.co[i])) * math.pi / 2 * 0.999) if 0 else v.co[i] * (1.5 - 0.5 * v.co[i] ** 2) for i in range(3)); o = Vector(q[i] * h[i] for i in range(3)); core = Vector(max(-(h[i] - r), min(h[i] - r, o[i])) for i in range(3)); d = o - core
        k = 1 - (q.x ** 2 * q.y ** 2 + q.y ** 2 * q.z ** 2 + q.x ** 2 * q.z ** 2) / 3; w = [(1 - q[j] ** 2) * (1 - q[l] ** 2) for j, l in ((1, 2), (0, 2), (0, 1))]
        out = core + (d.normalized() * r if d.length > 1e-6 else d); ax = max(range(3), key=lambda i: abs(q[i])); out[ax] += math.copysign(puff * w[ax], q[ax])
        if dish and q.z > 0.9: out.z -= dish * w[2]
        v.co = out
    return p._take(t, m, mtx=Matrix.Translation(c) @ Euler([math.radians(a) for a in rot]).to_matrix().to_4x4())

def slots(p, F, w, h, lean=0.35, pitch=0.042, rows=None):
    """鉄板に打ち抜いた斜めの放熱口。上の縁が庇のように起きている。"""
    rows = rows or max(1, round(h / 0.17)); H = h / rows; L = H * 0.74; f = p.f; k = int((w - L * lean) / pitch); q, lip = [], []
    for j in range(rows):
        for i in range(k):
            c = F.m(-w / 2 + (w - (k - 1) * pitch) / 2 + i * pitch, -h / 2 + (j + 0.5) * H, 0.0008) @ Matrix(((1, lean, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1)))
            q.append(c @ Matrix.Diagonal((pitch * 0.5, L, 0.001, 1))); lip.append(c @ Matrix.Translation((-pitch * 0.3, 0, 0.003)) @ Matrix.Rotation(0.5, 4, "Y") @ Matrix.Diagonal((pitch * 0.42, L * 1.02, 0.0025, 1)))
    cube = lambda t: bmesh.ops.create_cube(t, size=1); p.batch(cube, q, "ink"); f.batch(cube, lip, p.mats[0] if p.mats else "worn")

def beam(p, up, low, x, w, m, plate=0.016, lip=0.014):
    """鉄板を溶接した箱形の腕。左右の板が、上下の板の縁より少し内へ入る。up と low は、上と下の縁の線（y, z）。"""
    U, L = curve(up), curve(low); p.prism(U + L[::-1], x - w, x + w, m, bevel=0)
    for line, s in ((U, 1), (L, -1)):
        q = []
        for i, a in enumerate(line):
            d = (Vector(line[min(i + 1, len(line) - 1)]) - Vector(line[max(i - 1, 0)])).normalized(); q.append(Vector(a) + Vector((-d.y, d.x)) * plate * s)
        p.prism([tuple(v) for v in line] + [tuple(v) for v in q[::-1]], x - w - lip, x + w + lip, m, bevel=0.004)
        for e in (-1, 1): weld(p, [(x + e * (w + 0.003), a[0], a[1] - s * 0.004) for a in line], 0.006, m)

def skin(p, rows, m, inner, back=0.0, cut=None):
    """点の格子に張る曲面。inner は内側の点（表の向きを決める）。back があれば、その厚みの裏も張る。cut(4点) が真のます目は抜く。"""
    t = bmesh.new(); V = [[t.verts.new(Vector(v)) for v in r] for r in rows]
    for a, b in zip(V, V[1:]):
        for j in range(len(a) - 1):
            q = [a[j], a[j + 1], b[j + 1], b[j]]
            if cut and cut([v.co for v in q]) or len({tuple(round(k, 5) for k in v.co) for v in q}) < 3: continue
            try: t.faces.new(q)
            except ValueError: pass
    bmesh.ops.remove_doubles(t, verts=t.verts, dist=1e-5); t.normal_update(); c = Vector(inner)
    if sum(f.normal.dot(f.calc_center_median() - c) * f.calc_area() for f in t.faces) < 0: bmesh.ops.reverse_faces(t, faces=t.faces[:]); t.normal_update()
    if back:
        o = bmesh.ops.duplicate(t, geom=t.verts[:] + t.edges[:] + t.faces[:]); vs = [g for g in o["geom"] if isinstance(g, bmesh.types.BMVert)]; nn = [v.normal.copy() for v in vs]
        for v, n in zip(vs, nn): v.co -= n * back
        bmesh.ops.reverse_faces(t, faces=[g for g in o["geom"] if isinstance(g, bmesh.types.BMFace)])
    return p._take(t, m)
