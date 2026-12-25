//! 森と下草。
//!
//! 木は、近くだけ1本ずつ置き（GPUでまとめて描かれる）、遠くは 32m 四方ごとに1つのメッシュにまとめる。
//! 下草と稲は、実際に生える株だけを地形からチャンク単位（8〜32m）で事前ベイクして並べる。

use crate::ground::{FAR, GroundMaterials, OUTER};
use crate::sim::Sim;
use crate::sky::MainCamera;
use crate::textures;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{RenderLayers, VisibilityRange},
    gltf::{Gltf, GltfMesh},
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology, VertexAttributeValues},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MeshPipelineKey},
    prelude::*,
    render::render_resource::*,
    shader::ShaderRef,
    tasks::ComputeTaskPool,
};
use sim_core::noise::{fbm, hash3};
use sim_core::worldgen::{Site, macro_at, stand, tree};
use std::collections::{BTreeMap, BTreeSet};

pub type LeafMat = ExtendedMaterial<StandardMaterial, LeafExt>;

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct LeafExt {
    /// 風の向き（x, z）と強さ
    #[uniform(100)]
    pub wind: Vec4,
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    leaf_a: Handle<Image>,
    #[texture(103, dimension = "2d_array")]
    leaf_b: Handle<Image>,
    #[texture(104, dimension = "2d_array")]
    bark_a: Handle<Image>,
    #[texture(105, dimension = "2d_array")]
    bark_b: Handle<Image>,
}
const SHADER: &str = "shaders/foliage.wesl";
impl MaterialExtension for LeafExt {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    /// 深さだけ先に描いてあるので、色を塗るときは「同じ深さの画素」だけを塗る。
    /// 葉は何枚も重なるため、見えない葉の光を計算しないことが効く。
    fn specialize(
        _: &MaterialExtensionPipeline,
        d: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let prepass = d.vertex.shader_defs.contains(&"PREPASS_PIPELINE".into());
        if !prepass
            && key.mesh_key.contains(MeshPipelineKey::DEPTH_PREPASS)
            && let Some(ds) = &mut d.depth_stencil
        {
            ds.depth_compare = Some(CompareFunction::Equal);
            ds.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

pub struct FoliagePlugin;
impl Plugin for FoliagePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<LeafMat>::default())
            .add_systems(Startup, |mut c: Commands, a: Res<AssetServer>| c.insert_resource(PlantsFile(a.load("models/plants.glb"))))
            .add_systems(Update, (prepare.run_if(not(resource_exists::<Forest>)), reset_trees, fell_trees, stream_trees, carpet, falling).chain());
    }
}

#[derive(Resource)]
struct PlantsFile(Handle<Gltf>);

/// 変換済みの枝葉の絵。地面の素材と一緒に、別のスレッドで用意する
#[derive(Resource)]
pub struct LeafTextures(pub [Vec<u8>; 2]);

/// 木の区画の大きさ（m）。
const CHUNK: f32 = 32.0;
/// 近景・中景の境目と、1本ずつ置くのをやめて板の絵に替える距離（m）。MID は foliage.wesl の MID と合わせる。
const NEAR: f32 = 55.0;
const MID: f32 = 92.0;
/// これより近い区画では、板ではなく中景の形で影を落とす（m）。
const SHADE: f32 = 34.0;
/// 影だけを落とすものの層。カメラには映らず、太陽、月、作業灯にだけ見える。
/// 細かい葉の形で影の画像を何段も描くと、画面を描くより重くなるため、影は軽い形に任せる
pub const SHADOW_LAYER: usize = 2;

#[derive(Clone)]
struct Tree {
    /// `Sim::trees` の番号
    id: u32,
    pos: Vec3,
    yaw: f32,
    scale: f32,
    /// 見た目（`LOOKS` の番号）
    look: u8,
    alive: bool,
}

#[derive(Default)]
struct Chunk {
    trees: Vec<Tree>,
    /// 板の木をまとめたもの：見える側と、影だけを落とす側
    far: Option<[Entity; 2]>,
    near: Vec<(usize, Vec<Entity>)>,
    /// 近くの木の影だけを落とす、軽い形（木の番号と）
    shade: Vec<(usize, Entity)>,
    dirty: bool,
}

impl Chunk {
    /// 板の木と、その影の形。立っている木がなければ `None`。
    fn far_shapes(&self) -> Option<(Stand, Mesh)> {
        let mut m = Stand::default();
        let mut hulls = Hulls::default();
        for t in self.trees.iter().filter(|t| t.alive) {
            let q = Transform::from_translation(t.pos).with_rotation(Quat::from_rotation_y(t.yaw)).with_scale(Vec3::splat(t.scale));
            m.add(t.look, t.pos, t.yaw, t.scale, 1.0);
            hulls.add(t.look, q);
        }
        (!m.is_empty()).then(|| (m, hulls.mesh()))
    }
}

/// 事前ベイク用の1株データ（リングごとに間引き済み）。
struct PlantData {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    uv1: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
impl PlantData {
    fn from_mesh(m: &Mesh) -> Self {
        Self {
            pos: floats3(m, Mesh::ATTRIBUTE_POSITION),
            nor: floats3(m, Mesh::ATTRIBUTE_NORMAL),
            uv: floats2(m, Mesh::ATTRIBUTE_UV_0),
            uv1: floats2(m, Mesh::ATTRIBUTE_UV_1),
            col: colors(m),
            idx: m.indices().expect("番号").iter().map(|i| i as u32).collect(),
        }
    }
}

#[derive(Resource)]
pub struct Forest {
    mat: Handle<LeafMat>,
    /// 幹と枝の素材（不透明＋裏面カリングあり）
    trunk_mat: Handle<LeafMat>,
    /// 影だけを落とす立体の素材
    plain: Handle<StandardMaterial>,
    chunks: Vec<Chunk>,
    n: i32,
    /// 各木の (葉[LOD0, LOD1], 幹[LOD0, LOD1], 影用一体[LOD1])
    lods: BTreeMap<u8, ([Option<Handle<Mesh>>; 2], [Option<Handle<Mesh>>; 2], Handle<Mesh>)>,
    /// 段ごとの間引き済み草テンプレート（事前ベイク用）
    plant_tpls: [[PlantData; PLANTS.len()]; 4],
    /// 段ごとの間引き済み稲テンプレート（事前ベイク用）
    rice_tpls: [PlantData; 4],
    /// 敷いた草・稲のチャンク。（段、チャンク横、チャンク縦）→ Some(Entity) または None(空)
    shown: BTreeMap<(usize, i32, i32), Option<Entity>>,
    /// 地形変更で再ベイク待ちのチャンク（1フレーム少しずつ更新してスパイクを防ぐ）
    dirty_queue: BTreeSet<(usize, i32, i32)>,
    /// まだ焼いていない、これから見えるチャンク
    wait: BTreeSet<(usize, i32, i32)>,
    /// 最後に焼き直したチャンク。次はこの後ろから選ぶ（掘り続けていても、遠い段まで順に回る）
    dirty_at: (usize, i32, i32),
    /// 前に敷き直したときの、目の位置
    laid: Vec3,
    /// 田にかかる 4m 四方。値は、畔を含まず全部が泥か
    paddy: BTreeMap<(i32, i32), bool>,
    /// 決まった所に植える草。並びは [`WEEDS`]
    weeds: Vec<Mesh>,
    pub ready: bool,
}
impl Forest {
    /// 岩場の草1株（種類 0〜3）。近くで見る形と、葉を減らして太らせた、離れて見る形。
    pub fn weed(&self, k: usize) -> ([Mesh; 2], Handle<LeafMat>) {
        let (near, mat) = self.weeds(std::iter::once((k, Transform::IDENTITY)));
        let far = thin(&near, 3, 1.7);
        ([near, far], mat)
    }
    /// 決まった所に生えた草を、1つの形にまとめる。`at` は（[`WEEDS`] の番号、置き方）。
    pub fn weeds(&self, at: impl Iterator<Item = (usize, Transform)>) -> (Mesh, Handle<LeafMat>) {
        let mut out = Merge::default();
        for (k, t) in at {
            let tint = rnd((t.translation.x * 32.0) as i32, (t.translation.z * 32.0) as i32, 19);
            // 色味は株ごとに少し変える
            out.add(&self.weeds[k], t, |u, c| {
                trunk_code(u);
                c[2] = (c[2] + tint).fract();
            });
        }
        (out.mesh(), self.mat.clone())
    }
    /// [`weeds`](Self::weeds) の、葉を減らして太らせた軽い形。離れて見るときに使う。
    pub fn weeds_far(&self, at: impl Iterator<Item = (usize, Transform)>) -> Mesh {
        // 花は、太らせると大きな白い板に見えるので、そのまま残す
        let (flower, leaf): (Vec<_>, Vec<_>) = at.partition(|a| WEEDS[a.0] == "fleabane_0");
        let mut out = Merge::default();
        out.add(&thin(&self.weeds(leaf.into_iter()).0, 3, 1.7), Transform::default(), |_, _| {});
        out.add(&self.weeds(flower.into_iter()).0, Transform::default(), |_, _| {});
        out.mesh()
    }
}
/// 決まった所に植える草の種類。はじめの4つは岩場や法面の割れ目に生える。
pub const WEEDS: [&str; 12] =
    ["fern_0", "sasa_0", "grass_1", "seedling_0", "grass_0", "mugwort_0", "fleabane_0", "horsetail_0", "plantain_0", "clover_0", "seri_0", "susuki_0"];

/// [`WEEDS`] の次の番号。根元から放射状に茂る、丈のある草株
pub const TUSSOCK: usize = WEEDS.len();

/// 倒れていく木。
#[derive(Component)]
struct Falling {
    t: f32,
    axis: Vec3,
    rot: Quat,
}

fn floats2(m: &Mesh, a: bevy::mesh::MeshVertexAttribute) -> Vec<[f32; 2]> {
    match m.attribute(a) {
        Some(VertexAttributeValues::Float32x2(v)) => v.clone(),
        o => panic!("植物のモデルの形式が違います: {:?}", o.map(|v| v.len())),
    }
}
fn floats3(m: &Mesh, a: bevy::mesh::MeshVertexAttribute) -> Vec<[f32; 3]> {
    m.attribute(a).and_then(|v| v.as_float3()).expect("植物のモデルの形式").to_vec()
}
fn colors(m: &Mesh) -> Vec<[f32; 4]> {
    match m.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(v)) => v.clone(),
        Some(VertexAttributeValues::Unorm16x4(v)) => v.iter().map(|c| c.map(|k| k as f32 / 65535.0)).collect(),
        Some(VertexAttributeValues::Unorm8x4(v)) => v.iter().map(|c| c.map(|k| k as f32 / 255.0)).collect(),
        _ => vec![[1.0; 4]; m.count_vertices()],
    }
}

