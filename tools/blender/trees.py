"""木と下草。枝の絵を貼った板を組み合わせ、近・中・遠の3段階で作る。
頂点色：R=内側の暗さ、G=風のゆれやすさ、B=枝ごとの位相。UV1：x=絵の番号、y=1なら幹。"""
src = open(__file__.replace("trees.py", "foliage.py"), encoding="utf8").read()
_n = __name__; __name__ = "lib"; __file__ = __file__.replace("trees.py", "foliage.py"); exec(compile(src, __file__, "exec")); __name__ = _n
LAYER = dict(cedar_a=0, cedar_b=1, broad_a=2, broad_b=3, bush=4, imp_cedar=5, imp_cedar_tall=6, imp_broad=7, fern=8, blades=9)

class Tree:
    def __init__(s): s.v, s.f, s.uv, s.uv1, s.c, s.n = [], [], [], [], [], []
    def quad(s, P, UV, layer, C, N, trunk=0):
        b = len(s.v); s.v += [tuple(p) for p in P]; s.n += [tuple(n) for n in N]; s.uv += UV; s.uv1 += [(layer, trunk)] * len(P); s.c += C; s.f.append(tuple(range(b, b + len(P))))
    def trunk(s, pts, rad, seg=9, vs=0.35):
        P = [Vector(p) for p in pts]; acc = 0; ph = rnd.random()
        for i in range(len(P) - 1):
            a, b = P[i], P[i + 1]; L = (b - a).length
            for k in range(seg):
                q = []; n = []
                for (p, r, kk) in ((a, rad[i], k), (a, rad[i], k + 1), (b, rad[i + 1], k + 1), (b, rad[i + 1], k)):
                    t = kk * math.tau / seg; o = Vector((math.cos(t), math.sin(t), 0)); q.append(p + o * r); n.append(o)
                w0, w1 = (a.z / 20) ** 2, (b.z / 20) ** 2
                s.quad(q, [(k / seg * 2, acc * vs), ((k + 1) / seg * 2, acc * vs), ((k + 1) / seg * 2, (acc + L) * vs), (k / seg * 2, (acc + L) * vs)], 14, [(0.8, w0, 0, 1)] * 2 + [(0.6, w1, 0, 1)] * 2, n, 1)
            acc += L
    def spray(s, p, d, L, W, layer, axis_z, droop=0.25, seg=3, roll=0.0, ao=(0.4, 1.0), flip=False, u0=0.0, u1=1.0, soft=None, wind=None):
        """枝1本分の板。根元 p から d の向きへ、重みで垂れながら伸びる。"""
        p, d = Vector(p), Vector(d).normalized(); side = d.cross(Vector((0, 0, 1)))
        if side.length < 0.05: side = Vector((1, 0, 0))
        side = Matrix.Rotation(roll, 3, d) @ side.normalized(); ph = rnd.random(); up = side.cross(d)
        rows = []
        for i in range(seg + 1):
            t = i / seg; c = p + d * L * t - Vector((0, 0, 1)) * droop * L * t * t
            hang = -up * W * 0.10; rows.append((t, c, hang))
        for (t0, c0, h0), (t1, c1, h1) in zip(rows, rows[1:]):
            P, U, C, N = [], [], [], []
            for t, c, h, sx in ((t0, c0, h0, -1), (t0, c0, h0, 1), (t1, c1, h1, 1), (t1, c1, h1, -1)):
                q = c + side * sx * W / 2 + h; P.append(q); U.append(((u0 if (sx < 0) != flip else u1), t))
                o = (soft(q) if soft else Vector((q.x, q.y, 0)).normalized() * 0.75 + Vector((0, 0, 0.65))); N.append((o * 0.8 + up * 0.35 * (1 if up.z >= 0 else -1)).normalized())
                a = ao[0] + (ao[1] - ao[0]) * min(1, t * 1.1); C.append((a, wind(q) if wind else min(1, (q.z / 20) ** 2 + 0.25 * t), ph, 1))
            s.quad(P, U, layer, C, N)
    def obj(s, name, sc):
        me = bpy.data.meshes.new(name); me.from_pydata(s.v, [], s.f)
        for nm, data in (("UVMap", s.uv), ("Layer", s.uv1)):
            l = me.uv_layers.new(name=nm); l.data.foreach_set("uv", np.array(data, np.float32).ravel())
        c = me.color_attributes.new("Color", "FLOAT_COLOR", "CORNER"); c.data.foreach_set("color", np.array(s.c, np.float32).ravel())
        me.normals_split_custom_set_from_vertices(s.n)
        o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); return o

