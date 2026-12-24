"""作った glb を並べて下見の画像にする。使い方: send.py preview.py 出力.png 名前 [名前...] [az=35] [el=18] [node:回転...]"""
exec(compile(open(__file__.replace("preview.py", "kit.py"), encoding="utf8").read(), "kit.py", "exec"))
home = bpy.context.scene
opts = dict(a.split("=") for a in ARGS if "=" in a); names = [a for a in ARGS[1:] if "=" not in a]
s = scene("preview"); x = 0; objs = []
for n in names:
    bpy.ops.object.select_all(action="DESELECT")
    bpy.ops.import_scene.gltf(filepath=os.path.join(OUT, n + ".glb"))
    # 遠く用の軽い形（far_）は、近く用と重なるので外す
    for o in list(bpy.context.selected_objects):
        if o.name.startswith("far_"): bpy.data.objects.remove(o)
    new = list(bpy.context.selected_objects); objs += new
    # 頂点色は汚れの計算用なので、下見では消す
    for o in new:
        if o.type == "MESH":
            for c in list(o.data.color_attributes): o.data.color_attributes.remove(c)
    for m in bpy.data.materials:
        if m.use_nodes:
            for n in m.node_tree.nodes:
                if n.type == "BSDF_PRINCIPLED" and n.inputs["Base Color"].is_linked:
                    q = next((x for x in m.node_tree.nodes if x.type in ("MIX", "MIX_RGB")), None); c = next((tuple(i.default_value) for i in q.inputs if i.type == "RGBA" and not i.is_linked), None) if q else None
                    m.node_tree.links.remove(n.inputs["Base Color"].links[0]); n.inputs["Base Color"].default_value = c or (0.5, 0.5, 0.5, 1)
    for o in new:
        for k, v in opts.items():
            if k not in ("eye", "look") and o.name.split(".")[0] == k: o.rotation_mode = "XYZ"; o.rotation_euler.x += math.radians(float(v))
    bpy.context.view_layer.update()
    P = [o.matrix_world @ Vector(c) for o in new if o.type == "MESH" for c in o.bound_box]
    w = max(p.x for p in P) - min(p.x for p in P); sh = 0 if "eye" in opts else x - min(p.x for p in P)
    for o in new:
        if o.parent is None: o.location.x += sh
    x += w + 0.6
if "only" in opts:
    x = 0; keep = opts["only"].split(","); roots = {o.name.split(".")[0]: o for o in objs if o.parent is None}
    for o in list(objs):
        r = o
        while r.parent: r = r.parent
        if r.name.split(".")[0] not in keep: objs.remove(o); bpy.data.objects.remove(o)
    for k in keep:
        r = roots[k]; r.location = (0, 0, 0); bpy.context.view_layer.update(); fam = [o for o in objs if o == r or o.parent == r or (o.parent and o.parent.parent == r)]
        Q = [o.matrix_world @ Vector(c) for o in fam if o.type == "MESH" for c in o.bound_box]; r.location.x = x - min(q.x for q in Q); x += max(q.x for q in Q) - min(q.x for q in Q) + 0.8
bpy.context.view_layer.update()
P = [o.matrix_world @ Vector(c) for o in objs if o.type == "MESH" for c in o.bound_box]
lo = Vector(min(p[i] for p in P) for i in range(3)); hi = Vector(max(p[i] for p in P) for i in range(3)); c = (lo + hi) / 2; r = (hi - lo).length / 2
me = bpy.data.meshes.new("floor"); me.from_pydata([(c.x + a * r * 8, c.y + b * r * 8, lo.z) for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))], [], [(0, 1, 2, 3)]); f = bpy.data.objects.new("floor", me); s.collection.objects.link(f)
az, el = math.radians(float(opts.get("az", 35))), math.radians(float(opts.get("el", 16)))
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); s.collection.objects.link(cam); s.camera = cam; cam.data.lens = 60
d = Vector((math.sin(az) * math.cos(el), math.cos(az) * math.cos(el), math.sin(el))); cam.location = c + d * r * float(opts.get("dist", 3.3)); cam.rotation_euler = (-d).to_track_quat("-Z", "Y").to_euler()
if "eye" in opts:
    a, b = (Vector([float(v) for v in opts[q].split(",")]) for q in ("eye", "look")); cam.location = a; cam.rotation_euler = (b - a).to_track_quat("-Z", "Y").to_euler(); cam.data.lens = float(opts.get("lens", 24)); cam.data.clip_start = 0.02
l = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN")); l.data.energy = 3.5; l.data.angle = 0.05; l.rotation_euler = (math.radians(48), 0, az + math.radians(150)); s.collection.objects.link(l)
w = bpy.data.worlds.get("sm_world") or bpy.data.worlds.new("sm_world"); s.world = w; w.use_nodes = True
bg = next((n for n in w.node_tree.nodes if n.type == "BACKGROUND"), None)
if bg: bg.inputs[0].default_value = (0.55, 0.65, 0.8, 1); bg.inputs[1].default_value = 0.7
if bpy.app.background:  # 画面なしのときは、画面の仕組みを使わない Cycles で少しだけ計算する
    s.render.engine = "CYCLES"; s.cycles.device = "CPU"; s.cycles.samples = 16; s.cycles.use_denoising = True; s.render.threads_mode = "FIXED"; s.render.threads = 5
else: s.render.engine = "BLENDER_EEVEE" if "BLENDER_EEVEE" in [e.identifier for e in s.render.bl_rna.properties["engine"].enum_items] else s.render.engine
s.render.resolution_x, s.render.resolution_y = int(opts.get("w", 1500)), int(opts.get("h", 850)); s.render.filepath = os.path.abspath(ARGS[0]); s.view_settings.view_transform = "AgX"
bpy.ops.render.render(write_still=True)
finish(home)