/// 頂点をためて1つのメッシュにする。
#[derive(Default)]
struct Merge {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    uv1: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
impl Merge {
    fn add(&mut self, m: &Mesh, t: Transform, edit: impl Fn(&mut [f32; 2], &mut [f32; 4])) {
        let base = self.pos.len() as u32;
        self.pos.extend(floats3(m, Mesh::ATTRIBUTE_POSITION).iter().map(|p| t.transform_point(Vec3::from(*p)).to_array()));
        self.nor.extend(floats3(m, Mesh::ATTRIBUTE_NORMAL).iter().map(|p| (t.rotation * Vec3::from(*p)).to_array()));
        self.uv.extend(floats2(m, Mesh::ATTRIBUTE_UV_0));
        for (mut u, mut c) in floats2(m, Mesh::ATTRIBUTE_UV_1).into_iter().zip(colors(m)) {
            edit(&mut u, &mut c);
            self.uv1.push(u);
            self.col.push(c);
        }
        self.idx.extend(m.indices().expect("番号").iter().map(|i| i as u32 + base));
    }
    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.uv1)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// 遠くの木が影を落とすときの輪郭。名前、木の高さ（m）、下から順の [高さ, 半径]（木の高さを1とする）。`tools/hull.py` で絵から測った。
/// 板の木は絵の7割が透明で、影の画像を何段も塗ると重い。穴のない形なら、ほとんど手間がかからない
#[allow(clippy::type_complexity)]
const HULL: [(&str, f32, [[f32; 2]; 8]); 11] = [
    ("cedar", 18.6, [[0.000, 0.013], [0.126, 0.013], [0.165, 0.068], [0.353, 0.093], [0.540, 0.076], [0.728, 0.055], [0.916, 0.026], [0.975, 0.002]]),
    ("cedar_tall", 24.6, [[0.000, 0.011], [0.300, 0.011], [0.332, 0.039], [0.483, 0.086], [0.634, 0.061], [0.785, 0.052], [0.936, 0.023], [0.983, 0.002]]),
    ("cedar_old", 18.6, [[0.000, 0.010], [0.368, 0.010], [0.397, 0.050], [0.532, 0.099], [0.667, 0.074], [0.802, 0.064], [0.936, 0.030], [0.979, 0.002]]),
    ("hinoki", 18.8, [[0.000, 0.011], [0.207, 0.011], [0.242, 0.072], [0.411, 0.106], [0.580, 0.097], [0.748, 0.065], [0.917, 0.041], [0.970, 0.002]]),
    ("broad", 10.8, [[0.000, 0.016], [0.275, 0.016], [0.308, 0.093], [0.465, 0.314], [0.623, 0.319], [0.780, 0.246], [0.938, 0.056], [0.987, 0.002]]),
    ("konara", 11.0, [[0.000, 0.016], [0.326, 0.016], [0.355, 0.051], [0.492, 0.249], [0.628, 0.258], [0.765, 0.222], [0.902, 0.050], [0.945, 0.002]]),
    ("maple", 9.4, [[0.000, 0.018], [0.287, 0.018], [0.317, 0.076], [0.453, 0.391], [0.588, 0.463], [0.724, 0.410], [0.860, 0.072], [0.903, 0.002]]),
    ("shii", 10.8, [[0.000, 0.017], [0.164, 0.017], [0.200, 0.103], [0.370, 0.404], [0.539, 0.351], [0.709, 0.303], [0.879, 0.101], [0.932, 0.002]]),
    ("pine", 10.6, [[0.000, 0.013], [0.482, 0.013], [0.506, 0.072], [0.613, 0.195], [0.720, 0.221], [0.826, 0.168], [0.933, 0.060], [0.966, 0.002]]),
    ("bamboo", 10.4, [[0.000, 0.059], [0.037, 0.059], [0.073, 0.055], [0.241, 0.051], [0.410, 0.194], [0.579, 0.225], [0.748, 0.161], [0.801, 0.002]]),
    ("bush", 2.2, [[0.000, 0.004], [0.105, 0.004], [0.133, 0.201], [0.259, 0.297], [0.386, 0.415], [0.512, 0.201], [0.638, 0.059], [0.678, 0.002]]),
];
const SIDES: u32 = 6;

/// 影だけを落とす立体をためる。
#[derive(Default)]
struct Hulls {
    pos: Vec<[f32; 3]>,
    idx: Vec<u32>,
}
impl Hulls {
    fn add(&mut self, look: u8, t: Transform) {
        let Some((_, tall, rings)) = HULL.iter().find(|h| h.0 == LOOKS[look as usize].trim_end_matches('2')) else { return };
        let base = self.pos.len() as u32;
        for [y, r] in rings {
            for k in 0..SIDES {
                let a = Vec2::from_angle(k as f32 / SIDES as f32 * std::f32::consts::TAU) * *r;
                self.pos.push(t.transform_point(Vec3::new(a.x, *y, a.y) * *tall).to_array());
            }
        }
        for (j, k) in (0..rings.len() as u32 - 1).flat_map(|j| (0..SIDES).map(move |k| (j, k))) {
            let q = |j: u32, k: u32| base + j * SIDES + k % SIDES;
            self.idx.extend([q(j, k), q(j + 1, k + 1), q(j, k + 1), q(j, k), q(j + 1, k), q(j + 1, k + 1)]);
        }
    }
    fn mesh(self) -> Mesh {
        let up = vec![[0.0, 1.0, 0.0]; self.pos.len()];
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, up)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// 遠くの木。1本を1枚の板で持つ。板の向きと、16方向のどの絵を貼るかは、foliage.wesl が目の位置から決める。
#[derive(Default)]
struct Stand {
    m: Merge,
    lo: Vec3,
    hi: Vec3,
}
impl Stand {
    /// `wide` は横だけに掛ける倍率。
    fn add(&mut self, look: u8, at: Vec3, yaw: f32, scale: f32, wide: f32) {
        let (layer, h, w) = VIEWS[look as usize];
        let (h, w) = (h * scale, w * scale * wide);
        let b = self.m.pos.len() as u32;
        if b == 0 {
            (self.lo, self.hi) = (at, at);
        }
        self.lo = self.lo.min(at - Vec3::new(w, 2.0, w));
        self.hi = self.hi.max(at + Vec3::new(w, h + 2.0, w));
        for uv in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            self.m.pos.push(at.to_array());
            self.m.nor.push([0.0, 1.0, 0.0]);
            self.m.uv.push(uv);
            self.m.uv1.push([layer as f32, 0.0]);
            self.m.col.push([w, h, yaw, 0.0]);
        }
        self.m.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    fn is_empty(&self) -> bool {
        self.m.idx.is_empty()
    }
    /// 点は木の根元に集まっているので、見える範囲は自分で決める。
    fn bundle(self, mat: &Handle<LeafMat>, meshes: &mut Assets<Mesh>) -> impl Bundle {
        let aabb = bevy::camera::primitives::Aabb::from_min_max(self.lo, self.hi);
        (Mesh3d(meshes.add(self.m.mesh())), MeshMaterial3d(mat.clone()), Transform::default(), NotShadowCaster, aabb, bevy::camera::visibility::NoAutoAabb)
    }
}

pub fn rnd(a: i32, b: i32, c: i32) -> f32 {
    (hash3(a, b, c, 77) & 0xFFFF) as f32 / 65536.0
}

/// UV1 の詰め方：x = 絵の番号（28〜31 は幹）+ 下草の種類×32、y = 株の根元（1/64m 単位）
fn trunk_code(u: &mut [f32; 2]) {
    u[1] = 0.0;
}

/// 木の見た目。並びは [`look`] の番号と同じ。
const LOOKS: [&str; 12] = ["cedar", "cedar_tall", "broad", "bush", "cedar_old", "hinoki", "konara", "maple", "pine", "bamboo", "bush2", "shii"];

/// 遠くの木の絵：`textures::FOLIAGE` の番号、枠の高さと幅（m）。並びは [`LOOKS`]、値は `tools/blender/trees.py` の TREES と同じ。
const VIEWS: [(u8, f32, f32); LOOKS.len()] = [
    (5, 18.6, 8.4), (6, 24.6, 9.0), (7, 10.8, 10.4), (22, 2.2, 3.0), (15, 18.6, 8.0), (16, 18.8, 8.6), (17, 11.0, 8.8), (18, 9.4, 12.0), (19, 10.6, 9.0), (20, 10.4, 9.8), (22, 2.2, 3.0), (21, 10.8, 11.4),
];

/// 木の種類（計算と共通の4つ）と場所から、見た目を選ぶ。林ごとにまとまり、混じり方も変わる。
pub fn look(kind: u8, p: Vec3, seed: u32) -> u8 {
    let g = |v: f32| (v * 256.0) as i64 * sim_core::METER_G as i64 / 256;
    let patch = |size: i64, k: u32| fbm(g(p.x), g(p.z), size * sim_core::METER_G as i64, 2, seed ^ k) as f32 / 65536.0;
    let r = rnd((p.x * 8.0) as i32, (p.z * 8.0) as i32, 41);
    match kind {
        tree::CEDAR if patch(75, 0x91) > 0.12 => 5,
        tree::CEDAR => if r < 0.34 { 4 } else { 0 },
        tree::CEDAR_TALL => 1,
        tree::BUSH => if r < 0.5 { 3 } else { 10 },
        // 竹は里の近くの低いところに、赤松は尾根に多い
        _ if p.y < 66.0 && patch(45, 0x92) > 0.09 => 9,
        _ if patch(50, 0x93) + (p.y - 85.0) * 0.006 > 0.22 => if r < 0.6 { 8 } else { 6 },
        // 常緑のシイやカシの多い林と、コナラなどの多い林がある
        _ if patch(55, 0x94) > 0.0 => if r < 0.62 { 11 } else if r < 0.8 { 2 } else { 6 },
        _ => if r < 0.3 { 2 } else if r < 0.6 { 6 } else if r < 0.78 { 7 } else { 11 },
    }
}

/// 草の段ごとの、元の区画の大きさ（4m の何倍か）と、敷く範囲（m）。株が現れて消える距離は `foliage.wesl` の `reach` と合わせる。
const RINGS: [(i32, f32, f32); 4] = [(1, 0.0, 14.0), (1, 8.8, 34.0), (2, 21.0, 78.0), (4, 48.0, 215.0)];
/// 事前ベイクした草・稲を1メッシュにまとめるチャンクの大きさ（4m区画の数：8m, 8m, 16m, 32m）。
/// エンティティ数・ドローコール数を大幅に抑えつつ、フラスタムカリング粒度と再ベイク負荷のバランスを取る。
const CHUNK_TILES: [i32; 4] = [2, 2, 4, 8];
/// 見え始める距離より、どれだけ手前から焼いておくか（m）
const AHEAD: [f32; 4] = [3.0, 3.5, 5.0, 8.0];

/// 上から見るとき（地面から 45m より上）に、いちばん遠い段を敷く範囲（m）。地上では、遠くの草は寝て見えるので要らない
const HIGH: f32 = 332.0;

/// 葉を `every` 本に1本だけ残し、`wide` 倍に太らせた軽い株。遠くの草に使う。
fn thin(m: &Mesh, every: usize, wide: f32) -> Mesh {
    let (p, n, u, l, c) = (floats3(m, Mesh::ATTRIBUTE_POSITION), floats3(m, Mesh::ATTRIBUTE_NORMAL), floats2(m, Mesh::ATTRIBUTE_UV_0), floats2(m, Mesh::ATTRIBUTE_UV_1), colors(m));
    let i: Vec<usize> = m.indices().expect("番号").iter().collect();
    let mut out = Merge::default();
    let mut blade = 0;
    for quad in i.chunks(6) {
        let mut id = quad.to_vec();
        id.sort_unstable();
        id.dedup();
        // 根元（絵の下端）から始まる板で、新しい葉に移る
        blade += id.iter().any(|k| u[*k][1] > 0.999) as usize;
        if !blade.is_multiple_of(every) {
            continue;
        }
        let base = out.pos.len() as u32;
        for k in &id {
            // 同じ高さの向かい側の点から、外へ広げる
            let twin = id.iter().find(|o| **o != *k && (u[**o][1] - u[*k][1]).abs() < 1e-4).unwrap_or(k);
            let (a, b) = (Vec3::from(p[*k]), Vec3::from(p[*twin]));
            out.pos.push(((a + b) / 2.0 + (a - b) / 2.0 * wide).to_array());
            out.nor.push(n[*k]);
            out.uv.push(u[*k]);
            out.uv1.push(l[*k]);
            out.col.push(c[*k]);
        }
        out.idx.extend(quad.iter().map(|k| base + id.binary_search(k).unwrap_or(0) as u32));
    }
    out.mesh()
}

/// 敷物に生える草の種類。4つ並ぶ値は、近い段から順の値。
struct Plant {
    /// `foliage.wesl` の `place` が見分ける番号
    class: u32,
    /// 4m 四方あたりの株の数。遠い段の株は、近い段の株の一部で、同じ所に同じ高さで立つ
    n: [usize; 4],
    /// 葉を何本に1本残すか、残した葉を何倍に太らせるか、株を横へ何倍に広げるか
    every: [usize; 4],
    wide: [f32; 4],
    spread: [f32; 4],
    /// いちばん遠い段で葉の代わりに立てる、目を向いた1枚の絵：`textures::FOLIAGE` の番号、枠の高さと幅（m）。`tools/blender/trees.py` の CARDS と同じ
    card: Option<(u32, f32, f32)>,
}
/// 草の敷物は、種類（[`Plant::class`]）ごとに分ける。生えない草は `foliage.wesl` が1点につぶすので、送るだけ無駄になる
const GROUPS: [u32; 6] = [1, 2, 3, 5, 6, 7];
/// 草地に出る野の花（林床の花とは、出やすさが違う）と、岩や吹き付けの割れ目の印。ほかのビットは [`GROUPS`] の番号
const MEADOW_HERB: u8 = 1 << 6;
const CRACK: u8 = 1 << 7;

/// マス（`ground.rs` の `cell_bytes`）に生えうる草の印。`foliage.wesl` の `place` と合わせる
pub fn sprouts([kind, _, packed, fresh]: [u8; 4]) -> u8 {
    // 新しい土と踏み固めた土には生えない。吹き付けた面（9）は別
    if kind != 9 && packed.max(fresh) > 127 {
        return 0;
    }
    match kind {
        0 => 0b11_0110,
        1 => 0b00_1001 | MEADOW_HERB,
        8 | 9 => CRACK,
        _ => 0,
    }
}
/// 生えうる草の印と、むらの模様（[`patchy`]）から、送る組を決める。
pub fn grown(cells: u8, may: u8) -> u8 {
    let k = cells & may | cells & 1;
    // 割れ目の草の出方は別の決まりなので、いつも送る
    (k & 0x3F) | if k & MEADOW_HERB != 0 { 1 << 4 } else { 0 } | if cells & CRACK != 0 { 0b11_0001 } else { 0 }
}

/// `common.wesl` の `fbm2` がとりうる範囲。乱数は、計算の誤差で 0 と 1 の境をまたぐことがあるので、境に近い値は両方とみなす。
fn fbm2_range(p: Vec2) -> [f32; 2] {
    let noise = |p: Vec2| {
        let (i, f) = (p.floor(), p - p.floor());
        let u = f * f * (3.0 - 2.0 * f);
        let (a, b) = ((i * 0.1031).fract_gl(), ((i + 1.0) * 0.1031).fract_gl());
        let h = |x: f32, y: f32| {
            let d = x * (2.0 * y + x) + 33.33 * (2.0 * x + y);
            let h = ((x + y + 2.0 * d) * (x + d)).fract();
            if (0.05..0.95).contains(&h) { [h, h] } else { [0.0, 1.0] }
        };
        let c = [h(a.x, a.y), h(b.x, a.y), h(a.x, b.y), h(b.x, b.y)];
        [0, 1].map(|k| {
            let (lo, hi) = (c[0][k] + (c[1][k] - c[0][k]) * u.x, c[2][k] + (c[3][k] - c[2][k]) * u.x);
            lo + (hi - lo) * u.y
        })
    };
    let (a, b, c) = (noise(p), noise(p * 2.03 + 17.1), noise(p * 4.11 + 5.3));
    [a[0] * 0.53 + b[0] * 0.27 + c[0] * 0.2 - 0.03, a[1] * 0.53 + b[1] * 0.27 + c[1] * 0.2 + 0.03]
}

/// 4m 四方の区画（x, z）で、むらの模様に合って生えうる草の印。どの段の株も、いちばん近い段の株の一部なので、そこだけ見る。
/// 値は `foliage.wesl` の `place` の条件に、株ごとの乱数の分だけ余裕を持たせたもの
pub fn patchy(x: usize, z: usize) -> u8 {
    let at = Vec2::new(x as f32, z as f32) * 4.0;
    let mut m = 1;
    for (k, plant) in PLANTS.iter().enumerate() {
        for root in (0..plant.n[0]).map(|i| at + sprout(k, i)) {
            m |= match plant.class {
                2 if fbm2_range(root * 0.11)[1] > 0.375 => 1 << 1,
                3 if fbm2_range(root * 0.11)[0] < 0.57 => 1 << 2,
                5 if fbm2_range(root * 0.075 + 40.0)[1] > 0.53 => 1 << 3,
                6 => match fbm2_range(root * 0.21 + 80.0)[1] {
                    v if v > 0.615 => 1 << 4 | MEADOW_HERB,
                    v if v > 0.5 => 1 << 4,
                    _ => 0,
                },
                7 => 1 << 5,
                _ => 0,
            };
        }
    }
    m
}

/// 並びは `prepare` で読む形と同じ：短い草、長い草、シダ、笹、すすき、野の花、若木
const PLANTS: [Plant; 7] = [
    Plant { class: 1, n: [100, 48, 24, 16], every: [1, 2, 4, 8], wide: [1.0, 1.35, 2.2, 3.8], spread: [1.0, 1.2, 1.5, 1.0], card: Some((23, 0.8, 2.4)) },
    Plant { class: 1, n: [9, 9, 5, 0], every: [1, 2, 4, 6], wide: [1.0, 1.35, 2.2, 3.4], spread: [1.0, 1.0, 1.2, 1.6], card: None },
    Plant { class: 2, n: [22, 14, 7, 0], every: [1, 1, 3, 6], wide: [1.0, 1.0, 1.7, 2.4], spread: [1.0, 1.05, 1.3, 1.0], card: None },
    Plant { class: 3, n: [34, 18, 10, 4], every: [1, 1, 3, 6], wide: [1.0, 1.0, 1.8, 2.8], spread: [1.0, 1.15, 1.35, 1.8], card: None },
    // 穂が白く目立つので、太らせすぎない
    Plant { class: 5, n: [15, 15, 15, 15], every: [1, 1, 2, 3], wide: [1.0, 1.0, 1.35, 1.8], spread: [1.0; 4], card: Some((24, 2.0, 2.6)) },
    Plant { class: 6, n: [48, 26, 8, 0], every: [1, 1, 2, 4], wide: [1.0, 1.0, 1.5, 2.0], spread: [1.0, 1.2, 1.4, 1.0], card: None },
    Plant { class: 7, n: [9, 9, 6, 0], every: [1, 1, 2, 4], wide: [1.0, 1.0, 1.4, 2.0], spread: [1.0; 4], card: None },
];

/// 4m 四方の中の、`i` 番目の株の根元（m）。先頭から何本取っても、かたよらずに散らばる並び（R2列）。
/// 1/16m 刻みにそろえ、どの段でも根元の位置が完全に同じ値になるようにする。
fn sprout(kind: usize, i: usize) -> Vec2 {
    let s = |c: i32| rnd(kind as i32, 9, c) as f64;
    let at = |k: f64, c: i32| ((s(c) + k * (i + 1) as f64).fract() * 64.0).floor() as f32 / 16.0;
    Vec2::new(at(0.754_877_666_246_692_8, 1), at(0.569_840_290_998_053_3, 2))
}

#[inline]
fn fract_gl(v: f32) -> f32 {
    v - v.floor()
}
#[inline]
fn wgsl_smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
#[inline]
fn wgsl_hash21(p: Vec2) -> f32 {
    let mut q = Vec3::new(p.x, p.y, p.x) * 0.1031;
    q = Vec3::new(fract_gl(q.x), fract_gl(q.y), fract_gl(q.z));
    let d = q.dot(Vec3::new(q.y, q.z, q.x) + Vec3::splat(33.33));
    q += Vec3::splat(d);
    fract_gl((q.x + q.y) * q.z)
}
#[inline]
fn wgsl_vnoise2(p: Vec2) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let a = Vec2::new(fract_gl(i.x * 0.1031), fract_gl(i.y * 0.1031));
    let b = Vec2::new(fract_gl((i.x + 1.0) * 0.1031), fract_gl((i.y + 1.0) * 0.1031));
    let h = |x: f32, y: f32| {
        let d = x * (2.0 * y + x) + 33.33 * (2.0 * x + y);
        fract_gl((x + y + 2.0 * d) * (x + d))
    };
    let (h00, h10, h01, h11) = (h(a.x, a.y), h(b.x, a.y), h(a.x, b.y), h(b.x, b.y));
    let gx = h00 + (h10 - h00) * u.x;
    let gy = h01 + (h11 - h01) * u.x;
    gx + (gy - gx) * u.y
}
#[inline]
fn wgsl_fbm2(p: Vec2) -> f32 {
    wgsl_vnoise2(p) * 0.53 + wgsl_vnoise2(p * 2.03 + Vec2::splat(17.1)) * 0.27 + wgsl_vnoise2(p * 4.11 + Vec2::splat(5.3)) * 0.2
}

/// 1株の番号や濃さを、`foliage.wesl` の `place` が読む形に詰める。24bit までなら f32 で誤差なく持てる。
fn tag(ring: usize, last: bool, fade: f32, dry: f32) -> u32 {
    let q = |v: f32, m: f32| (v.clamp(0.0, 1.0) * m).round() as u32;
    let dry = q(dry, 127.0);
    (dry >> 4) << 5 | (ring as u32) << 8 | (last as u32) << 10 | 2048 | q(fade, 255.0) << 12 | (dry & 15) << 20
}

/// 草は何百万もの点になるので、GPU に置く大きさを半分に詰める（1点 56 → 32 バイト）。
/// いちばん遠い段は、板の大きさが色の所に入っていて 0〜1 に収まらないので、番号だけを詰める。
fn squeeze(mut m: Mesh, ring: usize) -> Mesh {
    m.compress_indices();
    if ring < 3 {
        // 位置は詰めない。Bevy 0.20.1 では、描く側へ渡すときに範囲が消えて（Mesh::take_gpu_data）、1点につぶれる
        let ok = m.compress_normals().and_then(|m| m.compress_uv0()).and_then(|m| m.quantize_colors(bevy::mesh::AttributeQuantization::Unorm8));
        ok.expect("草の点を詰める");
    }
    m
}

/// 1チャンク（段 `ring`、チャンク座標 `cx, cz`、1辺 `CHUNK_TILES[ring] * 4m`）のすべての草と稲から、
/// 実際に生える株だけを事前ベイクして1メッシュにまとめる。
/// `foliage.wesl::place()` と完全同一の式で評価し、生えない株・溝に落ちる葉・生えない穂・畔の稲を1頂点もGPUへ送らない。
#[allow(clippy::too_many_arguments)]
fn bake_carpet_chunk(
    ring: usize,
    cx: i32,
    cz: i32,
    tpl: &[PlantData; PLANTS.len()],
    rice_tpl: &PlantData,
    patches: &crate::ground::Patches,
    growth: &crate::ground::Growth,
    paddy: &BTreeMap<(i32, i32), bool>,
) -> Option<(Mesh, bevy::camera::primitives::Aabb)> {
    let ct = CHUNK_TILES[ring];
    let side = ct as f32 * 4.0;
    let ox = (cx * ct) as f32 * 4.0;
    let oz = (cz * ct) as f32 * 4.0;
    // 1株の全頂点で同一の根元座標を uv1.y (24bit: Y8|X8|Z8) に詰める（標高は 0..=510m を 2m 刻みで表現する前提）
    let pack_base = |base: Vec3| -> f32 {
        let bx = (((base.x - ox) / side) * 255.0).clamp(0.0, 255.0).round() as u32;
        let bz = (((base.z - oz) / side) * 255.0).clamp(0.0, 255.0).round() as u32;
        let by = (base.y * 0.5).clamp(0.0, 255.0).round() as u32;
        ((by << 16) | (bx << 8) | bz) as f32
    };
    let dim = patches.dim();
    let max4 = dim / 16;
    let mut out = Merge::default();
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    let mut expand = |p: Vec3| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    let group_of = |class: u32| GROUPS.iter().position(|&c| c == class).unwrap();

    // 1. 下草（6種類）
    for sub_z in 0..ct {
        for sub_x in 0..ct {
            let (gx, gz) = (cx * ct + sub_x, cz * ct + sub_z);
            if gx < 0 || gz < 0 || gx >= max4 || gz >= max4 {
                continue;
            }
            if paddy.get(&(gx, gz)) == Some(&true) {
                continue;
            }
            let grows = growth.get(gx as usize, gz as usize);
            if grows == 0 {
                continue;
            }
            for (k, plant) in PLANTS.iter().enumerate() {
                if plant.n[ring] == 0 {
                    continue;
                }
                let g_idx = group_of(plant.class);
                if (grows >> g_idx) & 1 == 0 {
                    continue;
                }
                let kind = plant.class;
                let pdata = &tpl[k];
                let is_card = ring == 3 && plant.card.is_some();
                if !is_card && pdata.idx.is_empty() {
                    continue;
                }
                for i in 0..plant.n[ring] {
                    let root = Vec2::new(gx as f32 * 4.0, gz as f32 * 4.0) + sprout(k, i);
                    let c = (root * 4.0 + Vec2::splat(0.5)).floor().as_ivec2();
                    if c.x < 1 || c.y < 1 || c.x >= dim - 1 || c.y >= dim - 1 {
                        continue;
                    }
                    let cell = patches.cell_at(c);
                    let wall = cell[0] == 8 || cell[0] == 9;
                    let here = (wall && (kind == 1 || kind == 6 || kind == 7))
                        || (cell[0] == 1 && (kind == 1 || kind == 5 || kind == 6))
                        || (cell[0] == 0 && (kind == 2 || kind == 3 || kind == 6 || kind == 7))
                        || (cell[0] == 5 && kind == 4);
                    if !here {
                        continue;
                    }
                    let r = wgsl_hash21(root * 3.1);
                    let big_n = wgsl_fbm2(root * 0.11);
                    let mut grow = match kind {
                        1 if cell[0] == 1 => (0.55 + 0.60 * big_n) * (0.75 + 0.45 * r),
                        2 if cell[0] == 0 => wgsl_smoothstep(0.50, 0.58, big_n + (r - 0.5) * 0.25) * (0.75 + 0.45 * r),
                        3 if cell[0] == 0 => wgsl_smoothstep(0.47, 0.41, big_n + (r - 0.5) * 0.2) * (0.7 + 0.55 * r),
                        4 if cell[0] == 5 => 0.9 + 0.2 * r,
                        5 if cell[0] == 1 => {
                            let s = if wgsl_fbm2(root * 0.075 + Vec2::splat(40.0)) + (r - 0.5) * 0.2 >= 0.63 { 1.0 } else { 0.0 };
                            s * (0.75 + 0.45 * fract_gl(r * 7.0))
                        }
                        6 if cell[0] <= 1 => {
                            let th = if cell[0] == 1 { 0.735 } else { 0.62 };
                            let s = if wgsl_fbm2(root * 0.21 + Vec2::splat(80.0)) + (r - 0.5) * 0.24 >= th { 1.0 } else { 0.0 };
                            s * (0.7 + 0.55 * fract_gl(r * 7.0))
                        }
                        7 if cell[0] == 0 => {
                            let s = if r <= 0.42 { 1.0 } else { 0.0 };
                            s * (0.6 + 0.9 * (r * 2.0))
                        }
                        _ => 0.0,
                    };
                    if wall && (kind == 1 || kind == 6 || kind == 7) {
                        let rise = (patches.height_at(c + IVec2::X) - patches.height_at(c - IVec2::X))
                            .abs()
                            .max((patches.height_at(c + IVec2::Y) - patches.height_at(c - IVec2::Y)).abs());
                        let need = (if cell[0] == 9 { 0.7 } else { 0.6 }) + if kind != 1 { 0.05 } else { 0.0 };
                        if rise < 2.3 {
                            let s = if wgsl_fbm2(root * 0.55 + Vec2::splat(70.0)) * 0.75 + fract_gl(r * 11.0) * 0.36 >= need { 1.0 } else { 0.0 };
                            grow = s * (0.55 + 0.70 * fract_gl(r * 5.0));
                        }
                    }
                    if cell[0] != 9 {
                        grow *= 1.0 - wgsl_smoothstep(0.25, 0.5, cell[2].max(cell[3]) as f32 / 255.0);
                    }
                    if grow <= 0.0 {
                        continue;
                    }
                    let base_y = patches.height_lerp(root);
                    let base = Vec3::new(root.x, base_y, root.y);
                    let tint = (big_n + (r - 0.5) * 0.5).clamp(0.0, 1.0);
                    let dry = if kind == 1 {
                        wgsl_smoothstep(0.62, 1.05, wgsl_hash21(root * 7.7) * 0.75 + wgsl_fbm2(root * 0.3 + Vec2::splat(5.0)) * 0.5)
                    } else {
                        0.0
                    };
                    let r_fade = wgsl_hash21(root * 5.3);
                    let last = i >= plant.n.get(ring + 1).copied().unwrap_or(0);
                    let u = |cc: i32| rnd(k as i32, i as i32, cc);
                    let (yaw, tall) = (u(5) * std::f32::consts::TAU, 0.85 + 0.3 * u(6));
                    let wide = tall * plant.spread[ring];
                    let flags = tag(ring, last, r_fade, dry);

                    if let (3, Some((layer, ch, cw))) = (ring, plant.card) {
                        let mut card_root = base;
                        let mut size = Vec2::new(cw * wide, ch * tall) * grow;
                        if layer == 23 {
                            let w = root;
                            let rr = Vec3::new(wgsl_hash21(w * 5.7), wgsl_hash21(w * 9.1 + Vec2::splat(3.0)), wgsl_hash21(w * 2.3 + Vec2::splat(8.0)));
                            let thick = wgsl_smoothstep(0.32, 0.66, wgsl_fbm2(w * 0.09 + Vec2::splat(60.0)));
                            if rr.z > 0.3 + 0.7 * thick {
                                continue;
                            }
                            let sx = 0.45 + 0.80 * rr.x * rr.x;
                            size *= Vec2::new(sx, sx * (0.7 + 0.8 * thick));
                            let at = w + (Vec2::new(rr.x, rr.y) - Vec2::splat(0.5)) * 3.2;
                            let cc = (at * 4.0 + Vec2::splat(0.5)).floor().as_ivec2();
                            let c2 = patches.cell_at(cc);
                            if c2[0] != 1 || c2[2].max(c2[3]) > 90 {
                                continue;
                            }
                            card_root = Vec3::new(at.x, patches.height_lerp(at), at.y);
                        }
                        if size.x <= 0.0 || size.y <= 0.0 {
                            continue;
                        }
                        let lp = Vec3::new(card_root.x - ox, card_root.y, card_root.z - oz);
                        let rad = size.x.max(size.y);
                        expand(lp - Vec3::new(rad, 0.2, rad));
                        expand(lp + Vec3::new(rad, size.y + 0.2, rad));
                        let b = out.pos.len() as u32;
                        let b_code = (layer + flags) as f32;
                        for uv in [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
                            out.pos.push(lp.to_array());
                            out.nor.push([0.0, 1.0, 0.0]);
                            out.uv.push(uv);
                            out.uv1.push([b_code, 0.0]);
                            out.col.push([size.x, size.y, yaw, tint]);
                        }
                        out.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
                        continue;
                    }

                    // 通常3D草メッシュ：生える頂点だけワールド配置を焼く
                    let skip_plume = kind == 5 && fract_gl(r * 23.0) > 0.16;
                    let rot = Quat::from_rotation_y(yaw);
                    let sc = Vec3::new(wide, tall, wide) * grow;
                    let nv = pdata.pos.len();
                    let mut v_pos = Vec::with_capacity(nv);
                    let mut v_ok = Vec::with_capacity(nv);
                    for vi in 0..nv {
                        let p0 = Vec3::from(pdata.pos[vi]);
                        let mut wp = base + rot * (p0 * sc);
                        let dip = patches.height_lerp(Vec2::new(wp.x, wp.z)) - base_y;
                        let ok = dip >= -0.4 && !(skip_plume && pdata.uv[vi][0] > 0.49);
                        wp.y += dip * (1.0 - p0.y * tall * 2.0).clamp(0.0, 1.0);
                        v_pos.push(Vec3::new(wp.x - ox, wp.y, wp.z - oz));
                        v_ok.push(ok);
                    }
                    let base_pack = pack_base(base);
                    let mut remap = vec![u32::MAX; nv];
                    for &[a, b, c_i] in pdata.idx.as_chunks::<3>().0 {
                        let (a, b, c_i) = (a as usize, b as usize, c_i as usize);
                        if !(v_ok[a] && v_ok[b] && v_ok[c_i]) {
                            continue;
                        }
                        for &vi in &[a, b, c_i] {
                            let id = if remap[vi] == u32::MAX {
                                let id = out.pos.len() as u32;
                                remap[vi] = id;
                                let lp = v_pos[vi];
                                expand(lp);
                                out.pos.push(lp.to_array());
                                out.nor.push((rot * Vec3::from(pdata.nor[vi])).to_array());
                                out.uv.push(pdata.uv[vi]);
                                let layer = (pdata.uv1[vi][0].round() as u32) & 31;
                                out.uv1.push([(layer + flags) as f32, base_pack]);
                                let mut c = pdata.col[vi];
                                c[3] = tint;
                                out.col.push(c);
                                id
                            } else {
                                remap[vi]
                            };
                            out.idx.push(id);
                        }
                    }
                }
            }
        }
    }

    // 2. 稲（田んぼの泥 cell[0] == 5 に立つ株だけ事前ベイク）
    let big = RINGS[ring].0;
    let sub_tiles = ct / big;
    let (rows, along) = (13 * big, [26, 15, 13, 11][ring]);
    let big_f = big as f32;
    let wide_r = 13.0 * big_f / along as f32 * 2.0;
    for tz in 0..sub_tiles {
        for tx in 0..sub_tiles {
            let (bx, bz) = (cx * ct + tx * big, cz * ct + tz * big);
            let mut wet = false;
            for j in 0..big {
                for i in 0..big {
                    if paddy.contains_key(&(bx + i, bz + j)) {
                        wet = true;
                        break;
                    }
                }
                if wet { break; }
            }
            if !wet {
                continue;
            }
            let tile_ox = bx as f32 * 4.0;
            let tile_oz = bz as f32 * 4.0;
            for rx in 0..rows {
                for rz in 0..along {
                    let u = |cc: i32| rnd(rx * 7 + 6, rz * 13 + cc, ring as i32);
                    let r_in = Vec2::new(
                        (rx as f32 + 0.5) * 4.0 / rows as f32 + (u(1) - 0.5) * 0.03 / big_f,
                        (rz as f32 + 0.5 + (u(2) - 0.5) * 0.3) * 4.0 / along as f32,
                    );
                    let q = (r_in * 64.0).floor();
                    let root = Vec2::new(tile_ox + (q.x / 64.0) * big_f, tile_oz + (q.y / 64.0) * big_f);
                    let c = (root * 4.0 + Vec2::splat(0.5)).floor().as_ivec2();
                    if c.x < 1 || c.y < 1 || c.x >= dim - 1 || c.y >= dim - 1 {
                        continue;
                    }
                    let cell = patches.cell_at(c);
                    if cell[0] != 5 {
                        continue;
                    }
                    let r = wgsl_hash21(root * 3.1);
                    let big_n = wgsl_fbm2(root * 0.11);
                    let grow = (0.9 + 0.2 * r) * (1.0 - wgsl_smoothstep(0.25, 0.5, cell[2].max(cell[3]) as f32 / 255.0));
                    if grow <= 0.0 {
                        continue;
                    }
                    let base_y = patches.height_lerp(root);
                    let base = Vec3::new(root.x, base_y, root.y);
                    let tint = (big_n + (r - 0.5) * 0.5).clamp(0.0, 1.0);
                    let r_fade = wgsl_hash21(root * 5.3);
                    let rice_flags = tag(ring, false, r_fade, 0.0);
                    let rot = Quat::from_rotation_y(u(3) * std::f32::consts::TAU);
                    let tall = 0.72 * (0.88 + 0.24 * u(4));
                    let sx = 0.42;
                    let sz = 0.5 * wide_r.max(1.0);
                    let off_base = Vec3::new(tile_ox + r_in.x * big_f - root.x, 0.0, tile_oz + r_in.y * big_f - root.y);
                    let nv = rice_tpl.pos.len();
                    let mut v_pos = Vec::with_capacity(nv);
                    let mut v_ok = Vec::with_capacity(nv);
                    for vi in 0..nv {
                        let p0 = rot * Vec3::from(rice_tpl.pos[vi]);
                        let local = Vec3::new(off_base.x + p0.x * sx, p0.y * tall, off_base.z + p0.z * sz);
                        let mut wp = base + local * grow;
                        let dip = patches.height_lerp(Vec2::new(wp.x, wp.z)) - base_y;
                        wp.y += dip * (1.0 - local.y * 2.0).clamp(0.0, 1.0);
                        v_pos.push(Vec3::new(wp.x - ox, wp.y, wp.z - oz));
                        v_ok.push(dip >= -0.4);
                    }
                    let base_pack = pack_base(base);
                    let mut remap = vec![u32::MAX; nv];
                    for &[a, b, c_i] in rice_tpl.idx.as_chunks::<3>().0 {
                        let (a, b, c_i) = (a as usize, b as usize, c_i as usize);
                        if !(v_ok[a] && v_ok[b] && v_ok[c_i]) {
                            continue;
                        }
                        for &vi in &[a, b, c_i] {
                            let id = if remap[vi] == u32::MAX {
                                let id = out.pos.len() as u32;
                                remap[vi] = id;
                                let lp = v_pos[vi];
                                expand(lp);
                                out.pos.push(lp.to_array());
                                out.nor.push((rot * Vec3::from(rice_tpl.nor[vi])).to_array());
                                out.uv.push(rice_tpl.uv[vi]);
                                let layer = (rice_tpl.uv1[vi][0].round() as u32) & 31;
                                out.uv1.push([(layer + rice_flags) as f32, base_pack]);
                                let mut c = rice_tpl.col[vi];
                                c[3] = tint;
                                out.col.push(c);
                                id
                            } else {
                                remap[vi]
                            };
                            out.idx.push(id);
                        }
                    }
                }
            }
        }
    }

    if out.idx.is_empty() {
        return None;
    }
    let aabb = bevy::camera::primitives::Aabb::from_min_max(lo - Vec3::splat(0.35), hi + Vec3::splat(0.35));
    Some((squeeze(out.mesh(), ring), aabb))
}

fn prepare(
    mut commands: Commands,
    file: Res<PlantsFile>,
    gltfs: Res<Assets<Gltf>>,
    gmeshes: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    (mut mats, mut plains): (ResMut<Assets<LeafMat>>, ResMut<Assets<StandardMaterial>>),
    sim: Option<Res<Sim>>,
    ground: Option<Res<GroundMaterials>>,
    tex: Option<ResMut<LeafTextures>>,
) {
    let (Some(g), Some(sim), Some(ground), Some(mut tex)) = (gltfs.get(&file.0), sim, ground, tex) else { return };
    let raw = |name: &str| -> Option<Mesh> {
        let h = g.named_meshes.get(name).unwrap_or_else(|| panic!("植物のモデルに {name} がない"));
        meshes.get(&gmeshes.get(h)?.primitives[0].mesh).cloned()
    };
    let get = |name: &str| -> Option<Mesh> {
        let m = raw(name)?;
        let mut o = Merge::default();
        o.add(&m, Transform::default(), |u, _| trunk_code(u));
        Some(o.mesh())
    };
    /// 木のメッシュを葉（code < 28）と幹・枝（code >= 28）に分ける。幹は不透明＋裏面カリングで描ける。
    fn split_trunk(m: &Mesh) -> (Option<Mesh>, Option<Mesh>) {
        let (p, n, u, l, c) = (floats3(m, Mesh::ATTRIBUTE_POSITION), floats3(m, Mesh::ATTRIBUTE_NORMAL), floats2(m, Mesh::ATTRIBUTE_UV_0), floats2(m, Mesh::ATTRIBUTE_UV_1), colors(m));
        let idx: Vec<usize> = m.indices().expect("番号").iter().collect();
        let (mut leaf, mut trunk) = (Merge::default(), Merge::default());
        let (mut lmap, mut tmap) = (vec![u32::MAX; p.len()], vec![u32::MAX; p.len()]);
        for tri in idx.as_chunks::<3>().0 {
            let is_trunk = l[tri[0]][0] >= 27.5 && l[tri[1]][0] >= 27.5 && l[tri[2]][0] >= 27.5;
            let (dst, map) = if is_trunk { (&mut trunk, &mut tmap) } else { (&mut leaf, &mut lmap) };
            for &vi in tri {
                let id = if map[vi] == u32::MAX {
                    let id = dst.pos.len() as u32;
                    map[vi] = id;
                    dst.pos.push(p[vi]);
                    dst.nor.push(n[vi]);
                    dst.uv.push(u[vi]);
                    dst.uv1.push(l[vi]);
                    dst.col.push(c[vi]);
                    id
                } else {
                    map[vi]
                };
                dst.idx.push(id);
            }
        }
        ((!leaf.idx.is_empty()).then(|| leaf.mesh()), (!trunk.idx.is_empty()).then(|| trunk.mesh()))
    }
    let names = LOOKS.iter().enumerate().map(|(i, n)| (i as u8, *n));
    let mut lod_meshes = BTreeMap::new();
    for (k, n) in names {
        let (Some(a), Some(b)) = (get(&format!("{n}_0")), get(&format!("{n}_1"))) else { return };
        let (la, ta) = split_trunk(&a);
        let (lb, tb) = split_trunk(&b);
        lod_meshes.insert(k, ([la, lb], [ta, tb], b));
    }
    let (Some(gr), Some(gr2), Some(fern), Some(sasa), Some(rice), Some(herb), Some(young), Some(tall)) =
        (raw("grass_0"), raw("grass_1"), raw("fern_0"), raw("sasa_0"), raw("rice_0"), raw("herb_0"), raw("seedling_0"), raw("susuki_0"))
    else {
        return;
    };
    let Some(weeds) = WEEDS.iter().map(|n| raw(n)).collect::<Option<Vec<_>>>() else { return };
    // 根元から放射状に茂る草株。1本ずつの草を寄せて作る
    let bunch = |n: i32, wide: f32, seed: i32| {
        let mut out = Merge::default();
        for k in 0..n {
            let u = |c: i32| rnd(seed + k, c, 61);
            let a = (k as f32 + u(1) * 0.7) / n as f32 * std::f32::consts::TAU;
            let away = Vec3::new(a.cos(), 0.0, a.sin());
            let lean = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y + away * (0.25 + 0.4 * u(2))).normalize());
            let size = 0.75 + 0.5 * u(4);
            out.add(if u(5) < 0.7 { &gr2 } else { &gr }, Transform::from_translation(away * wide * (0.3 + 0.7 * u(3))).with_rotation(lean * Quat::from_rotation_y(u(6) * 6.3)).with_scale(Vec3::new(size, size * 1.15, size)), |_, _| {});
        }
        out.mesh()
    };
    let mut weeds = weeds;
    weeds.push(bunch(7, 0.16, 5));
    // 野に生える長い草も、2株ずつ寄り合う
    let pair = bunch(2, 0.1, 40);
    // 笹は、下のほうにも葉が付く。茎だけが並ぶと、竹馬のように見える
    let mut low = Merge::default();
    low.add(&sasa, Transform::default(), |_, _| {});
    low.add(&thin(&sasa, 2, 1.25), Transform::from_rotation(Quat::from_rotation_y(2.2)).with_scale(Vec3::new(1.05, 0.5, 1.05)), |_, _| {});
    let sasa = low.mesh();
    let base_plants = [&gr, &pair, &fern, &sasa, &tall, &herb, &young];
    let plant_tpls = [0, 1, 2, 3].map(|ring| {
        std::array::from_fn(|k| {
            let p = &PLANTS[k];
            if p.n[ring] == 0 || (ring == 3 && p.card.is_some()) {
                PlantData { pos: vec![], nor: vec![], uv: vec![], uv1: vec![], col: vec![], idx: vec![] }
            } else {
                PlantData::from_mesh(&thin(base_plants[k], p.every[ring], p.wide[ring]))
            }
        })
    });
    let rice_tpls = [0, 1, 2, 3].map(|k| PlantData::from_mesh(&thin(&rice, [2, 3, 4, 6][k], [1.25, 1.9, 2.5, 3.2][k])));
    let mat = mats.add(LeafMat {
        base: StandardMaterial {
            alpha_mode: AlphaMode::Mask(0.5),
            double_sided: false,
            cull_mode: None,
            diffuse_transmission: 0.3,
            perceptual_roughness: 0.7,
            ..default()
        },
        extension: LeafExt {
            wind: Vec4::new(0.8, 0.6, 0.35, RINGS[3].2),
            leaf_a: images.reserve_handle(),
            leaf_b: images.reserve_handle(),
            bark_a: ground.tex_a.clone(),
            bark_b: ground.tex_b.clone(),
        },
    });
    let [a, b] = std::mem::take(&mut tex.0);
    commands.remove_resource::<LeafTextures>();
    let e = mats.get(&mat).unwrap().extension.clone();
    let _ = images.insert(&e.leaf_a, textures::to_image(a, true, true));
    let _ = images.insert(&e.leaf_b, textures::to_image(b, true, false));
    // 幹・枝は完全に不透明な閉じメッシュなので Opaque + 裏面カリングでプリパスとラスタ負荷を半減させる
    let trunk_mat = mats.add(LeafMat {
        base: StandardMaterial {
            alpha_mode: AlphaMode::Opaque,
            double_sided: false,
            cull_mode: Some(Face::Back),
            perceptual_roughness: 0.7,
            ..default()
        },
        extension: e,
    });

    let plain = plains.add(StandardMaterial::default());
    outer_forest(&mut commands, &sim, &mat, &plain, &mut meshes);
    let n = (sim.world.terrain.size as f32 / 4.0 / CHUNK) as i32;
    let mut chunks: Vec<Chunk> = (0..n * n).map(|_| Chunk { dirty: true, ..default() }).collect();
    let g = sim_core::METER_G as f32;
    for (id, s) in sim.feat.trees.iter().enumerate() {
        let Site { x, z, yaw, kind, scale } = *s;
        let (x, z) = (x as f32 / g, z as f32 / g);
        let c = (x / CHUNK) as i32 + (z / CHUNK) as i32 * n;
        // 読み込んだ世界でも、根元はもとの地表にある
        let pos = Vec3::new(x, sim.base_height(x, z), z);
        if let Some(c) = chunks.get_mut(c as usize) {
            c.trees.push(Tree {
                id: id as u32,
                pos,
                yaw: yaw as f32 / 256.0 * std::f32::consts::TAU,
                scale: scale as f32 / 128.0,
                look: look(kind, pos, sim.world.cfg.seed),
                alive: sim.trees.get(id).up,
            });
        }
    }
    let paddy = build_paddy(&sim);
    commands.insert_resource(Forest {
        mat,
        trunk_mat,
        plain,
        chunks,
        n,
        lods: lod_meshes
            .into_iter()
            .map(|(k, (leaves, trunks, shade))| (k, (leaves.map(|m| m.map(|m| meshes.add(m))), trunks.map(|m| m.map(|m| meshes.add(m))), meshes.add(shade))))
            .collect(),
        plant_tpls,
        rice_tpls,
        shown: BTreeMap::new(),
        dirty_queue: BTreeSet::new(),
        wait: BTreeSet::new(),
        dirty_at: (0, 0, 0),
        laid: Vec3::MAX,
        paddy,
        weeds,
        ready: false,
    });
}

