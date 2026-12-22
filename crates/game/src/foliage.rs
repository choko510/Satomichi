//! 森と下草。
//!
//! 木は、近くだけ1本ずつ置き（GPUでまとめて描かれる）、遠くは 32m 四方ごとに1つのメッシュにまとめる。
//! 下草は、株を並べた 4m 四方の敷物を並べるだけ。高さと生える場所はシェーダーが地形から決める。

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
};
use sim_core::noise::{fbm, hash3};
use sim_core::worldgen::{Site, macro_at, tree};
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
    #[texture(106, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    heights: Handle<Image>,
    #[texture(107, sample_type = "u_int", visibility(vertex, fragment))]
    cells: Handle<Image>,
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
/// 1本ずつ置く距離と、近景・中景の境目（m）。
const NEAR: f32 = 64.0;
const MID: f32 = 118.0;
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
    near: Vec<(usize, [Option<Entity>; 2])>,
    /// 近くの木の影だけを落とす、軽い形（木の番号と）
    shade: Vec<(usize, Entity)>,
    dirty: bool,
}

#[derive(Resource)]
pub struct Forest {
    mat: Handle<LeafMat>,
    /// 影だけを落とす立体の素材
    plain: Handle<StandardMaterial>,
    chunks: Vec<Chunk>,
    n: i32,
    lods: BTreeMap<u8, [Handle<Mesh>; 2]>,
    cards: BTreeMap<u8, Mesh>,
    carpets: [Handle<Mesh>; 4],
    rice: [Handle<Mesh>; 4],
    /// 敷いた草のタイル。（段、横、縦、稲か）
    shown: BTreeMap<(usize, i32, i32, bool), Entity>,
    /// 前に敷き直したときの目の位置
    laid: Vec3,
    paddy: BTreeSet<(i32, i32)>,
    pub ready: bool,
}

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
const HULL: [(&str, f32, [[f32; 2]; 8]); 9] = [
    ("cedar", 18.0, [[0.000, 0.013], [0.164, 0.013], [0.203, 0.074], [0.388, 0.101], [0.572, 0.081], [0.758, 0.051], [0.942, 0.026], [1.000, 0.002]]),
    ("cedar_tall", 24.0, [[0.000, 0.010], [0.379, 0.010], [0.409, 0.045], [0.546, 0.081], [0.684, 0.077], [0.820, 0.049], [0.957, 0.023], [1.000, 0.002]]),
    ("broad", 10.0, [[0.000, 0.020], [0.309, 0.020], [0.343, 0.064], [0.495, 0.278], [0.647, 0.311], [0.800, 0.263], [0.952, 0.129], [1.000, 0.002]]),
    ("cedar_old", 18.0, [[0.000, 0.010], [0.411, 0.010], [0.439, 0.048], [0.569, 0.085], [0.700, 0.079], [0.830, 0.053], [0.960, 0.026], [1.000, 0.002]]),
    ("hinoki", 18.0, [[0.000, 0.011], [0.259, 0.011], [0.294, 0.067], [0.457, 0.120], [0.621, 0.101], [0.785, 0.077], [0.949, 0.051], [1.000, 0.002]]),
    ("konara", 10.0, [[0.000, 0.019], [0.332, 0.019], [0.364, 0.042], [0.512, 0.245], [0.659, 0.258], [0.807, 0.232], [0.954, 0.159], [1.000, 0.002]]),
    ("maple", 10.0, [[0.000, 0.019], [0.266, 0.019], [0.300, 0.060], [0.463, 0.239], [0.625, 0.391], [0.787, 0.252], [0.949, 0.118], [1.000, 0.002]]),
    ("pine", 10.0, [[0.000, 0.015], [0.463, 0.015], [0.489, 0.054], [0.604, 0.134], [0.718, 0.113], [0.832, 0.095], [0.946, 0.050], [0.981, 0.002]]),
    ("bamboo", 10.0, [[0.000, 0.055], [0.034, 0.055], [0.071, 0.053], [0.247, 0.051], [0.424, 0.188], [0.600, 0.221], [0.776, 0.174], [0.831, 0.002]]),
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
        let Some((_, tall, rings)) = HULL.iter().find(|h| h.0 == LOOKS[look as usize]) else { return };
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

fn rnd(a: i32, b: i32, c: i32) -> f32 {
    (hash3(a, b, c, 77) & 0xFFFF) as f32 / 65536.0
}

/// UV1 の詰め方：x = 絵の番号（28〜31 は幹）+ 下草の種類×32、y = 株の根元（1/64m 単位）
fn trunk_code(u: &mut [f32; 2]) {
    u[1] = 0.0;
}

/// 木の見た目。並びは [`look`] の番号と同じ。
const LOOKS: [&str; 11] = ["cedar", "cedar_tall", "broad", "bush", "cedar_old", "hinoki", "konara", "maple", "pine", "bamboo", "bush2"];

/// 木の種類（計算と共通の4つ）と場所から、見た目を選ぶ。林ごとにまとまり、混じり方も変わる。
fn look(kind: u8, p: Vec3, seed: u32) -> u8 {
    let g = |v: f32| (v * 256.0) as i64 * sim_core::METER_G as i64 / 256;
    let patch = |size: i64, k: u32| fbm(g(p.x), g(p.z), size * sim_core::METER_G as i64, 2, seed ^ k) as f32 / 65536.0;
    let r = rnd((p.x * 8.0) as i32, (p.z * 8.0) as i32, 41);
    match kind {
        tree::CEDAR if patch(75, 0x91) > 0.12 => 5,
        tree::CEDAR => if r < 0.34 { 4 } else { 0 },
        tree::CEDAR_TALL => 1,
        tree::BUSH => if r < 0.5 { 3 } else { 10 },
        // 竹は里の近くの低いところに、赤松は尾根に多い
        _ if p.y < 66.0 && patch(60, 0x92) > 0.14 => 9,
        _ if patch(50, 0x93) + (p.y - 85.0) * 0.006 > 0.2 => 8,
        _ => if r < 0.36 { 2 } else if r < 0.72 { 6 } else { 7 },
    }
}

/// 草の段ごとの、タイルの大きさ（4m の何倍か）と、敷く範囲（m）。株が伸び縮みする距離は `foliage.wesl` の `reach` と合わせる。
const RINGS: [(i32, f32, f32); 4] = [(1, 0.0, 14.0), (1, 10.0, 34.0), (2, 26.0, 78.0), (4, 62.0, 215.0)];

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

/// 草の敷物。`kinds` は（株、種類、間隔、大きさ）。`ring` は [`RINGS`] の番号。
/// 株の根元は 4m 四方の中の位置で持ち、大きいタイルは置くときに横へ引き伸ばす。そのぶん、株の横幅は縮めておく。
fn carpet_mesh(kinds: &[(&Mesh, u32, f32, f32)], ring: usize, seed: i32, grid: bool) -> Mesh {
    let mut out = Merge::default();
    let big = RINGS[ring].0 as f32;
    for (k, (m, class, gap, scale)) in kinds.iter().enumerate() {
        let gap = gap / big;
        let n = (4.0 / gap).round() as i32;
        for z in 0..n {
            for x in 0..n {
                let j = |c: i32| if grid { 0.5 } else { rnd(x * 7 + seed, z * 13 + c, k as i32) };
                let r = Vec2::new((x as f32 + j(1)) * gap, (z as f32 + j(2)) * gap).min(Vec2::splat(3.98));
                let q = (r * 64.0).floor();
                let root = q / 64.0;
                let t = Transform::from_xyz(root.x, 0.0, root.y)
                    .with_rotation(Quat::from_rotation_y(rnd(x, z, seed + 5) * std::f32::consts::TAU))
                    .with_scale(Vec3::splat(scale * (0.85 + 0.3 * rnd(x, z, seed + 6))));
                let from = out.pos.len();
                out.add(m, t, |u, _| *u = [u[0] + 32.0 * *class as f32 + 256.0 * ring as f32, q.x * 256.0 + q.y]);
                for (p, n) in out.pos[from..].iter_mut().zip(&mut out.nor[from..]) {
                    *p = [root.x + (p[0] - root.x) / big, p[1], root.y + (p[2] - root.y) / big];
                    *n = [n[0] / big, n[1], n[2] / big];
                }
            }
        }
    }
    out.mesh()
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
    let names = LOOKS.iter().enumerate().map(|(i, n)| (i as u8, *n));
    let mut lod_meshes = BTreeMap::new();
    let mut cards = BTreeMap::new();
    for (k, n) in names {
        let (Some(a), Some(b)) = (get(&format!("{n}_0")), get(&format!("{n}_1"))) else { return };
        lod_meshes.insert(k, [a, b]);
        if !n.starts_with("bush") {
            let Some(c) = raw(&format!("{n}_2")) else { return };
            cards.insert(k, c);
        }
    }
    let (Some(gr), Some(gr2), Some(fern), Some(sasa), Some(rice), Some(herb), Some(young), Some(tall)) =
        (raw("grass_0"), raw("grass_1"), raw("fern_0"), raw("sasa_0"), raw("rice_0"), raw("herb_0"), raw("seedling_0"), raw("susuki_0"))
    else {
        return;
    };
    let far = |m: &Mesh, k| thin(m, [1, 1, 4, 9][k], [1.0, 1.0, 2.4, 4.2][k]);
    let carpets = [0, 1, 2, 3].map(|k| {
        let [gr, gr2, fern, sasa, herb, young] = [&gr, &gr2, &fern, &sasa, &herb, &young].map(|m| far(m, k));
        // 穂が白く目立つので、太らせすぎない
        let tall = thin(&tall, [1, 1, 2, 4][k], [1.0, 1.0, 1.35, 1.9][k]);
        let kinds: &[_] = match k {
            0 => &[(&gr, 1, 0.42, 1.0), (&gr2, 1, 1.3, 1.0), (&fern, 2, 0.8, 1.0), (&sasa, 3, 0.62, 1.0), (&tall, 5, 1.0, 1.0), (&herb, 6, 0.5, 1.0), (&young, 7, 1.3, 1.0)],
            1 => &[(&gr, 1, 0.8, 1.7), (&fern, 2, 1.0, 1.15), (&sasa, 3, 1.0, 1.4), (&tall, 5, 1.0, 1.0), (&herb, 6, 1.0, 1.6), (&young, 7, 1.3, 1.0)],
            2 => &[(&gr, 1, 0.9, 1.7), (&fern, 2, 1.6, 1.6), (&sasa, 3, 1.4, 1.7), (&tall, 5, 1.0, 1.0), (&young, 7, 1.6, 1.0)],
            _ => &[(&gr, 1, 1.45, 2.0), (&sasa, 3, 2.3, 2.0), (&tall, 5, 1.45, 1.15)],
        };
        carpet_mesh(kinds, k, 3 + k as i32, false)
    });
    let rice_m = [(0.25, 1.0), (0.5, 1.7), (0.5, 1.7), (0.8, 1.9)];
    let rice_m = [0, 1, 2, 3].map(|k| carpet_mesh(&[(&thin(&rice, [1, 1, 3, 5][k], [1.0, 1.0, 2.2, 3.4][k]), 4, rice_m[k].0, rice_m[k].1)], k, 6, true));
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
            wind: Vec4::new(0.8, 0.6, 0.35, 0.0),
            leaf_a: images.reserve_handle(),
            leaf_b: images.reserve_handle(),
            bark_a: ground.tex_a.clone(),
            bark_b: ground.tex_b.clone(),
            heights: ground.heights.clone(),
            cells: ground.cells.clone(),
        },
    });
    let [a, b] = std::mem::take(&mut tex.0);
    commands.remove_resource::<LeafTextures>();
    let e = mats.get(&mat).unwrap().extension.clone();
    let _ = images.insert(&e.leaf_a, textures::to_image(a, true, true));
    let _ = images.insert(&e.leaf_b, textures::to_image(b, true, false));

    let plain = plains.add(StandardMaterial::default());
    outer_forest(&mut commands, &sim, &cards, &mat, &plain, &mut meshes);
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
    let paddy = sim
        .feat
        .paddies
        .iter()
        .flat_map(|p| {
            let (x, z, hx, hz) = (p.at[0] as f32 / g, p.at[1] as f32 / g, p.half[0] as f32 / g, p.half[1] as f32 / g);
            let r = |v: f32| (v / 4.0).floor() as i32;
            (r(z - hz)..=r(z + hz)).flat_map(move |j| (r(x - hx)..=r(x + hx)).map(move |i| (i, j)))
        })
        .collect();
    commands.insert_resource(Forest {
        mat,
        plain,
        chunks,
        n,
        lods: lod_meshes.into_iter().map(|(k, m)| (k, m.map(|m| meshes.add(m)))).collect(),
        cards,
        carpets: carpets.map(|m| meshes.add(m)),
        rice: rice_m.map(|m| meshes.add(m)),
        shown: BTreeMap::new(),
        laid: Vec3::MAX,
        paddy,
        ready: false,
    });
}