def cedar(seed, H, base, R, lod):
    rnd.seed(seed); T = Tree(); r0 = H * 0.0125
    bend = Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), 0)) * H * 0.008
    n = 6 if lod == 0 else 3; ax = lambda z: bend * math.sin(z / H * 3)
    zs = [-0.6] + [H * i / n for i in range(1, n + 1)]; T.trunk([ax(z) + Vector((0, 0, z)) for z in zs], [r0 * 1.35] + [r0 * (1 - i / n * 0.93) for i in range(1, n + 1)], 10 if lod == 0 else 5)
    k = 150 if lod == 0 else 52
    for i in range(k):
        t = (i + 0.5) / k; z = H * (base + (0.985 - base) * t ** 0.92); f = (z / H - base) / (1 - base)
        L = R * (min(1, f * 5 + 0.45)) * (1 - f) ** 0.72 * rnd.uniform(0.72, 1.15) + H * 0.018
        a = i * 2.39996 + rnd.uniform(-0.4, 0.4); el = -0.22 + f * 0.95 + rnd.uniform(-0.15, 0.15); d = Vector((math.cos(a) * math.cos(el), math.sin(a) * math.cos(el), math.sin(el)))
        lay = LAYER["cedar_a" if rnd.random() < 0.6 else "cedar_b"]; W = L * (0.95 if lod == 0 else 1.5) + 0.25; p = ax(z) + Vector((0, 0, z)); lo = 0.28 + 0.35 * f
        T.spray(p, d, L * 1.08, W, lay, None, 0.18 - f * 0.2, 3 if lod == 0 else 1, rnd.uniform(-0.45, 0.45), (lo, 1.0), rnd.random() < 0.5)
        if lod == 0: T.spray(p, d, L * 0.98, W * 0.8, lay, None, 0.2 - f * 0.2, 2, 1.25 + rnd.uniform(-0.3, 0.3), (lo * 0.9, 0.92), rnd.random() < 0.5)
    for i in range(3 if lod == 0 else 2): a = i * 2.1; T.spray(ax(H) + Vector((0, 0, H * 0.94)), (math.cos(a) * 0.12, math.sin(a) * 0.12, 1), H * 0.075, H * 0.05, 0, None, 0, 1, a, (0.8, 1.0))
    # 下枝を払ったあとの枯れ枝
    return T