/// 遊ぶ範囲の外の森。近づけないので、板の木だけをまとめて並べる。
fn outer_forest(commands: &mut Commands, sim: &Sim, mat: &Handle<LeafMat>, plain: &Handle<StandardMaterial>, meshes: &mut Assets<Mesh>) {
    const AREA: i32 = 128;
    let play = sim.world.terrain.size as f32 / 4.0;
    let land = crate::ground::far_land(sim);
    let h = |x: f32, z: f32| macro_at(&land, x, z) / sim_core::METER as f32;
    let (lo, hi) = (-(FAR as i32) / AREA - 1, (play + FAR) as i32 / AREA + 1);
    let seed = sim.world.cfg.seed;
    for (az, ax) in (lo..=hi).flat_map(|z| (lo..=hi).map(move |x| (z, x))) {
        let mut m = Stand::default();
        let mut hulls = Hulls::default();
        // 影が届くのは、遊ぶ範囲のまわりだけ
        let far = |a: i32| a < -1 || a > (play as i32) / AREA;
        let shade = !far(ax) && !far(az);
        // 遊ぶ範囲からの、区画の距離
        let away = |a: i32| (-a * AREA - AREA).max(a * AREA - play as i32).max(0) as f32;
        let thin = away(ax).max(away(az)) > OUTER - 60.0;
        let k = (AREA as f32 / if thin { 9.2 } else { 5.4 }).floor() as i32;
        let gap = AREA as f32 / k as f32;
        for (j, i) in (0..k).flat_map(|j| (0..k).map(move |i| (j, i))) {
            let (gx, gz) = (ax * k + i, az * k + j);
            let x = (gx as f32 + rnd(gx, gz, 11)) * gap;
            let z = (gz as f32 + rnd(gx, gz, 12)) * gap;
            let d = (-x).max(x - play).max((-z).max(z - play));
            if d < 1.0 || d > FAR {
                continue;
            }
            let y = h(x, z);
            let up = Vec3::new(h(x - 4.0, z) - h(x + 4.0, z), 8.0, h(x, z - 4.0) - h(x, z + 4.0)).normalize().y;
            let flat = ((up - 0.955) / 0.03).clamp(0.0, 1.0) * ((60.0 - y) / 10.0).clamp(0.0, 1.0);
            if rnd(gx, gz, 13) < flat * 0.985 + 0.04 {
                continue;
            }
            let g = |v: f32| (v * 256.0) as i64 * sim_core::METER_G as i64 / 256;
            let wood = stand(g(x), g(z), seed);
            // 雑木林は1本が大きいので、まばらに置いても隙間なく茂る
            if wood < 0 && rnd(gx, gz, 18) < 0.3 {
                continue;
            }
            let kind = if wood < 0 { tree::BROADLEAF } else if rnd(gx, gz, 14) < 0.25 { tree::CEDAR_TALL } else { tree::CEDAR };
            let s = (0.8 + 0.5 * rnd(gx, gz, 15)) * if kind == tree::BROADLEAF { 1.3 } else { 0.95 } * if thin { 1.12 } else { 1.0 };
            let wide = if thin { 1.5 } else { 1.1 };
            let yaw = rnd(gx, gz, 16) * std::f32::consts::TAU;
            let t = Transform::from_xyz(x, y - 0.4, z)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::new(s * wide, s, s * wide));
            let look = look(kind, Vec3::new(x, y, z), seed);
            m.add(look, t.translation, yaw, s, wide);
            if shade {
                hulls.add(look, t);
            }
        }
        // 遊ぶ範囲のすぐ外は、中から林の足もとが見えるので、低い木も茂らせる
        if shade {
            let k = (AREA as f32 / 3.2) as i32;
            for (j, i) in (0..k).flat_map(|j| (0..k).map(move |i| (j, i))) {
                let (gx, gz) = (ax * k + i, az * k + j);
                let (x, z) = ((gx as f32 + rnd(gx, gz, 21)) * AREA as f32 / k as f32, (gz as f32 + rnd(gx, gz, 22)) * AREA as f32 / k as f32);
                let d = (-x).max(x - play).max((-z).max(z - play));
                if !(1.0..60.0).contains(&d) || rnd(gx, gz, 23) > 0.75 - d / 100.0 {
                    continue;
                }
                // 田畑には生えない
                if (h(x - 4.0, z) - h(x + 4.0, z)).hypot(h(x, z - 4.0) - h(x, z + 4.0)) < 0.8 && rnd(gx, gz, 27) < 0.94 {
                    continue;
                }
                let (look, s) = (if rnd(gx, gz, 24) < 0.5 { 3 } else { 10 }, 0.6 + 0.9 * rnd(gx, gz, 25));
                m.add(look, Vec3::new(x, h(x, z) - 0.15, z), rnd(gx, gz, 26) * std::f32::consts::TAU, s, 1.2);
            }
        }
        if m.is_empty() {
            continue;
        }
        commands.spawn(m.bundle(mat, meshes));
        if shade && !hulls.idx.is_empty() {
            commands.spawn((Mesh3d(meshes.add(hulls.mesh())), MeshMaterial3d(plain.clone()), Transform::default(), RenderLayers::layer(SHADOW_LAYER)));
        }
    }
}