/// 遊ぶ範囲の外の森。近づけないので、板の木だけをまとめて並べる。
fn outer_forest(commands: &mut Commands, sim: &Sim, cards: &BTreeMap<u8, Mesh>, mat: &Handle<LeafMat>, plain: &Handle<StandardMaterial>, meshes: &mut Assets<Mesh>) {
    const AREA: i32 = 128;
    let play = sim.world.terrain.size as f32 / 4.0;
    let h = |x: f32, z: f32| macro_at(&sim.feat.macro_h, x, z) / sim_core::METER as f32;
    let (lo, hi) = (-(FAR as i32) / AREA - 1, (play + FAR) as i32 / AREA + 1);
    // 遠いところは木を減らして大きくし、縦の板2枚と水平の板1枚だけにする
    let light: BTreeMap<u8, Mesh> = cards
        .iter()
        .map(|(k, c)| {
            let i: Vec<usize> = c.indices().expect("番号").iter().collect();
            let used = [&i[..12], &i[24..30]].concat();
            // 使わない頂点を捨てる。何万本もまとめるので、残すとメモリを大きく食う
            let mut ids: Vec<usize> = used.clone();
            ids.sort_unstable();
            ids.dedup();
            let (p, n, u, l, col) = (floats3(c, Mesh::ATTRIBUTE_POSITION), floats3(c, Mesh::ATTRIBUTE_NORMAL), floats2(c, Mesh::ATTRIBUTE_UV_0), floats2(c, Mesh::ATTRIBUTE_UV_1), colors(c));
            let m = Merge {
                pos: ids.iter().map(|i| p[*i]).collect(),
                nor: ids.iter().map(|i| n[*i]).collect(),
                uv: ids.iter().map(|i| u[*i]).collect(),
                uv1: ids.iter().map(|i| l[*i]).collect(),
                col: ids.iter().map(|i| col[*i]).collect(),
                idx: used.iter().map(|i| ids.binary_search(i).unwrap_or(0) as u32).collect(),
            };
            (*k, m.mesh())
        })
        .collect();
    let seed = sim.world.cfg.seed;
    for (az, ax) in (lo..=hi).flat_map(|z| (lo..=hi).map(move |x| (z, x))) {
        let mut m = Merge::default();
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
            let wood = fbm(g(x), g(z), 90 * sim_core::METER_G as i64, 3, seed ^ 0x82);
            let kind = if wood < -6000 { tree::BROADLEAF } else if rnd(gx, gz, 14) < 0.25 { tree::CEDAR_TALL } else { tree::CEDAR };
            let s = (0.85 + 0.4 * rnd(gx, gz, 15)) * if kind == tree::BROADLEAF { 1.25 } else { 1.0 } * if thin { 1.12 } else { 1.0 };
            let wide = if thin { 1.75 } else { 1.15 };
            let t = Transform::from_xyz(x, y - 0.4, z)
                .with_rotation(Quat::from_rotation_y(rnd(gx, gz, 16) * std::f32::consts::TAU))
                .with_scale(Vec3::new(s * wide, s, s * wide));
            let r = rnd(gx, gz, 17);
            let look = look(kind, Vec3::new(x, y, z), seed);
            m.add(&if thin { &light } else { cards }[&look], t, |_, c| c[2] = r);
            if shade {
                hulls.add(look, t);
            }
        }
        if m.idx.is_empty() {
            continue;
        }
        commands.spawn((Mesh3d(meshes.add(m.mesh())), MeshMaterial3d(mat.clone()), Transform::default(), NotShadowCaster));
        if shade {
            commands.spawn((Mesh3d(meshes.add(hulls.mesh())), MeshMaterial3d(plain.clone()), Transform::default(), RenderLayers::layer(SHADOW_LAYER)));
        }
    }
}