def broad(seed, H, lod):
    rnd.seed(seed); T = Tree(); top = Vector((rnd.uniform(-0.4, 0.4), rnd.uniform(-0.4, 0.4), H * 0.42)); r0 = H * 0.018
    T.trunk([(0, 0, -0.5), (top.x * 0.3, top.y * 0.3, H * 0.2), top], [r0 * 1.4, r0, r0 * 0.8], 9 if lod == 0 else 5)
    lobes = []
    for i in range(7):
        a = i * math.tau / 6 + rnd.uniform(-0.4, 0.4); q = Vector((math.cos(a) * H * 0.23, math.sin(a) * H * 0.23, H * rnd.uniform(0.52, 0.72))) if i < 6 else Vector((0, 0, H * 0.82)); lobes.append((q, H * rnd.uniform(0.17, 0.23)))
        if lod == 0: T.trunk([top * 0.9, top.lerp(q, 0.55) + Vector((0, 0, -0.2)), q], [r0 * 0.6, r0 * 0.38, r0 * 0.12], 5)
    ctr = Vector((0, 0, H * 0.6)); soft = lambda p: ((p - ctr) * Vector((1, 1, 1.1))).normalized() + Vector((0, 0, 0.25)); wind = lambda q: min(1, (q.z / 12) ** 1.5 * 0.7)
    n = 24 if lod == 0 else 8
    for q, r in lobes:
        for i in range(n):
            z = 1 - 2 * (i + 0.5) / n; a = i * 2.39996 + rnd.random(); o = Vector((math.sqrt(1 - z * z) * math.cos(a), math.sqrt(1 - z * z) * math.sin(a), z * 0.85))
            p = q + o * r * rnd.uniform(0.1, 0.5); L = r * rnd.uniform(0.85, 1.2) * (1 if lod == 0 else 1.45); d = o + Vector((rnd.uniform(-0.4, 0.4), rnd.uniform(-0.4, 0.4), rnd.uniform(-0.1, 0.5)))
            T.spray(p, d, L, L * 1.05, LAYER["broad_a" if rnd.random() < 0.5 else "broad_b"], None, 0.15, 2 if lod == 0 else 1, rnd.uniform(-1.4, 1.4), (0.35, 1.0 if z > -0.3 else 0.6), rnd.random() < 0.5, soft=soft, wind=wind)
    return T

def bush(seed, H, lod):
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x, p.y, 0.5 + p.z * 0.4)).normalized(); wind = lambda q: min(0.5, q.z * 0.18)
    for i in range(26 if lod == 0 else 9):
        a = i * 2.39996; el = rnd.uniform(0.35, 1.4); o = Vector((math.cos(a) * math.cos(el), math.sin(a) * math.cos(el), math.sin(el))); L = H * rnd.uniform(0.55, 0.95) * (1 if lod == 0 else 1.25)
        T.spray(o * H * 0.08, o, L, L * 0.95, LAYER["bush" if rnd.random() < 0.65 else "broad_b"], None, 0.2, 2 if lod == 0 else 1, rnd.uniform(-1, 1), (0.25, 1.0), rnd.random() < 0.5, soft=soft, wind=wind)
    return T

def ferns(seed):
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.4, p.y * 0.4, 1)).normalized(); wind = lambda q: q.z * 0.35
    for i in range(11):
        a = i * 2.39996 + rnd.uniform(-0.2, 0.2); el = rnd.uniform(0.55, 1.15); L = rnd.uniform(0.5, 0.85)
        T.spray((0, 0, -0.02), (math.cos(a) * math.cos(el), math.sin(a) * math.cos(el), math.sin(el)), L, L * 0.62, LAYER["fern"], None, 0.55, 4, rnd.uniform(-0.2, 0.2), (0.3, 1.0), soft=soft, wind=wind)
    return T

def grass(seed, n, h, w, spread, lean):
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.3, p.y * 0.3, 1)).normalized(); wind = lambda q: q.z * 0.6
    for i in range(n):
        a = rnd.uniform(0, math.tau); r = spread * math.sqrt(rnd.random()); el = math.pi / 2 - rnd.uniform(0.05, lean); b = rnd.uniform(0, math.tau); L = h * rnd.uniform(0.55, 1.1)
        T.spray((math.cos(a) * r, math.sin(a) * r, -0.03), (math.cos(b) * math.cos(el), math.sin(b) * math.cos(el), math.sin(el)), L, w * rnd.uniform(0.7, 1.2), LAYER["blades"], None, rnd.uniform(0.1, 0.45), 2, rnd.uniform(-0.5, 0.5), (0.35, 1.0), u0=0.58, u1=0.92, soft=soft, wind=wind)
    return T