/// 田にかかる 4m 四方の表（畔を含まず全部が泥か）を作る。
fn build_paddy(sim: &Sim) -> BTreeMap<(i32, i32), bool> {
    let g = sim_core::METER_G as f32;
    sim.feat
        .paddies
        .iter()
        .flat_map(|p| {
            let (x, z, hx, hz) = (p.at[0] as f32 / g, p.at[1] as f32 / g, p.half[0] as f32 / g, p.half[1] as f32 / g);
            let r = |v: f32| (v / 4.0).floor() as i32;
            let inside = move |i: i32, c: f32, h: f32| i as f32 * 4.0 > c - h + 0.75 && (i + 1) as f32 * 4.0 < c + h - 0.75;
            (r(z - hz)..=r(z + hz)).flat_map(move |j| (r(x - hx)..=r(x + hx)).map(move |i| ((i, j), inside(i, x, hx) && inside(j, z, hz))))
        })
        .fold(BTreeMap::new(), |mut m, (k, v)| {
            *m.entry(k).or_insert(false) |= v;
            m
        })
}

/// 世界が入れ替わったら（読み込み、やり直し）、立ち木と下草・稲の表示を作り直す。
fn reset_trees(mut commands: Commands, sim: Option<Res<Sim>>, forest: Option<ResMut<Forest>>, down: Query<Entity, With<Falling>>, mut epoch: Local<u32>) {
    let (Some(sim), Some(mut f)) = (sim, forest) else { return };
    if *epoch == sim.epoch {
        return;
    }
    *epoch = sim.epoch;
    for e in &down {
        commands.entity(e).despawn();
    }
    for c in &mut f.chunks {
        for e in c.near.drain(..).flat_map(|n| n.1).chain(c.shade.drain(..).map(|s| s.1)) {
            commands.entity(e).despawn();
        }
        for t in &mut c.trees {
            t.alive = sim.trees.get(t.id as usize).up;
        }
        c.dirty = true;
    }
    // 前のワールドの下草・稲チャンクをすべて破棄し、直後の carpet() で全リングを一括並列再ベイクさせる
    for e in f.shown.values().flatten().copied() {
        commands.entity(e).despawn();
    }
    f.shown.clear();
    f.dirty_queue.clear();
    f.wait.clear();
    f.laid = Vec3::MAX;
    f.paddy = build_paddy(&sim);
}

