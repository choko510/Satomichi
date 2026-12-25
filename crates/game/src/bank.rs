//! 川の岸と、山の急な斜面の岩場。実物を立体スキャンした岩（tools/fetch_scans.py、CC0）を、斜面の向きに合わせて埋め込む。
//! 崖の面、転がった大岩、崩れてたまった石、割れ目の草。どれも見た目だけで、地形の計算には関わらない。
//! 掘られたり土をかぶったりした所の岩は消える。

use crate::foliage::{Forest, LeafMat, SHADOW_LAYER, rnd};
use crate::ground::GroundMaterials;
use crate::machines::Machines;
use crate::mission::Mission;
use crate::player::Players;
use crate::sim::{Sim, feature_point};
use crate::sky::MainCamera;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{RenderLayers, VisibilityRange},
    gltf::{Gltf, GltfMesh},
    light::NotShadowCaster,
    mesh::{Indices, MeshTag, MeshVertexBufferLayoutRef, PrimitiveTopology, VertexAttributeValues},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MeshPipelineKey},
    prelude::*,
    render::render_resource::*,
    shader::ShaderRef,
};
use sim_core::soil::kind_of;
use std::collections::{BTreeMap, BTreeSet};

pub type ScanMat = ExtendedMaterial<StandardMaterial, ScanExt>;
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct ScanExt {
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    tex_a: Handle<Image>,
    #[texture(103, dimension = "2d_array")]
    tex_b: Handle<Image>,
    /// 地表の高さ。岩の足元の汚れに使う
    #[texture(104, sample_type = "float", filterable = false)]
    heights: Handle<Image>,
}
impl MaterialExtension for ScanExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/scan.wesl".into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        d: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let prepass = d.vertex.shader_defs.contains(&"PREPASS_PIPELINE".into());
        // Bevy 標準頂点シェーダーには @invariant がないため Reverse-Z の GreaterEqual を維持し、深度書き込みのみ省く
        if !prepass
            && key.mesh_key.contains(MeshPipelineKey::DEPTH_PREPASS)
            && let Some(ds) = &mut d.depth_stencil
            && ds.depth_write_enabled == Some(true)
        {
            ds.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

/// 変換済みの岩の絵
#[derive(Resource)]
pub struct ScanTextures(pub [Vec<u8>; 2]);
#[derive(Resource)]
struct ScansFile(Handle<Gltf>);

pub struct BankPlugin;
impl Plugin for BankPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<ScanMat>::default())
            .add_systems(Startup, |mut c: Commands, a: Res<AssetServer>| c.insert_resource(ScansFile(a.load("models/scans.glb"))))
            .add_systems(Update, (prepare.run_if(not(resource_exists::<Bank>)), stream.run_if(resource_exists::<Bank>).run_if(resource_exists::<Forest>)).chain().run_if(resource_exists::<Sim>));
    }
}

/// 区画の大きさ（m）
const SIDE: f32 = 24.0;
/// 水ぎわから、どこまでを岸とみなすか（m）
const WIDE: f32 = 40.0;
/// 岩を置く、目からの距離（m）
const SIGHT: f32 = 240.0;
/// 細かい石と草を出す距離（m）
const FINE: f32 = 60.0;

/// 崩れ石のまとまりの種類
const SCREE: usize = 8;
/// 崖の足元にたまった、細かい砕けた石のまとまりの種類。番号は `SCREE` の次から
const RUBBLE: usize = 6;