def sasa(seed):
    """笹。細い茎の先に、大きな葉が手のひら状に付く。"""
    rnd.seed(seed); T = Tree(); soft = lambda p: Vector((p.x * 0.3, p.y * 0.3, 1)).normalized(); wind = lambda q: q.z * 0.35
    for i in range(15):
        a = rnd.uniform(0, math.tau); r = 0.42 * math.sqrt(rnd.random()); h = rnd.uniform(0.35, 0.8); b = Vector((math.cos(a) * r, math.sin(a) * r, -0.03)); t = b + Vector((rnd.uniform(-0.12, 0.12), rnd.uniform(-0.12, 0.12), h))
        T.spray(b, t - b, (t - b).length, 0.012, LAYER["blades"], None, 0, 1, 0, (0.3, 0.7), u0=0.7, u1=0.8, soft=soft, wind=wind)
        for k in range(5):
            c = k * 1.26 + rnd.uniform(-0.3, 0.3); el = rnd.uniform(-0.1, 0.6); L = rnd.uniform(0.17, 0.27)
            T.spray(t - Vector((0, 0, rnd.uniform(0, 0.1))), (math.cos(c) * math.cos(el), math.sin(c) * math.cos(el), math.sin(el)), L, L * 0.55, LAYER["blades"], None, 0.35, 2, rnd.uniform(-0.3, 0.3), (0.6, 1.0), u0=0.0, u1=0.5, soft=soft, wind=wind)
    return T

def impostor(name, H, W, planes=3):
    T = Tree(); u = W / H / 2
    for k in range(planes):
        a = k * math.pi / planes; s = Vector((math.cos(a), math.sin(a), 0)); f = Vector((-math.sin(a), math.cos(a), 0)); P = [s * -W / 2, s * W / 2, s * W / 2 + Vector((0, 0, H)), s * -W / 2 + Vector((0, 0, H))]
        N = [(s * q + Vector((0, 0, 0.6))).normalized() for q in (-1, 1, 1, -1)]
        T.quad(P, [(0.5 - u, 0), (0.5 + u, 0), (0.5 + u, 1), (0.5 - u, 1)], LAYER["imp_" + name], [(0.6, 0, 0, 1), (0.6, 0, 0, 1), (1, 0.6, 0, 1), (1, 0.6, 0, 1)], N)
    return T