/// 根元の土が大きく動いた木や、重機に押された木を倒す。
fn fell_trees(mut commands: Commands, sim: Option<ResMut<Sim>>, forest: Option<ResMut<Forest>>, at: Query<&Transform>) {
    let (Some(mut sim), Some(mut f)) = (sim, forest) else { return };
    if sim.trees.felled.is_empty() {
        return;
    }
    let n = f.n;
    for (id, dir) in std::mem::take(&mut sim.trees.felled) {
        let p = sim.trees.get(id as usize).at;
        let c = (p.x / CHUNK) as i32 + (p.y / CHUNK) as i32 * n;
        let Some(c) = f.chunks.get_mut(c as usize) else { continue };
        let Some(i) = c.trees.iter().position(|t| t.id == id && t.alive) else { continue };
        c.trees[i].alive = false;
        c.dirty = true;
        if let Some(k) = c.shade.iter().position(|(j, _)| *j == i) {
            commands.entity(c.shade.swap_remove(k).1).despawn();
        }
        if let Some(k) = c.near.iter().position(|(j, _)| *j == i) {
            let (_, es) = c.near.swap_remove(k);
            let axis = Vec3::Y.cross(Vec3::new(dir.x, 0.0, dir.y)).normalize_or(Vec3::Z);
            for e in es {
                let rot = at.get(e).map_or(Quat::IDENTITY, |t| t.rotation);
                commands.entity(e).insert(Falling { t: 0.0, axis, rot }).remove::<NotShadowCaster>();
            }
        }
    }
}