/// 1つの岩の形。
struct Shape {
    /// 近・中・遠
    lods: [Handle<Mesh>; 3],
    /// 崩れた石をまとめて1つの形にするための、いちばん軽い形
    pos: Vec<Vec3>,
    nor: Vec<Vec3>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
    layer: f32,
    size: Vec3,
}
type Shapes = [Vec<Shape>; 2];
#[derive(Clone, Copy)]
struct Item {
    /// `Bank::shapes` の番号。1000〜 は石、2000〜 は崩れ石のひとまとまり
    shape: usize,
    at: Transform,
    /// 地面に接する点。ここの高さが変わったら消す
    foot: Vec3,
    tint: f32,
    small: bool,
    /// 横の広がり（半径 m）と、まわりの地面。大きな岩は、端の下だけを掘られることもある
    r: f32,
    around: [Vec3; 4],
}
impl Item {
    fn new(sim: &Sim, shape: usize, at: Transform, foot: Vec3, tint: f32, small: bool, r: f32) -> Self {
        // 崖の面は斜面に沿って、石は水平に広がる
        let (u, v) = if shape < 1000 { (at.rotation * Vec3::X, at.rotation * Vec3::Y) } else { (Vec3::X, Vec3::Z) };
        let around = [u, -u, v, -v].map(|d| { let q = foot + d * r * 0.8; q.with_y(sim.surface(q.x, q.z)) });
        Self { shape, at, foot, tint, small, r, around }
    }
    /// 道や網を通す所にかかるか
    fn near(&self, line: &[Vec3]) -> bool {
        line.iter().any(|n| n.distance(self.foot) < (1.8 + self.r).max(3.0))
    }
    /// 立っている地面が、掘られたり埋まったりしていないか
    fn rests(&self, sim: &Sim) -> bool {
        self.around.iter().all(|q| { let d = sim.surface(q.x, q.z) - q.y; d > -0.35 && d < 1.0 })
    }
    /// ぶつかる相手になる、まとまった大きさの石か
    fn hard(&self) -> bool {
        !self.small && (1000..2000).contains(&self.shape)
    }
}
#[derive(Default)]
struct Patch {
    items: Vec<Item>,
    weeds: Vec<(usize, Transform)>,
    /// 川の中心線のうち、この区画に近い点（位置と、水のある幅の半分）
    line: Vec<(Vec3, f32)>,
    /// 岩と、近くだけに出す細かい石と草
    parts: Vec<Entity>,
    fine: Vec<Entity>,
    state: State,
}
#[derive(Default, PartialEq, Clone, Copy)]
enum State {
    /// 置き場所をまだ決めていない
    #[default]
    New,
    Shown,
    /// 地形が変わって、一部を消した
    Changed,
}
#[derive(Resource)]
struct Bank {
    mat: Handle<ScanMat>,
    /// 0 = 崖の面、1 = 石
    shapes: Shapes,
    /// 崩れてたまった石のひとまとまり。同じ形を、向きと大きさを変えて使い回す
    scree: Vec<[Handle<Mesh>; 2]>,
    /// 割れ目の草（種類ごと）。どちらも、近くと、離れたところの形
    weeds: Vec<([Handle<Mesh>; 2], Handle<LeafMat>)>,
    patches: BTreeMap<(i32, i32), Patch>,
    /// 吹き付けた面のあるマス
    faced: Vec<bool>,
    epoch: u32,
    /// 次に地形を見直す区画
    turn: usize,
    /// 工具で砕いた石の場所（10cm単位）
    broken: BTreeSet<(i32, i32)>,
}