def tex_nodes(kind):
    """木を遠景用に描くときの材質。UV1 の番号で絵を切り替える。"""
    m = bpy.data.materials.new("sm_imp_" + kind); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear(); N, K = nt.nodes, nt.links
    out = N.new("ShaderNodeOutputMaterial"); em = N.new("ShaderNodeEmission"); tr = N.new("ShaderNodeBsdfTransparent"); mx = N.new("ShaderNodeMixShader"); K.new(mx.outputs[0], out.inputs[0]); K.new(tr.outputs[0], mx.inputs[1]); K.new(em.outputs[0], mx.inputs[2])
    uv = N.new("ShaderNodeUVMap"); uv.uv_map = "UVMap"; l = N.new("ShaderNodeUVMap"); l.uv_map = "Layer"; sp = N.new("ShaderNodeSeparateXYZ"); K.new(l.outputs[0], sp.inputs[0])
    col = None; al = None
    for name, i in LAYER.items():
        if i > 4: continue
        t = N.new("ShaderNodeTexImage"); t.image = bpy.data.images.load(os.path.join(DST, name + "_color.png")); t.image.colorspace_settings.name = "Non-Color"; t.image.alpha_mode = "CHANNEL_PACKED"; K.new(uv.outputs[0], t.inputs[0])
        c = N.new("ShaderNodeMath"); c.operation = "COMPARE"; c.inputs[1].default_value = i; c.inputs[2].default_value = 0.3; K.new(sp.outputs[0], c.inputs[0])
        a = N.new("ShaderNodeMath"); a.operation = "MULTIPLY"; K.new(c.outputs[0], a.inputs[0]); K.new(t.outputs[1], a.inputs[1])
        v = N.new("ShaderNodeVectorMath"); v.operation = "SCALE"; K.new(t.outputs[0], v.inputs[0]); K.new(c.outputs[0], v.inputs[3])
        if col is None: col, al = v.outputs[0], a.outputs[0]
        else:
            s = N.new("ShaderNodeVectorMath"); K.new(col, s.inputs[0]); K.new(v.outputs[0], s.inputs[1]); col = s.outputs[0]; q = N.new("ShaderNodeMath"); K.new(al, q.inputs[0]); K.new(a.outputs[0], q.inputs[1]); al = q.outputs[0]
    # 幹
    b = N.new("ShaderNodeVectorMath"); b.operation = "SCALE"; b.inputs[0].default_value = (0.13, 0.075, 0.045); K.new(sp.outputs[1], b.inputs[3]); s = N.new("ShaderNodeVectorMath"); K.new(col, s.inputs[0]); K.new(b.outputs[0], s.inputs[1]); col = s.outputs[0]
    q = N.new("ShaderNodeMath"); K.new(al, q.inputs[0]); K.new(sp.outputs[1], q.inputs[1]); g = N.new("ShaderNodeMath"); g.operation = "GREATER_THAN"; g.inputs[1].default_value = 0.4; K.new(q.outputs[0], g.inputs[0]); K.new(g.outputs[0], mx.inputs[0])
    if kind == "color":
        vc = N.new("ShaderNodeVertexColor"); vc.layer_name = "Color"; sc = N.new("ShaderNodeSeparateColor"); K.new(vc.outputs[0], sc.inputs[0]); w = N.new("ShaderNodeVectorMath"); w.operation = "SCALE"; K.new(col, w.inputs[0]); K.new(sc.outputs[0], w.inputs[3]); K.new(w.outputs[0], em.inputs[0])
    else:
        ge = N.new("ShaderNodeNewGeometry"); t = N.new("ShaderNodeVectorTransform"); t.vector_type = "NORMAL"; t.convert_from = "WORLD"; t.convert_to = "CAMERA"; k = N.new("ShaderNodeVectorMath"); k.operation = "MULTIPLY_ADD"; k.inputs[1].default_value = (0.5, 0.5, -0.5); k.inputs[2].default_value = (0.5, 0.5, 0.5)
        K.new(ge.outputs["Normal"], t.inputs[0]); K.new(t.outputs[0], k.inputs[0]); K.new(k.outputs[0], em.inputs[0])
    return m

TREES = {"cedar": (lambda l: cedar(3, 18.0, 0.22, 2.5, l), 18.0, 7.0), "cedar_tall": (lambda l: cedar(8, 24.0, 0.42, 2.7, l), 24.0, 8.0), "broad": (lambda l: broad(5, 10.0, l), 10.0, 9.6)}
# 1. 遠景用の絵
for name, (f, H, W) in TREES.items():
    sc = scene("imp"); o = f(0).obj(name, sc)
    shoot(sc, [o], "imp_" + name, (0, 0, H / 2), (H, H), (0, -1, 0), (0, 0, 1), mats=tex_nodes)
# 2. 立体
sc = scene("trees"); objs = []
def add(name, T): o = T.obj(name, sc); o.data.materials.append(mat("foliage", (1, 1, 1), 0.8, double=True) if "foliage" not in MATS else MATS["foliage"]); objs.append(o); print(name, sum(len(p.vertices) - 2 for p in o.data.polygons))
for name, (f, H, W) in TREES.items(): add(name + "_0", f(0)); add(name + "_1", f(1)); add(name + "_2", impostor(name, H, W))
add("bush_0", bush(4, 1.7, 0)); add("bush_1", bush(4, 1.7, 1)); add("fern_0", ferns(6)); add("grass_0", grass(9, 46, 0.42, 0.016, 0.34, 0.6)); add("grass_1", grass(12, 34, 0.75, 0.02, 0.3, 0.45)); add("rice_0", grass(15, 30, 0.6, 0.02, 0.13, 0.35)); add("sasa_0", sasa(21))
export("plants", objs)
finish(bpy.data.scenes[0])