fn falling(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Transform, &mut Falling)>) {
    for (e, mut t, mut f) in &mut q {
        f.t += time.delta_secs();
        // 倒立した振り子のように、はじめはゆっくり、あとは速く倒れる
        let a = (0.02 * (f.t * 1.5).exp()).min(1.52);
        t.rotation = Quat::from_axis_angle(f.axis, a) * f.rot;
        if f.t > 5.0 {
            t.translation.y -= time.delta_secs() * 0.5;
        }
        if f.t > 9.0 {
            commands.entity(e).despawn();
        }
    }
}

fn range(a: f32, b: f32) -> VisibilityRange {
    // 遠い側の形がすっかり現れてから、近い側の形が消える。同時に入れ替えると、途中で両方が半分ずつになり、葉がやせて見える
    let from = if a > 0.0 { a - 9.0..a - 1.0 } else { 0.0..0.0 };
    VisibilityRange { start_margin: from, end_margin: b + 1.0..b + 9.0, use_aabb: false }
}

fn stream_trees(
    mut commands: Commands,
    forest: Option<ResMut<Forest>>,
    cams: Query<&Transform, With<MainCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut shown: Query<&mut Visibility>,
) {
    let (Some(mut f), Some(eye)) = (forest, cams.iter().next()) else { return };
    let f = &mut *f;
    let eye = eye.translation;
    let mut budget = 6;
    f.ready = true;
    // 始めるときと読み込んだときは、森を丸ごと作る。少しずつでは何秒もかかるので、並列にまとめて済ませる
    let stale = |c: &Chunk| c.dirty && !c.trees.is_empty();
    let mut whole_forest = BTreeMap::new();
    if f.chunks.iter().filter(|c| stale(c)).count() > 48 {
        budget = usize::MAX;
        let jobs: Vec<(usize, &Chunk)> = f.chunks.iter().enumerate().filter(|(_, c)| stale(c)).collect();
        whole_forest = ComputeTaskPool::get()
            .scope(|s| {
                for part in jobs.chunks(16) {
                    s.spawn(async move { part.iter().map(|(i, c)| (*i, c.far_shapes())).collect::<Vec<_>>() });
                }
            })
            .into_iter()
            .flatten()
            .collect();
    }
    for cz in 0..f.n {
        for cx in 0..f.n {
            let at = (cz * f.n + cx) as usize;
            let c = &mut f.chunks[at];
            if c.trees.is_empty() {
                continue;
            }
            let lo = Vec2::new(cx as f32, cz as f32) * CHUNK;
            let p = Vec2::new(eye.x, eye.z);
            let d = (lo - p).max(p - lo - CHUNK).max(Vec2::ZERO).length();
            let near = d < MID + 11.0;
            // すべての木が 1本ずつの範囲に入った区画だけ、板の絵を隠す。途中の区画では、シェーダーが木ごとの距離で入れ替える。
            // 急な斜面では、同じ区画でも高さが大きくちがう。シェーダーと同じく、1本ずつの本当の距離で決める
            let whole = near && c.trees.iter().all(|t| t.pos.distance_squared(eye) < (MID - 9.0) * (MID - 9.0));
            if c.dirty {
                if budget == 0 {
                    f.ready = false;
                    continue;
                }
                budget -= 1;
                c.dirty = false;
                for e in c.far.take().into_iter().flatten() {
                    commands.entity(e).despawn();
                }
                if let Some((m, hull)) = whole_forest.remove(&at).unwrap_or_else(|| c.far_shapes()) {
                    c.far = Some([
                        commands.spawn((m.bundle(&f.mat, &mut meshes), Visibility::Hidden)).id(),
                        commands.spawn((Mesh3d(meshes.add(hull)), MeshMaterial3d(f.plain.clone()), Transform::default(), Visibility::Hidden, RenderLayers::layer(SHADOW_LAYER))).id(),
                    ]);
                }
            }
            let close = d < SHADE || !c.shade.is_empty() && d < SHADE + 6.0;
            for (e, hide) in c.far.into_iter().flatten().zip([whole, close]) {
                if let Ok(mut v) = shown.get_mut(e) {
                    v.set_if_neq(if hide { Visibility::Hidden } else { Visibility::Visible });
                }
            }
            if close && c.shade.is_empty() {
                for (i, t) in c.trees.iter().enumerate().filter(|(_, t)| t.alive) {
                    let q = Transform::from_translation(t.pos).with_rotation(Quat::from_rotation_y(t.yaw)).with_scale(Vec3::splat(t.scale));
                    let e = commands.spawn((Mesh3d(f.lods[&t.look].2.clone()), MeshMaterial3d(f.mat.clone()), q, RenderLayers::layer(SHADOW_LAYER))).id();
                    c.shade.push((i, e));
                }
            } else if !close {
                for (_, e) in c.shade.drain(..) {
                    commands.entity(e).despawn();
                }
            }
            if near && c.near.is_empty() {
                for (i, t) in c.trees.iter().enumerate().filter(|(_, t)| t.alive) {
                    let q = Transform::from_translation(t.pos).with_rotation(Quat::from_rotation_y(t.yaw)).with_scale(Vec3::splat(t.scale));
                    let (leaves, trunks, _) = &f.lods[&t.look];
                    let bush = LOOKS[t.look as usize].starts_with("bush");
                    let split = if bush { 32.0 } else { NEAR };
                    let mut list = Vec::with_capacity(4);
                    for (k, r) in [(0, range(0.0, split)), (1, range(split, MID))] {
                        if let Some(m) = &leaves[k] {
                            list.push(commands.spawn((Mesh3d(m.clone()), MeshMaterial3d(f.mat.clone()), q, r.clone(), NotShadowCaster)).id());
                        }
                        if let Some(m) = &trunks[k] {
                            list.push(commands.spawn((Mesh3d(m.clone()), MeshMaterial3d(f.trunk_mat.clone()), q, r, NotShadowCaster)).id());
                        }
                    }
                    c.near.push((i, list));
                }
            } else if !near && !c.near.is_empty() && d > MID + 19.0 {
                for e in c.near.drain(..).flat_map(|n| n.1) {
                    commands.entity(e).despawn();
                }
            }
        }
    }
}