fn prepare(
    mut commands: Commands,
    (file, tex, ground): (Res<ScansFile>, Option<ResMut<ScanTextures>>, Option<Res<GroundMaterials>>),
    gltfs: Res<Assets<Gltf>>,
    gmeshes: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<ScanMat>>,
    sim: Res<Sim>,
) {
    let (Some(g), Some(mut tex), Some(ground)) = (gltfs.get(&file.0), tex, ground) else { return };
    let mut shapes = [Vec::new(), Vec::new()];
    let mut names: Vec<&str> = g.named_meshes.keys().map(|k| k.as_ref()).filter(|k| k.ends_with("_0")).collect();
    names.sort_unstable();
    for n in names {
        let read = |name: &str| -> Option<Shape> {
            let handle = |lod: usize| Some(gmeshes.get(g.named_meshes.get(format!("{name}_{lod}").as_str())?)?.primitives[0].mesh.clone());
            let lods = [handle(0)?, handle(1)?, handle(2)?];
            let m = meshes.get(&lods[2])?;
            let v3 = |a| match m.attribute(a) {
                Some(VertexAttributeValues::Float32x3(v)) => v.iter().map(|p| Vec3::from(*p)).collect::<Vec<_>>(),
                _ => panic!("岩のモデル {name} の頂点"),
            };
            let Some(VertexAttributeValues::Float32x2(uv)) = m.attribute(Mesh::ATTRIBUTE_UV_0) else { panic!("岩のモデル {name} の UV") };
            let pos = v3(Mesh::ATTRIBUTE_POSITION);
            let (lo, hi) = pos.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            let layer = name.split('_').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0.0);
            Some(Shape { lods, nor: v3(Mesh::ATTRIBUTE_NORMAL), uv: uv.clone(), idx: m.indices()?.iter().map(|i| i as u32).collect(), layer, size: hi - lo, pos })
        };
        let Some(a) = read(&n[..n.len() - 2]) else { return };
        shapes[usize::from(n.starts_with("rock"))].push(a);
    }
    let scree = (0..SCREE + RUBBLE).map(|i| [merge(&shapes, i, 0.0), merge(&shapes, i, if i < SCREE { 0.21 } else { 0.11 })]).collect::<Vec<_>>().into_iter().map(|m| m.map(|m| meshes.add(m))).collect();
    let [a, b] = std::mem::take(&mut tex.0);
    commands.remove_resource::<ScanTextures>();
    let mat = mats.add(ScanMat {
        base: StandardMaterial { perceptual_roughness: 0.9, ..default() },
        extension: ScanExt { tex_a: images.add(crate::textures::scan_image(a, true)), tex_b: images.add(crate::textures::scan_image(b, false)), heights: ground.heights.clone() },
    });
    let mut patches: BTreeMap<(i32, i32), Patch> = BTreeMap::new();
    let g = sim_core::METER_G as f32;
    let edge = sim.world.terrain.size as f32 / 4.0;
    for (line, half) in [(&sim.feat.river, sim.feat.river_half), (&sim.feat.stream, sim.feat.stream_half)] {
        for q in line {
            let p = feature_point(*q);
            let r = ((WIDE + SIDE) / SIDE).ceil() as i32;
            let (cx, cz) = ((p.x / SIDE).floor() as i32, (p.z / SIDE).floor() as i32);
            for (z, x) in (cz - r..=cz + r).flat_map(|z| (cx - r..=cx + r).map(move |x| (z, x))) {
                let mid = Vec3::new((x as f32 + 0.5) * SIDE, p.y, (z as f32 + 0.5) * SIDE);
                if x >= 0 && z >= 0 && mid.x + SIDE < edge && mid.z + SIDE < edge && mid.distance(p) < WIDE + SIDE * 0.75 {
                    patches.entry((x, z)).or_default().line.push((p, half as f32 / g));
                }
            }
        }
    }
    // 岸のほかは、急な所のある区画だけ
    let n = (edge / SIDE) as i32;
    for (z, x) in (0..n).flat_map(|z| (0..n).map(move |x| (z, x))) {
        let h = |i: i32, j: i32| sim.base_height((x as f32 + i as f32 / 6.0) * SIDE, (z as f32 + j as f32 / 6.0) * SIDE);
        let steep = (0..6).flat_map(|j| (0..6).map(move |i| (i, j))).filter(|(i, j)| (h(i + 1, *j) - h(*i, *j)).abs().max((h(*i, j + 1) - h(*i, *j)).abs()) > SIDE / 6.0 * 0.75).count();
        if steep >= 3 {
            patches.entry((x, z)).or_default();
        }
    }
    commands.insert_resource(Bank { mat, shapes, scree, weeds: Vec::new(), patches, faced: crate::works::facing(&sim), epoch: sim.epoch, turn: 0, broken: BTreeSet::new() });
}

