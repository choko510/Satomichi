"""岩の立体スキャン（tools/fetch_scans.py で取得、CC0）を、近・中・遠の3段階に軽くして assets/models/scans.glb にまとめる。
面（崖の一部を切り取ったもの）は、表が手前（-Y）を向き、裏の中心が原点。石は中心が原点。UV1.x に絵の番号を入れる。"""
import bpy, bmesh, os, sys, math
from mathutils import Vector, Matrix
from mathutils.kdtree import KDTree
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); SRC = os.path.join(ROOT, "assets_src", "scans")
# 名前、切り取った面か
SCANS = [("rock_face_01", 1), ("rock_face_02", 1), ("mountainside", 1), ("namaqualand_cliff_02", 1), ("boulder_01", 0), ("namaqualand_boulder_03", 0), ("namaqualand_boulder_04", 0), ("namaqualand_boulder_06", 0),
         ("rock_moss_set_01", 0), ("rock_moss_set_02", 0)]
# 近く、中ほど、遠くの面の数
LODS = [(2600, 420, 80), (7500, 1500, 300)]
for o in list(bpy.data.objects): bpy.data.objects.remove(o)
out = []
for layer, (name, face) in enumerate(SCANS):
    before = set(bpy.data.objects); bpy.ops.import_scene.gltf(filepath=os.path.join(SRC, name, name + ".gltf")); new = [o for o in bpy.data.objects if o not in before]
    parts = sorted([o for o in new if o.type == "MESH"], key=lambda o: o.name)
    for k, o in enumerate(parts):
        me = o.data; me.transform(o.matrix_world); o.parent = None; o.matrix_world = Matrix(); me.materials.clear()
        if face:
            n = sum((p.normal * p.area for p in me.polygons), Vector()); me.transform(n.rotation_difference(Vector((0, -1, 0))).to_matrix().to_4x4() if abs(n.normalized().z) < 0.3 else (Matrix.Rotation(math.atan2(n.z, math.hypot(n.x, n.y)), 4, "X") @ Matrix.Rotation(-math.pi / 2 - math.atan2(n.y, n.x), 4, "Z")))
        co = [v.co for v in me.vertices]; lo = Vector([min(c[i] for c in co) for i in range(3)]); hi = Vector([max(c[i] for c in co) for i in range(3)]); mid = (lo + hi) / 2
        if face: ys = sorted(c.y for c in co); mid.y = ys[len(ys) // 2]
        me.transform(Matrix.Translation(-mid)); d = hi - lo
        if face:
            # 切り取った縁は奥へ沈めて、斜面の中に隠す。同じ位置の点は1つとみなして、片側にしか面のない辺を縁とする
            key = [tuple(round(c, 4) for c in v.co) for v in me.vertices]; use = {}
            for p in me.polygons:
                vs = [key[i] for i in p.vertices]
                for q in zip(vs, vs[1:] + vs[:1]): q = tuple(sorted(q)); use[q] = use.get(q, 0) + 1
            rim = {k for q, c in use.items() if c == 1 for k in q}
            # 中の小さな穴は縁に数えない。外側の枠に近いものだけ
            rim = [k for k in rim if min(k[0] - (lo - mid).x, (hi - mid).x - k[0], k[2] - (lo - mid).z, (hi - mid).z - k[2]) < 0.22 * min(d.x, d.z)]
            kd = KDTree(len(rim))
            for j, k in enumerate(rim): kd.insert(k, j)
            kd.balance(); w = min(d.x, d.z); inner = []
            for v in me.vertices:
                t = max(0.0, 1 - kd.find(v.co)[2] / (w * 0.16))
                if t == 0: inner.append(v.co.y)
                v.co.y += w * 0.42 * t * t
            # 縁のほかは、ほとんどが斜面の前に出る深さを原点にする
            inner.sort(); me.transform(Matrix.Translation((0, -inner[len(inner) * 88 // 100], 0))); print("縁", len(rim), "内側", len(inner), "/", len(me.vertices))
        # 三角形ごとに点が切り離された模型は、面を減らせない。同じ位置の点を1つにまとめてから減らす（貼り方の座標は面が持つので変わらない）
        if len({tuple(round(c, 5) for c in v.co) for v in me.vertices}) < 0.6 * len(me.vertices):
            b = bmesh.new(); b.from_mesh(me); n = len(b.verts); bmesh.ops.remove_doubles(b, verts=b.verts, dist=1e-5); print(name, "点をまとめた", n, "→", len(b.verts)); b.to_mesh(me); b.free()
        for lod, want in enumerate(LODS[face]):
            c = o.copy(); c.data = me.copy(); bpy.context.scene.collection.objects.link(c); c.name = c.data.name = f"{'face' if face else 'rock'}_{layer}_{k}_{lod}"
            tris = sum(len(p.vertices) - 2 for p in c.data.polygons)
            if tris > want: m = c.modifiers.new("d", "DECIMATE"); m.ratio = want / tris; m.use_collapse_triangulate = True
            uv = c.data.uv_layers.new(name="Layer"); uv.data.foreach_set("uv", [layer, 0.0] * len(c.data.loops))
            for p in c.data.polygons: p.use_smooth = True
            out.append(c)
        print(name, k, "大きさ", [round(v, 2) for v in d], "面", sum(len(p.vertices) - 2 for p in me.polygons)); bpy.data.objects.remove(o)
    for o in new:
        try: bpy.data.objects.remove(o, do_unlink=True)
        except ReferenceError: pass
bpy.context.view_layer.update()
for o in bpy.context.scene.objects: o.select_set(o in out)
bpy.context.view_layer.objects.active = out[0]; path = os.path.join(ROOT, "assets", "models", "scans.glb")
bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", use_selection=True, export_apply=True, export_yup=True, export_animations=False, export_materials="NONE", export_tangents=False)
print("scans", os.path.getsize(path) // 1024, "KB")