/// 世界が入れ替わったら（読み込み、やり直し）、立ち木の表示を作り直す。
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
        for e in c.near.drain(..).flat_map(|n| n.1).flatten().chain(c.shade.drain(..).map(|s| s.1)) {
            commands.entity(e).despawn();
        }
        for t in &mut c.trees {
            t.alive = sim.trees.get(t.id as usize).up;
        }
        c.dirty = true;
    }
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
            for e in es.into_iter().flatten() {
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
    let m = |v: f32| if v > 0.0 { v - 5.0..v + 5.0 } else { 0.0..0.0 };
    VisibilityRange { start_margin: m(a), end_margin: m(b), use_aabb: false }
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
    for cz in 0..f.n {
        for cx in 0..f.n {
            let c = &mut f.chunks[(cz * f.n + cx) as usize];
            if c.trees.is_empty() {
                continue;
            }
            let lo = Vec2::new(cx as f32, cz as f32) * CHUNK;
            let p = Vec2::new(eye.x, eye.z);
            let d = (lo - p).max(p - lo - CHUNK).max(Vec2::ZERO).length();
            let near = d < MID + 8.0;
            // 遠景。区画の中心からの距離で切り替わるため、近景の区画でも持っておき、木ごとの範囲で消す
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
                let mut m = Merge::default();
                let mut hulls = Hulls::default();
                for t in c.trees.iter().filter(|t| t.alive) {
                    let Some(card) = f.cards.get(&t.look) else { continue };
                    let q = Transform::from_translation(t.pos).with_rotation(Quat::from_rotation_y(t.yaw)).with_scale(Vec3::splat(t.scale));
                    let r = rnd(t.pos.x as i32, t.pos.z as i32, 3);
                    m.add(card, q, |_, col| col[2] = r);
                    hulls.add(t.look, q);
                }
                if !m.idx.is_empty() {
                    c.far = Some([
                        commands.spawn((Mesh3d(meshes.add(m.mesh())), MeshMaterial3d(f.mat.clone()), Transform::default(), Visibility::Hidden, NotShadowCaster)).id(),
                        commands.spawn((Mesh3d(meshes.add(hulls.mesh())), MeshMaterial3d(f.plain.clone()), Transform::default(), Visibility::Hidden, RenderLayers::layer(SHADOW_LAYER))).id(),
                    ]);
                }
            }
            let close = d < SHADE || !c.shade.is_empty() && d < SHADE + 6.0;
            for (e, hide) in c.far.into_iter().flatten().zip([near, close]) {
                if let Ok(mut v) = shown.get_mut(e) {
                    v.set_if_neq(if hide { Visibility::Hidden } else { Visibility::Visible });
                }
            }
            if close && c.shade.is_empty() {
                for (i, t) in c.trees.iter().enumerate().filter(|(_, t)| t.alive) {
                    let q = Transform::from_translation(t.pos).with_rotation(Quat::from_rotation_y(t.yaw)).with_scale(Vec3::splat(t.scale));
                    let e = commands.spawn((Mesh3d(f.lods[&t.look][1].clone()), MeshMaterial3d(f.mat.clone()), q, RenderLayers::layer(SHADOW_LAYER))).id();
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
                    let m = &f.lods[&t.look];
                    let bush = LOOKS[t.look as usize].starts_with("bush");
                    let split = if bush { 36.0 } else { NEAR };
                    let mut one = |k: usize, r: VisibilityRange| commands.spawn((Mesh3d(m[k].clone()), MeshMaterial3d(f.mat.clone()), q, r, NotShadowCaster)).id();
                    let a = one(0, range(0.0, split));
                    let b = one(1, range(split, if bush { 110.0 } else { 400.0 }));
                    c.near.push((i, [Some(a), Some(b)]));
                }
            } else if !near && !c.near.is_empty() && d > MID + 16.0 {
                for e in c.near.drain(..).flat_map(|n| n.1).flatten() {
                    commands.entity(e).despawn();
                }
            }
        }
    }
}