/// カメラのまわりに下草と稲を敷く。実際に生える株だけをチャンク単位（8〜32m）に並列事前ベイクして描く。
#[allow(clippy::too_many_arguments)]
fn carpet(
    mut commands: Commands,
    forest: Option<ResMut<Forest>>,
    cams: Query<&Transform, With<MainCamera>>,
    sim: Option<Res<Sim>>,
    growth: Option<Res<crate::ground::Growth>>,
    patches: Option<ResMut<crate::ground::Patches>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<LeafMat>>,
    mut turn: Local<u32>,
) {
    let (Some(mut f), Some(eye), Some(sim), Some(growth), Some(mut patches)) = (forest, cams.iter().next(), sim, growth, patches) else { return };
    // ワールド入れ替え直後は PostUpdate::upload_dirty で Patches/Growth が新ワールドへ追いつくまで待つ
    if patches.epoch != sim.epoch {
        return;
    }
    let eye = eye.translation;
    *turn += 1;
    let f = &mut *f;
    // 地形変更があった8mタイルを回収し、影響する草チャンクを再ベイク待ちキューへ積む（1コマに大量再生成しない）
    let dirty_tiles = std::mem::take(&mut patches.dirty_tiles);
    if !dirty_tiles.is_empty() {
        for &(k, cx, cz) in f.shown.keys() {
            let ct = CHUNK_TILES[k];
            let (gx0, gx1) = (cx * ct - 1, (cx + 1) * ct + 1);
            let (gz0, gz1) = (cz * ct - 1, (cz + 1) * ct + 1);
            if dirty_tiles.iter().any(|&(dtx, dtz)| {
                let (dx0, dx1) = (dtx as i32 * 2, dtx as i32 * 2 + 2);
                let (dz0, dz1) = (dtz as i32 * 2, dtz as i32 * 2 + 2);
                gx0 < dx1 && gx1 > dx0 && gz0 < dz1 && gz1 > dz0
            }) {
                f.dirty_queue.insert((k, cx, cz));
            }
        }
    }
    let moved = eye.distance(f.laid) >= 1.5;
    let do_near_dirty = f.dirty_queue.iter().any(|&(k, _, _)| k == 0) && turn.is_multiple_of(4);
    let do_far_dirty = !f.dirty_queue.is_empty() && turn.is_multiple_of(8);
    if !moved && !do_near_dirty && !do_far_dirty && f.wait.is_empty() {
        return;
    }
    let mut to_bake: Vec<(usize, i32, i32)> = Vec::new();
    let far = RINGS[3].2 + (HIGH - RINGS[3].2) * crate::cavelight::smooth(12.0, 45.0, eye.y - sim.surface(eye.x, eye.z));
    // チャンクが、段の範囲からどれだけ外にあるか（m）。0 以下なら、株が見えうる
    let outside = |(k, cx, cz): (usize, i32, i32)| {
        let side = CHUNK_TILES[k] as f32 * 4.0;
        let at = Vec3::new((cx as f32 + 0.5) * side, 0.0, (cz as f32 + 0.5) * side);
        let d = (at - eye).with_y(eye.y - sim.surface(at.x, at.z)).length();
        let hi = if k == 3 { far } else { RINGS[k].2 };
        (d - hi).max(RINGS[k].1 - d) - side * 0.75
    };
    if moved {
        f.laid = eye;
        let t = &sim.world.terrain;
        let max4 = t.size as i32 / 16;
        if mats.get(&f.mat).is_some_and(|m| (m.extension.wind.w - far).abs() > 0.5) && let Some(mut m) = mats.get_mut(&f.mat) {
            m.extension.wind.w = far;
        }
        let mut want: BTreeSet<(usize, i32, i32)> = BTreeSet::new();
        for (k, (_, _, hi)) in RINGS.iter().enumerate() {
            let hi = if k == 3 { &far } else { hi };
            let ct = CHUNK_TILES[k];
            let side = ct as f32 * 4.0;
            let (cx0, cz0, r) = ((eye.x / side).floor() as i32, (eye.z / side).floor() as i32, (hi / side) as i32 + 2);
            for (cz, cx) in (cz0 - r..=cz0 + r).flat_map(|z| (cx0 - r..=cx0 + r).map(move |x| (z, x))) {
                if cx < 0 || cz < 0 || cx * ct >= max4 || cz * ct >= max4 {
                    continue;
                }
                if outside((k, cx, cz)) > AHEAD[k] {
                    continue;
                }
                want.insert((k, cx, cz));
            }
        }
        f.shown.retain(|k, ent| {
            let keep = want.contains(k);
            if !keep && let Some(e) = *ent {
                commands.entity(e).despawn();
            }
            keep
        });
        f.dirty_queue.retain(|k| want.contains(k));
        f.wait = want.into_iter().filter(|k| !f.shown.contains_key(k)).collect();
    }
    // 見えうるものはすぐに焼く。先回りの分は、近いものから1コマに2つずつ。走っているときに、まとめて焼いて引っかからないように
    if !f.wait.is_empty() {
        let mut list: Vec<_> = f.wait.iter().map(|k| (outside(*k), *k)).collect();
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        let now = list.partition_point(|(d, _)| *d <= 0.5);
        for (_, k) in &list[..(now.max(2)).min(list.len())] {
            f.wait.remove(k);
            to_bake.push(*k);
        }
    }
    // カメラすぐ近く（ring 0）の地形変更は移動中でも短周期（4フレーム=約66ms）で即時反映する
    if do_near_dirty {
        let near_dirty: Vec<(usize, i32, i32)> = f.dirty_queue.iter().copied().take_while(|&(k, _, _)| k == 0).collect();
        for key in near_dirty {
            f.dirty_queue.remove(&key);
            if let Some(ent) = f.shown.remove(&key) {
                if let Some(e) = ent {
                    commands.entity(e).despawn();
                }
                to_bake.push(key);
            }
        }
    }
    // 遠距離リング（ring >= 1）の地形変更は数フレームに1チャンクずつ分散してスパイクを防ぐ
    if do_far_dirty
        && let Some(key) = f.dirty_queue.range((std::ops::Bound::Excluded(f.dirty_at), std::ops::Bound::Unbounded)).next().or(f.dirty_queue.first()).copied()
    {
        f.dirty_at = key;
        f.dirty_queue.remove(&key);
        if let Some(ent) = f.shown.remove(&key) {
            if let Some(e) = ent {
                commands.entity(e).despawn();
            }
            to_bake.push(key);
        }
    }
    if !to_bake.is_empty() {
        let tpls = &f.plant_tpls;
        let rtpls = &f.rice_tpls;
        let patches_ref = &*patches;
        let growth_ref = &*growth;
        let paddy_ref = &f.paddy;
        let baked: Vec<_> = ComputeTaskPool::get().scope(|s| {
            for &(k, cx, cz) in &to_bake {
                s.spawn(async move { (k, cx, cz, bake_carpet_chunk(k, cx, cz, &tpls[k], &rtpls[k], patches_ref, growth_ref, paddy_ref)) });
            }
        });
        for (k, cx, cz, res) in baked {
            let ent = res.map(|(mesh, aabb)| {
                let side = CHUNK_TILES[k] as f32 * 4.0;
                let (wx, wz) = (cx as f32 * side, cz as f32 * side);
                commands
                    .spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(f.mat.clone()),
                        Transform::from_xyz(wx, 0.0, wz),
                        NotShadowCaster,
                        aabb,
                        bevy::camera::visibility::NoAutoAabb,
                    ))
                    .id()
            });
            f.shown.insert((k, cx, cz), ent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 生える草だけを送っても、`foliage.wesl` が生やす草は1つも欠けない。
    #[test]
    fn grass_groups_cover_the_shader() {
        // foliage.wesl の place の `here`：土の種類ごとに、生えうる草の種類
        for kind in 0..=9u8 {
            let grows: &[u32] = match kind {
                0 => &[2, 3, 6, 7],
                1 => &[1, 5, 6],
                8 | 9 => &[1, 6, 7],
                _ => &[],
            };
            let sent = grown(sprouts([kind, 0, 0, 0]), 0xFF);
            for (k, class) in GROUPS.iter().enumerate() {
                assert_eq!(sent >> k & 1 == 1, grows.contains(class), "土 {kind} 草 {class}");
            }
        }
        assert_eq!(sprouts([1, 0, 200, 0]), 0, "踏み固めた所");
        assert_ne!(sprouts([9, 70, 255, 0]), 0, "吹き付けた面は別");
    }

    /// むらの模様の計算は、`foliage.wesl` と同じ値を、範囲の中に含む。
    #[test]
    fn patches_are_bounded() {
        for i in 0..4000 {
            let p = Vec2::new(rnd(i, 1, 5), rnd(i, 2, 5)) * 110.0;
            let [lo, hi] = fbm2_range(p);
            assert!(lo < hi && lo > -0.1 && hi < 1.1);
        }
        // 模様で決まる草は、出る区画と出ない区画の両方がある
        let all: Vec<u8> = (0..64 * 64).map(|i| patchy(i % 64, i / 64)).collect();
        for k in 1..5 {
            let n = all.iter().filter(|m| **m >> k & 1 == 1).count();
            assert!(n > 0 && n < all.len(), "{k}: {n}");
        }
    }
}
