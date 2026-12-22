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

class Part:
    """1つの部品。形を足していき、最後に1つのメッシュにする。原点は回転の軸に置く。"""
    def __init__(self, name, at=(0, 0, 0), parent=None):
        self.name, self.at, self.parent = name, Vector(at), parent
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("UVMap")
        self.mats, self.kids = [], []
        self.obj = None
        if parent: parent.kids.append(self)
    def world(self):
        return self.at + (self.parent.world() if self.parent else Vector())
    def _mi(self, m):
        if m not in self.mats: self.mats.append(m)
        return self.mats.index(m)
    def _take(self, tmp, m, bevel=0.0, seg=2, smooth=None, mtx=None, local=False):
        """tmp を部品へ移す。座標は全体座標で書き、部品の原点の分を引く。"""
        if bevel > 0:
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
        a, b = Vector(a), Vector(b); d = b - a
        t = bmesh.new()
        bmesh.ops.create_cone(t, cap_ends=caps, cap_tris=False, segments=n, radius1=r, radius2=r if r2 is None else r2, depth=d.length)
        q = Vector((0, 0, 1)).rotation_difference(d.normalized()).to_matrix().to_4x4()
        return self._take(t, m, bevel, 2, mtx=Matrix.Translation((a + b) / 2) @ q)
    def ball(self, c, r, m, s=(1, 1, 1), n=16):
        t = bmesh.new(); bmesh.ops.create_uvsphere(t, u_segments=n, v_segments=n // 2, radius=r)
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
        P = [Vector(p) for p in pts]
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
    def lathe(self, prof, a, d, m, n=28, bevel=0.0):
        """輪郭（軸方向の位置、半径）を軸のまわりに回す。"""
        a, d = Vector(a), Vector(d).normalized()
        t = bmesh.new(); rings = []
        q = Vector((0, 0, 1)).rotation_difference(d).to_matrix()
        for z, r in prof:
            rings.append([t.verts.new(a + q @ Vector((r * math.cos(k * 2 * math.pi / n), r * math.sin(k * 2 * math.pi / n), z))) for k in range(n)])
        for A, B in zip(rings, rings[1:]):
            for k in range(n): t.faces.new((A[k], A[(k + 1) % n], B[(k + 1) % n], B[k]))
        t.faces.new(rings[0][::-1]); t.faces.new(rings[-1])
        bmesh.ops.recalc_face_normals(t, faces=t.faces)
        return self._take(t, m, bevel)
    def quad(self, pts, m, uv=((0, 0), (1, 0), (1, 1), (0, 1))):
        vs = [self.bm.verts.new(Vector(p) - self.world()) for p in pts]
        f = self.bm.faces.new(vs); f.material_index = self._mi(m); f.smooth = True
        for l, c in zip(f.loops, uv): l[self.uv].uv = c
        return f
    def bolts(self, pts, d, r, m):
        d = Vector(d).normalized()
        for p in pts: self.cyl(Vector(p) - d * r * 0.2, Vector(p) + d * r * 0.8, r, m, n=6, bevel=r * 0.15)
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

def shade(objs, rays=28, reach=1.6, floor=True):
    """頂点色に R=遮蔽（すき間の暗さ）、G=角の出っぱり（塗装のはげ）を焼き込む。"""
    bpy.context.view_layer.update()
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
    for o in objs:
        if o.type != "MESH": continue
        me = o.data; mw = o.matrix_world
        bm = bmesh.new(); bm.from_mesh(me)
        layer = bm.loops.layers.float_color.new("Color")
        for v in bm.verts:
            n = v.normal.normalized() if v.normal.length > 0 else Vector((0, 0, 1))
            q = Vector((0, 0, 1)).rotation_difference(n); p = mw @ v.co + n * 0.01
            hit = 0.0
            for d in dirs:
                h = tree.ray_cast(p, q @ d, reach)
                if h[0] is not None: hit += 1 - h[3] / reach * 0.8
            ao = max(0.0, 1 - hit / rays * 1.15)
            edge = max((e.calc_face_angle(0) for e in v.link_edges if len(e.link_faces) == 2 and e.is_convex), default=0)
            size = min((e.calc_length() for e in v.link_edges), default=1)
            g = min(1.0, max(0.0, (edge - 0.25) * 1.6)) if size < 0.06 else 0.0
            for l in v.link_loops: l[layer] = (ao, g, 0, 1)
        bm.to_mesh(me); bm.free()
        me.color_attributes.active_color_index = 0; me.color_attributes.render_color_index = 0

def export(name, objs, draco=False):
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
