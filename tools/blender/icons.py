"""小物を選ぶ画面の絵を、作った模型から描く。使い方: run.sh icons.py"""
exec(compile(open(__file__.replace("icons.py", "kit.py"), encoding="utf8").read(), "kit.py", "exec"))
import re
import numpy as np
ROOT = os.path.dirname(os.path.dirname(OUT))
src = open(os.path.join(ROOT, "crates/game/src/yard.rs"), encoding="utf8").read()
KINDS = re.findall(r'^    kind\("(\w+)"', src, re.M)
PAIRS = re.findall(r'\("[^"]+", "(\w+)", "(\w+)", ([\d.]+)\)', src)
SIZE, COLS = 128, 8
home = bpy.context.scene; s = scene("icons"); roots = {}
for n in ("props", "site", "works", "village"):
    bpy.ops.object.select_all(action="DESELECT")
    bpy.ops.import_scene.gltf(filepath=os.path.join(OUT, n + ".glb"))
    for o in list(bpy.context.selected_objects):
        if o.parent is None: roots.setdefault(o.name.split(".")[0], o)
# 頂点色は汚れの計算用なので、絵では使わない
for o in bpy.data.objects:
    if o.type == "MESH":
        for c in list(o.data.color_attributes): o.data.color_attributes.remove(c)
for m in bpy.data.materials:
    if m.use_nodes:
        for n in m.node_tree.nodes:
            if n.type == "BSDF_PRINCIPLED" and n.inputs["Base Color"].is_linked:
                q = next((x for x in m.node_tree.nodes if x.type in ("MIX", "MIX_RGB")), None); c = next((tuple(v.default_value) for v in q.inputs if v.type == "RGBA" and not v.is_linked), None) if q else None
                m.node_tree.links.remove(n.inputs["Base Color"].links[0]); n.inputs["Base Color"].default_value = c or (0.5, 0.5, 0.5, 1)
def family(o): return [o] + [q for c in o.children for q in family(c)]
for o in s.objects: o.hide_render = True
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); s.collection.objects.link(cam); s.camera = cam; cam.data.type = "ORTHO"
az, el = math.radians(28), math.radians(20)
d = Vector((math.sin(az) * math.cos(el), math.cos(az) * math.cos(el), math.sin(el))); cam.rotation_euler = (-d).to_track_quat("-Z", "Y").to_euler()
for a, e in ((70, 4.0), (-60, 1.6)):
    l = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN")); l.data.energy = e; l.data.angle = 0.2
    q = Vector((math.sin(math.radians(a)) * 0.8, math.cos(math.radians(a)) * 0.8, 1)); l.rotation_euler = (-q).to_track_quat("-Z", "Y").to_euler(); s.collection.objects.link(l)
w = bpy.data.worlds.new("icon_world"); s.world = w; w.use_nodes = True
bg = next(n for n in w.node_tree.nodes if n.type == "BACKGROUND"); bg.inputs[0].default_value = (0.8, 0.85, 0.95, 1); bg.inputs[1].default_value = 0.6
s.render.engine = "CYCLES"; s.cycles.device = "CPU"; s.cycles.samples = 32; s.cycles.use_denoising = True; s.render.threads_mode = "FIXED"; s.render.threads = 6
s.render.film_transparent = True; s.render.resolution_x = s.render.resolution_y = SIZE; s.view_settings.view_transform = "Standard"
s.render.image_settings.file_format = "PNG"; s.render.image_settings.color_mode = "RGBA"
want = [[(k, 0.0)] for k in KINDS] + [[(a, -float(g) / 2), (a, float(g) / 2), (b, 0.0)] for a, b, g in PAIRS]
rows = (len(want) + COLS - 1) // COLS; sheet = np.zeros((rows * SIZE, COLS * SIZE, 4), np.float32)
for i, group in enumerate(want):
    shown = []
    for name, x in group:
        fam = [o for o in family(roots[name]) if not o.name.startswith("far_")]
        copy = {o: o.copy() for o in fam}
        for o, c in copy.items():
            s.collection.objects.link(c)
            if o.parent in copy: c.parent = copy[o.parent]; c.matrix_parent_inverse = o.matrix_parent_inverse
            c.hide_render = False
            shown.append(c)
        copy[roots[name]].location = (x, 0, 0)
    bpy.context.view_layer.update()
    P = [o.matrix_world @ Vector(c) for o in shown if o.type == "MESH" for c in o.bound_box]
    c = (Vector(min(p[k] for p in P) for k in range(3)) + Vector(max(p[k] for p in P) for k in range(3))) / 2
    r = cam.rotation_euler.to_matrix(); R, U = r @ Vector((1, 0, 0)), r @ Vector((0, 1, 0))
    us, vs = [(p - c).dot(R) for p in P], [(p - c).dot(U) for p in P]
    c += R * (max(us) + min(us)) / 2 + U * (max(vs) + min(vs)) / 2
    cam.data.ortho_scale = max(max(us) - min(us), max(vs) - min(vs)) * 1.1; cam.location = c + d * 30; cam.data.clip_end = 100
    f = os.path.join(ROOT, "target", "icon.png"); s.render.filepath = f; bpy.ops.render.render(write_still=True, scene=s.name)
    im = bpy.data.images.load(f, check_existing=False); a = np.empty(SIZE * SIZE * 4, np.float32); im.pixels.foreach_get(a); bpy.data.images.remove(im)
    y = rows - 1 - i // COLS; x = i % COLS; sheet[y * SIZE:(y + 1) * SIZE, x * SIZE:(x + 1) * SIZE] = a.reshape(SIZE, SIZE, 4)
    for o in shown: bpy.data.objects.remove(o)
im = bpy.data.images.new("sheet", COLS * SIZE, rows * SIZE, alpha=True); im.pixels.foreach_set(sheet.ravel())
os.makedirs(os.path.join(ROOT, "assets", "ui"), exist_ok=True); im.filepath_raw = os.path.join(ROOT, "assets", "ui", "props.png"); im.file_format = "PNG"; im.save()
print("icons:", len(want), "個", rows, "行")