/// カメラのまわりに下草の敷物を敷く。近いほど細かい。どの段も、株が距離で少しずつ伸び縮みするので、境目は見えない。
fn carpet(mut commands: Commands, forest: Option<ResMut<Forest>>, cams: Query<&Transform, With<MainCamera>>, sim: Option<Res<Sim>>) {
    let (Some(mut f), Some(eye), Some(sim)) = (forest, cams.iter().next(), sim) else { return };
    let eye = eye.translation;
    // 1m 動くごとに敷き直す。その分は、範囲を広げておく
    if eye.distance(f.laid) < 1.0 {
        return;
    }
    let f = &mut *f;
    f.laid = eye;
    let t = &sim.world.terrain;
    let max = t.size as i32 / 16;
    let mut want: BTreeSet<(usize, i32, i32, bool)> = BTreeSet::new();
    for (k, (big, lo, hi)) in RINGS.iter().enumerate() {
        let side = *big as f32 * 4.0;
        let (cx, cz, r) = ((eye.x / side).floor() as i32, (eye.z / side).floor() as i32, (hi / side) as i32 + 1);
        for (z, x) in (cz - r..=cz + r).flat_map(|z| (cx - r..=cx + r).map(move |x| (z, x))) {
            if x < 0 || z < 0 || x * big >= max || z * big >= max {
                continue;
            }
            let at = Vec3::new((x as f32 + 0.5) * side, 0.0, (z as f32 + 0.5) * side);
            let gap = (at - eye).with_y(eye.y - sim.surface(at.x, at.z));
            let (d, half) = (gap.length(), side * 0.75 + 1.0);
            if d - half > *hi || d + half < *lo {
                continue;
            }
            let wet = (0..*big).flat_map(|j| (0..*big).map(move |i| (i, j))).filter(|(i, j)| f.paddy.contains(&(x * big + i, z * big + j))).count() as i32;
            if wet > 0 {
                want.insert((k, x, z, true));
            }
            if wet < big * big {
                want.insert((k, x, z, false));
            }
        }
    }
    f.shown.retain(|k, e| {
        let keep = want.contains(k);
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
    for key in want {
        if f.shown.contains_key(&key) {
            continue;
        }
        let (k, x, z, rice) = key;
        let big = RINGS[k].0 as f32;
        let m = if rice { &f.rice[k] } else { &f.carpets[k] };
        let (x, z) = (x as f32 * big * 4.0, z as f32 * big * 4.0);
        let y = sim.surface(x + 2.0 * big, z + 2.0 * big);
        // 斜面では、タイルの中の高低差がタイルの幅と同じくらいになる
        let tall = 3.0 * big + 2.0;
        let e = commands
            .spawn((
                Mesh3d(m.clone()),
                MeshMaterial3d(f.mat.clone()),
                Transform::from_xyz(x, y, z).with_scale(Vec3::new(big, 1.0, big)),
                NotShadowCaster,
                bevy::camera::primitives::Aabb::from_min_max(Vec3::new(-0.5, -tall, -0.5), Vec3::new(4.5, tall, 4.5)),
                bevy::camera::visibility::NoAutoAabb,
            ))
            .id();
        f.shown.insert(key, e);
    }
}