/// 区画の中の置き場所を、今の地形から決める。同じ地形なら、いつも同じ答えになる。
fn plan(sim: &Sim, shapes: &Shapes, (cx, cz): (i32, i32), line: &[(Vec3, f32)], nets: &[Vec3], faced: &[bool]) -> (Vec<Item>, Vec<(usize, Transform)>) {
    let (mut items, mut weeds): (Vec<Item>, Vec<_>) = (Vec::new(), Vec::new());
    let t = &sim.world.terrain;
    let kind = |x: f32, z: f32| {
        let at = |v: f32| ((v * 4.0).round().max(0.0) as usize).min(t.size - 1);
        let i = at(z) * t.size + at(x);
        if faced[i] { 9 } else { kind_of(t.meta[i]) }
    };
    let soil = |x: f32, z: f32| {
        let at = |v: f32| ((v * 4.0).round().max(0.0) as usize).min(t.size - 1);
        t.soil[at(z) * t.size + at(x)] as f32 / sim_core::METER as f32
    };
    // かたまり具合を決める、なだらかなむら
    let cloud = |x: f32, z: f32, wide: f32, s: i32| {
        let (u, v) = (x / wide, z / wide);
        let (i, j, a, b) = (u.floor() as i32, v.floor() as i32, u.fract(), v.fract());
        let (a, b) = (a * a * (3.0 - 2.0 * a), b * b * (3.0 - 2.0 * b));
        let h = |x: i32, z: i32| rnd(x, z, s);
        (h(i, j) * (1.0 - a) + h(i + 1, j) * a) * (1.0 - b) + (h(i, j + 1) * (1.0 - a) + h(i + 1, j + 1) * a) * b
    };
    let mid = Vec2::new((cx as f32 + 0.5) * SIDE, (cz as f32 + 0.5) * SIDE);
    let nets: Vec<Vec3> = nets.iter().filter(|n| n.xz().distance(mid) < SIDE + 4.0).copied().collect();
    const N: i32 = 16;
    let step = SIDE / N as f32;
    let mut big: Vec<(Vec3, f32)> = Vec::new();
    // 大きいものから順に置く
    for pass in 0..3 {
        for (j, i) in (0..N).flat_map(|j| (0..N).map(move |i| (j, i))) {
            let (gx, gz) = (cx * N + i, cz * N + j);
            let u = |c: i32| rnd(gx, gz, 900 + pass * 40 + c);
            let (x, z) = ((gx as f32 + u(0)) * step, (gz as f32 + u(1)) * step);
            let y = sim.surface(x, z);
            let river = line.iter().map(|(q, half)| (q.xz().distance(Vec2::new(x, z)) - half, y - q.y)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|r| r.0 < WIDE);
            // 岸のほかは、水からの高さを気にしない
            let (out, rel) = river.unwrap_or((WIDE, 99.0));
            if out < -1.0 || rel < -0.5 {
                continue;
            }
            let n = Vec3::new(sim.surface(x - 1.0, z) - sim.surface(x + 1.0, z), 2.0, sim.surface(x, z - 1.0) - sim.surface(x, z + 1.0)).normalize();
            let made = |r: f32| (0..8).any(|k| { let a = k as f32 * 0.785; matches!(kind(x + a.cos() * r, z + a.sin() * r), 4 | 5 | 7..) });
            let p = Vec3::new(x, y, z);
            // 積んだばかりの土やずりには、まだ何も生えない
            if matches!(kind(x, z), 2 | 3) && soil(x, z) > 0.5 {
                continue;
            }
            // 切り立った面の足元。落ちた小石と土がたまって裾になり、草が根を張る。裾の幅は1mほどしかないので、壁へ向かって探す
            if pass == 2 && rel > 0.9 {
                let back = -n.with_y(0.0).normalize_or(Vec3::X);
                let at = |d: f32| { let q = p + back * d; q.with_y(sim.surface(q.x, q.z)) };
                // 25cm 進むごとに 45cm より高く上がる所から先が壁
                let toe = (-6..12).map(|k| k as f32 * 0.25).find(|d| at(d + 0.25).y - at(*d).y > 0.45 && at(d + 1.6).y - at(*d).y > 2.6);
                if let Some(d) = toe {
                    let heap = cloud(x, z, 5.5, 77);
                    let wall = at(d + 1.0);
                    let hard = |q: Vec3| nets.iter().any(|n| n.distance(q) < 2.6) || matches!(kind(q.x, q.z), 5 | 7..);
                    for m in 0..if heap > 0.32 && kind(wall.x, wall.z) != 9 { 2 + i32::from(heap > 0.5) } else { 0 } {
                        let u = |c: i32| rnd(gx * 4 + m, gz, 2200 + c);
                        // 山の高い所は壁ぎわ、すそは少し外へ広がる
                        let q = at(d + 0.2 - 1.5 * u(29) * heap) + n.cross(Vec3::Y).normalize_or(Vec3::X) * (u(31) - 0.5) * 1.4;
                        let q = q.with_y(sim.surface(q.x, q.z));
                        // 壁の途中には、たまらない
                        let rise = sim.surface(q.x + back.x * 0.4, q.z + back.z * 0.4) - sim.surface(q.x - back.x * 0.4, q.z - back.z * 0.4);
                        if !hard(q) && rise < 2.4 && (soil(q.x, q.z) > 0.12 || kind(q.x, q.z) == 4) {
                            let k = SCREE + (u(21) * RUBBLE as f32) as usize % RUBBLE;
                            let turn = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y - back * 0.55).normalize()) * Quat::from_rotation_y(u(22) * 6.3);
                            let size = 0.45 + 0.5 * u(23) * heap;
                            items.push(Item::new(sim, 2000 + k, Transform::from_translation(q).with_rotation(turn).with_scale(Vec3::splat(size)), q, 0.35 + 0.45 * u(24), true, size * 0.5));
                        }
                    }
                    if u(25) < 0.15 + 0.75 * cloud(x, z, 3.2, 76) {
                        let q = at(d - 0.7 * u(30));
                        if !hard(q) && kind(q.x, q.z) != 4 {
                            let kind = [4, 4, 4, 2, 0, 1][(u(26) * 5.99) as usize];
                            let lean = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y - back * 0.45).normalize());
                            weeds.push((kind, Transform::from_translation(q - Vec3::Y * 0.03).with_rotation(lean * Quat::from_rotation_y(u(27) * 6.3)).with_scale(Vec3::splat(0.7 + 0.7 * u(28)))));
                        }
                    }
                }
            }
            if n.y > if river.is_some() { 0.93 } else { 0.84 } && rel > 1.2 {
                continue;
            }
            // 人の手が入った所（道、砂利、田、吹き付け）のそばには置かない
            if nets.iter().any(|q| q.distance(Vec3::new(x, y, z)) < 3.4) {
                continue;
            }
            let here = kind(x, z);
            if made(0.4) || made(if pass == 0 { 3.2 } else { 1.8 }) {
                continue;
            }
            let rough = cloud(x, z, 11.0, 71);
            match pass {
                // 崖の面：急な所に、斜面へ貼り付くように埋める
                0 => {
                    if n.y > if out < 16.0 { 0.84 } else { 0.8 } || rel < 0.5 || rough < 0.3 || soil(x, z) > if out < 16.0 { 1.6 } else { 0.55 } {
                        continue;
                    }
                    let k = (u(2) * shapes[0].len() as f32) as usize % shapes[0].len();
                    let s = &shapes[0][k];
                    let wide = 4.5 + 5.5 * u(3) * u(4);
                    let scale = wide / s.size.x.max(s.size.y);
                    if big.iter().any(|(q, r)| q.distance(p) < (r + wide * 0.5) * 0.66) {
                        continue;
                    }
                    let up = (Vec3::Y - n * n.y).normalize_or(Vec3::X);
                    let turn = Quat::from_mat3(&Mat3::from_cols(up.cross(n), up, n)) * Quat::from_rotation_z((u(5) - 0.5) * 0.7);
                    let at = Transform::from_translation(p).with_rotation(turn).with_scale(Vec3::new(scale, scale, scale * 0.95));
                    let item = Item::new(sim, k, at, p, u(6), false, wide * 0.5);
                    if !item.near(&nets) {
                        big.push((p, wide * 0.5));
                        items.push(item);
                    }
                }
                // 大岩：半分ほど土に埋まる。水ぎわと、崖の足元に多い
                1 => {
                    let near = (1.0 - rel / 5.0).clamp(0.0, 1.0);
                    // 平らな草地には転がさない。水ぎわだけ
                    if out > 3.0 && n.y > 0.85 || here == 1 && n.y > 0.8 || u(2) > 0.05 + 0.16 * near + 0.16 * (rough - 0.45).max(0.0) {
                        continue;
                    }
                    let size = 0.7 + 2.4 * u(3) * u(4) + 0.7 * near * u(5);
                    if big.iter().any(|(q, r)| q.distance(p) < r * 0.55 + size * 0.5) {
                        continue;
                    }
                    let k = (u(6) * shapes[1].len() as f32) as usize % shapes[1].len();
                    let s = &shapes[1][k];
                    let scale = size / s.size.max_element();
                    let lean = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y + n * 0.8).normalize());
                    let turn = lean * Quat::from_euler(EulerRot::YXZ, u(7) * 6.3, (u(8) - 0.5) * 0.9, (u(9) - 0.5) * 0.9);
                    big.push((p, size * 0.5));
                    items.push(Item::new(sim, 1000 + k, Transform::from_translation(p + Vec3::Y * s.size.y * scale * 0.12).with_rotation(turn).with_scale(Vec3::splat(scale)), p, u(10), size < 0.9, size * 0.5));
                }
                // 崩れてたまった石と、割れ目の草
                _ => {
                    let scree = cloud(x, z, 6.0, 72);
                    if (out < 3.0 || n.y < 0.86) && u(2) < 0.55 && scree + 0.25 * (1.0 - rel / 6.0).clamp(0.0, 1.0) > 0.42 {
                        let k = (u(3) * SCREE as f32) as usize % SCREE;
                        let turn = Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(u(4) * 6.3);
                        let size = 0.7 + 0.6 * u(5);
                        items.push(Item::new(sim, 2000 + k, Transform::from_translation(p).with_rotation(turn).with_scale(Vec3::splat(size)), p, u(7), true, size));
                    }
                    // 草は、岩の上の縁や土のたまった所に寄り集まる
                    let green = cloud(x, z, 4.5, 73);
                    if rel > 0.9 && green > 0.5 && u(12) < 0.36 {
                        for k in 0..1 + (u(3) * 3.0) as i32 {
                            let v = |c: i32| rnd(gx * 16 + k, gz, 1500 + c);
                            let q = Vec2::new(x + (v(0) - 0.5) * 1.7, z + (v(1) - 0.5) * 1.7);
                            let lean = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y + n.with_y(0.0) * 0.9).normalize());
                            let kind = [0, 4, 2, 4, 1, 3][((cloud(x, z, 5.0, 74) * 0.7 + v(2) * 0.45) * 5.9).clamp(0.0, 5.0) as usize];
                            let at = Transform::from_translation(Vec3::new(q.x, sim.surface(q.x, q.y) - 0.03, q.y)).with_rotation(lean * Quat::from_rotation_y(v(3) * 6.3)).with_scale(Vec3::splat(0.75 + 0.8 * v(4)));
                            weeds.push((kind, at));
                        }
                    }
                }
            }
        }
    }
    (items, weeds)
}

/// 崩れてたまった石のひとまとまりを作る。真ん中ほど込み合い、大きい石は少ない。`least`（m）より小さい石は省く。
fn merge(shapes: &Shapes, kind: usize, least: f32) -> Mesh {
    let (seed, fine) = (kind as i32, kind >= SCREE);
    let (mut pos, mut nor, mut uv, mut uv1, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    for k in 0..if fine { 44 } else { 15 } {
        let v = |c: i32| rnd(seed * 64 + k, c, 1400);
        let s = &shapes[1][(v(3) * shapes[1].len() as f32) as usize % shapes[1].len()];
        let size = if fine { 0.06 + 0.36 * v(2).powi(3) } else { 0.12 + 0.55 * v(2).powi(3) };
        if size < least {
            continue;
        }
        let (r, a) = (1.7 * v(0).powf(0.7), v(1) * 6.3);
        let at = Transform::from_xyz(r * a.cos(), size * 0.1, r * a.sin())
            .with_rotation(Quat::from_euler(EulerRot::YXZ, v(4) * 6.3, v(5) * 6.3, v(6) * 6.3))
            .with_scale(Vec3::splat(size / s.size.max_element()));
        let base = pos.len() as u32;
        for (p, n) in s.pos.iter().zip(&s.nor) {
            pos.push(at.transform_point(*p).to_array());
            nor.push((at.rotation * *n).to_array());
            uv1.push([s.layer, 0.0]);
        }
        uv.extend_from_slice(&s.uv);
        idx.extend(s.idx.iter().map(|k| k + base));
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, uv1)
        .with_inserted_indices(Indices::U32(idx))
}

/// 区画を作り、地形が変わった所の岩を消す。
fn stream(mut commands: Commands, mut bank: ResMut<Bank>, mut sim: ResMut<Sim>, machines: Res<Machines>, forest: Res<Forest>, players: Res<Players>, mission: Res<Mission>, cams: Query<&Transform, With<MainCamera>>, mut meshes: ResMut<Assets<Mesh>>) {
    let b = &mut *bank;
    if b.weeds.is_empty() {
        b.weeds = [0, 1, 2, 3, crate::foliage::TUSSOCK].into_iter().map(|k| { let (m, mat) = forest.weed(k); (m.map(|m| meshes.add(m)), mat) }).collect();
    }
    if b.epoch != sim.epoch {
        b.epoch = sim.epoch;
        b.patches.values_mut().for_each(|p| p.state = State::New);
        b.broken.clear();
    }
    let Some(eye) = cams.iter().next().map(|t| t.translation) else { return };
    // 1コマに少しずつ見直す
    let count = b.patches.len().max(1);
    let look = b.turn;
    b.turn = (b.turn + 2) % count;
    let mut redo: Vec<(i32, i32)> = Vec::new();
    // 網を張った所には、岩を出さない
    let nets: Vec<Vec3> = mission.jobs.iter().flat_map(|j| j.cliff.cols.iter().flat_map(|q| q.pts.iter().copied()).chain(j.cliff.plan.iter().flat_map(|s| [-2.5, 2.5].map(|k| s.p + s.right() * k))).chain(j.old.face())).collect();
    let nets = &nets;
    // 動いている工具の先。大岩に触れたら砕ける
    let tools: Vec<Vec3> = machines.0.iter().filter(|m| m.working > 0.2 || m.moved > 0.0).filter_map(|m| m.contact).collect();
    let spot = |p: Vec3| ((p.x * 10.0) as i32, (p.z * 10.0) as i32);
    for (i, (key, p)) in b.patches.iter_mut().enumerate() {
        let mid = Vec2::new((key.0 as f32 + 0.5) * SIDE, (key.1 as f32 + 0.5) * SIDE);
        let away = mid.distance(eye.xz());
        if away > SIGHT + 40.0 && !p.parts.is_empty() {
            for e in p.parts.drain(..).chain(p.fine.drain(..)) {
                commands.entity(e).despawn();
            }
            p.state = State::New;
        }
        if away > FINE + 45.0 {
            for e in p.fine.drain(..) {
                commands.entity(e).despawn();
            }
        }
        if p.state == State::New {
            if away < SIGHT && redo.len() < 24 {
                redo.push(*key);
            }
        } else if away < FINE + 25.0 && p.fine.is_empty() && !(p.weeds.is_empty() && p.items.iter().all(|i| !i.small)) {
            redo.push(*key);
        } else if i == look || i == look + 1 || (i + look).is_multiple_of(8) && players.0.iter().any(|q| q.pos.xz().distance(mid) < 40.0) || tools.iter().any(|q| q.xz().distance(mid) < SIDE) {
            let at = |v: f32| ((v * 4.0).round().max(0.0) as usize).min(sim.world.terrain.size - 1);
            let nets: Vec<Vec3> = nets.iter().filter(|n| n.xz().distance(mid) < SIDE + 4.0).copied().collect();
            // 崖の裾の石だけは、砂利の上まで転がり出ている
            let same = |q: Vec3, y: f32, out: bool| (sim.surface(q.x, q.z) - y).abs() < 0.3 && !matches!(kind_of(sim.world.terrain.meta[at(q.z) * sim.world.terrain.size + at(q.x)]), 5 | 7..) && (out || kind_of(sim.world.terrain.meta[at(q.z) * sim.world.terrain.size + at(q.x)]) != 4) && !nets.iter().any(|n| n.distance(q) < 3.0);
            let (a, w) = (p.items.len(), p.weeds.len());
            p.items.retain(|i| {
                let hit = i.shape < 2000 && tools.iter().any(|q| q.distance(i.foot) < i.r.min(1.6) + 0.5);
                if hit {
                    b.broken.insert(spot(i.foot));
                }
                !hit && same(i.foot, i.foot.y, i.shape >= 2000 + SCREE) && i.rests(&sim) && !i.near(&nets)
            });
            p.weeds.retain(|(_, t)| same(t.translation, t.translation.y, false));
            if (a, w) != (p.items.len(), p.weeds.len()) {
                p.state = State::Changed;
                redo.push(*key);
            } else if p.state == State::Changed && players.0.iter().all(|q| q.input.eye.xz().distance(mid) > 90.0) {
                // 人が離れて、地形も落ち着いたら、新しい斜面にも石や草がつく
                p.state = State::New;
                redo.push(*key);
            }
        }
    }
    let (shapes, faced, broken) = (&b.shapes, &b.faced, &b.broken);
    let todo: Vec<_> = redo.iter().map(|k| (*k, &b.patches[k])).collect();
    // 置き場所と形は、まとめて並列に作る
    let sim_ = &*sim;
    let made: Vec<_> = bevy::tasks::ComputeTaskPool::get().scope(|s| {
        for (key, p) in todo {
            s.spawn(async move {
                let fresh = p.state != State::Shown;
                let (items, weeds) = if p.state == State::New { let (mut a, w) = plan(sim_, shapes, key, &p.line, nets, faced); a.retain(|i| !broken.contains(&spot(i.foot))); (a, w) } else { (p.items.clone(), p.weeds.clone()) };
                let near = Vec2::new((key.0 as f32 + 0.5) * SIDE, (key.1 as f32 + 0.5) * SIDE).distance(eye.xz()) < FINE + 25.0;
                (key, items, weeds, near, fresh)
            });
        }
    });
    if std::env::var_os("BANK_LOG").is_some() && !made.is_empty() {
        let n = |f: &dyn Fn(&Patch) -> usize| b.patches.values().map(f).sum::<usize>();
        info!("岩場 区画{} 岩{} 細かい石{} 草{} 近く{}", b.patches.len(), n(&|p| p.parts.len() / 3), n(&|p| p.items.iter().filter(|i| i.small).count()), n(&|p| p.weeds.len()), n(&|p| usize::from(!p.fine.is_empty())));
    }
    // 遠い側の形がすっかり現れてから、近い側の形が消える
    let span = |a: f32, b: f32| VisibilityRange { start_margin: if a > 0.0 { a - 5.0..a } else { 0.0..0.0 }, end_margin: b..b + 5.0, use_aabb: false };
    for (key, items, weeds, near, fresh) in made {
        let Some(p) = b.patches.get_mut(&key) else { continue };
        let old: Vec<Entity> = if fresh { p.parts.drain(..).chain(p.fine.drain(..)).collect() } else { std::mem::take(&mut p.fine) };
        for e in old {
            commands.entity(e).despawn();
        }
        if fresh {
            for i in items.iter().filter(|i| !i.small) {
                let (face, s) = (i.shape < 1000, &b.shapes[i.shape / 1000][i.shape % 1000]);
                // 水面の高さ（cm）と、色の濃さを、描く側へ渡す
                let w = p.line.iter().min_by(|a, b| a.0.xz().distance_squared(i.foot.xz()).total_cmp(&b.0.xz().distance_squared(i.foot.xz()))).map_or(0.0, |l| l.0.y);
                let tag = MeshTag::new(((w.max(0.0) * 100.0) as u32) << 8 | (i.tint * 255.0) as u32);
                let k = if face { 1.0 } else { 0.7 };
                for (lod, r) in [span(0.0, 26.0 * k), span(26.0 * k, 85.0 * k), span(85.0 * k, if face { SIGHT } else { SIGHT * 0.4 })].into_iter().enumerate() {
                    p.parts.push(commands.spawn((Mesh3d(s.lods[lod].clone()), MeshMaterial3d(b.mat.clone()), i.at, r, tag.clone(), NotShadowCaster)).id());
                }
                // 影は1段軽い形で落とす
                for (lod, r) in [(1, span(0.0, 30.0 * k)), (2, span(30.0 * k, 80.0 * k))] {
                    p.parts.push(commands.spawn((Mesh3d(s.lods[lod].clone()), MeshMaterial3d(b.mat.clone()), i.at, r, tag.clone(), RenderLayers::layer(SHADOW_LAYER))).id());
                }
            }
        }
        if near {
            // 離れたら軽い形に替える
            const NEAR: f32 = 22.0;
            let two = |far: f32| [span(0.0, NEAR), span(NEAR, far)];
            for i in items.iter().filter(|i| i.small) {
                let tag = MeshTag::new((i.tint * 255.0) as u32);
                let lods = &b.shapes[1][i.shape % 1000 % b.shapes[1].len()].lods;
                for (k, r) in two(FINE).into_iter().enumerate() {
                    let mesh = if i.shape < 2000 { &lods[k + 1] } else { &b.scree[i.shape % 1000][k] };
                    p.fine.push(commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(b.mat.clone()), i.at, r, tag.clone(), NotShadowCaster)).id());
                }
            }
            for (kind, at) in &weeds {
                let (mesh, mat) = &b.weeds[*kind];
                // 現れる距離を株ごとにずらす。同じ距離でそろって出ると、近づいたときに目に付く
                for (k, r) in two(FINE - 8.0 - 22.0 * crate::foliage::rnd((at.translation.x * 16.0) as i32, (at.translation.z * 16.0) as i32, 7)).into_iter().enumerate() {
                    p.fine.push(commands.spawn((Mesh3d(mesh[k].clone()), MeshMaterial3d(mat.clone()), *at, r, NotShadowCaster)).id());
                }
            }
        }
        (p.items, p.weeds) = (items, weeds);
        if p.state == State::New {
            p.state = State::Shown;
        }
    }
    // 人のまわりの大岩を、ぶつかる相手として渡す
    if look % 16 < 2 {
        let by = |c: Vec2, d: f32| players.0.iter().any(|q| q.pos.xz().distance(c) < d);
        let rocks = b.patches.iter().filter(|(k, _)| by(Vec2::new((k.0 as f32 + 0.5) * SIDE, (k.1 as f32 + 0.5) * SIDE), 50.0));
        sim.bypass_change_detection().rocks = rocks.flat_map(|(_, p)| p.items.iter().filter(|i| i.hard()).map(|i| (i.at.translation, i.r * 0.85))).collect();
    }
}
