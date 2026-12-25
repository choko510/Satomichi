//! モデルの読み込みと、里に置くもの（家、電柱、ガードレールなど）。

use crate::lod::{self, Light};
use crate::ground::{GroundLook, GroundMaterials, Uploads, VOL, VOL_STEP};
use crate::sim::Sim;
use crate::sky::{Sky, sun_direction};
use bevy::{
    asset::RenderAssetUsages,
    camera::{primitives::Aabb, visibility::VisibilityRange},
    gltf::{Gltf, GltfMaterial, GltfMesh, GltfNode},
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MeshPipelineKey},
    prelude::*,
    render::render_resource::*,
    shader::ShaderRef,
};
use sim_core::{METER, METER_G};
use std::collections::BTreeMap;

pub type PropMat = ExtendedMaterial<StandardMaterial, PropExt>;

#[derive(ShaderType, Clone, Debug, Default)]
pub struct PropParams {
    kind: Vec4,
    base: Vec4,
    /// 貼る絵の番号、大きさ（m）、質感の種類、絵の色を残す割合
    skin: Vec4,
}
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct PropExt {
    #[uniform(100)]
    params: PropParams,
    #[texture(101, dimension = "3d")]
    #[sampler(102)]
    light: Handle<Image>,
    #[texture(103, sample_type = "float", filterable = false)]
    info: Handle<Image>,
    #[texture(104, dimension = "2d_array")]
    #[sampler(105)]
    tex_a: Handle<Image>,
    #[texture(106, dimension = "2d_array")]
    tex_b: Handle<Image>,
    /// 模型ごとに焼いた、陰、角のすり減り、すき間の汚れ
    #[texture(107)]
    atlas: Handle<Image>,
}

/// 素材の名前から、貼る絵と質感を決める。番号の意味は prop.wesl の `skin`。
fn skin_of(name: &str) -> Vec4 {
    skin_in("", name)
}
/// `file` のモデルの中での質感。動かない物の塗った板は、重機のように泥をかぶらない。
fn skin_in(file: &str, name: &str) -> Vec4 {
    let (layer, size, class, keep) = match name {
        "concrete" | "ash" | "old" | "moss" => (18, 2.2, 1, 0.35),
        "flume" => (18, 2.2, 12, 0.3),
        "stone" => (12, 1.4, 1, 0.3),
        "kawara" => (-1, 1.0, 4, 0.0),
        "cedar_wall" | "plank" | "beam" | "wood" => (15, 1.8, 5, 0.12),
        "plaster" | "cream" => (16, 1.6, 6, 0.0),
        "tin" | "tin_blue" => (-1, 1.0, 9, 0.0),
        "rock" => (0, 0.9, 8, 0.0),
        "white" | "panel" | "blue" | "green" | "aqua" | "stripe" | "cone" if matches!(file, "props" | "site" | "works" | "village" | "oldroad") => (-1, 1.0, 11, 0.0),
        "white" | "persimmon" | "ivory" | "stripe" | "frame" | "cabdark" | "panel" | "blue" | "green" | "aqua" | "cone" | "skin" => (-1, 1.0, 2, 0.0),
        "steel" | "worn" | "galva" | "chrome" | "drum" | "plate" | "rust" | "rib" | "grate" | "sash" | "oil" => (-1, 1.0, 3, 0.0),
        "cabin" | "trim" | "fabric" | "vinyl" | "headliner" | "cloth" | "dash" => (-1, 1.0, 14, 0.0),
        "rubber" | "belt" | "dark" | "seat" => (-1, 1.0, 7, 0.0),
        // どの汚れも付けない
        "glass" => (-1, 1.0, 13, 0.0),
        // 看板や字など、色で読ませるもの
        _ => (-1, 1.0, 10, 0.0),
    };
    Vec4::new(layer as f32, size, class as f32, keep)
}
impl PropExt {
    /// 汚れの強さ（0〜1）を変える。
    pub fn dirt(&mut self, k: f32) {
        self.params.kind.y = k;
    }
}
impl MaterialExtension for PropExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/prop.wesl".into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        d: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // 不透明プロップは深さプリパスで深度を書き終えているので、メインパスでの深度書き込みを省く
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

/// モデルの1部品。
struct PartDef {
    name: String,
    parent: Option<usize>,
    at: Transform,
    prims: Vec<(Handle<Mesh>, Handle<PropMat>, bool, Vec<Light>)>,
    extras: Option<String>,
}

/// 色あせたガードレール。
pub const RAIL: Color = Color::srgb(0.66, 0.67, 0.65);

/// これより遠くでは、影は軽い形だけが落とす（m）。
const FAR_SHADE: f32 = 74.0;

/// 部品の形の、何段目か（0 がもとの形、ほかは `lod.rs` の軽い形）。
#[derive(Component)]
struct Step(usize);

/// 影を落とす部品の、大きさ（m）と真ん中。
#[derive(Component)]
struct Casts(f32, Vec3);

/// 遠くの小さな部品は、影を落とさない。影が見分けられる距離は、部品の大きさに比例する。
/// 村と工事の部品は合わせて数千あり、全部を影の画像へ描くと1コマ約3msかかる。数コマに分けて見直す。
#[allow(clippy::type_complexity)]
fn small_shadows(
    mut commands: Commands,
    cams: Query<&GlobalTransform, With<crate::sky::MainCamera>>,
    fresh: Query<(Entity, &Aabb, &GlobalTransform, Option<&VisibilityRange>, Option<&Step>), (With<MeshMaterial3d<PropMat>>, Without<Casts>, Without<NotShadowCaster>)>,
    all: Query<(Entity, &Casts, &GlobalTransform, Has<NotShadowCaster>)>,
    mut turn: Local<u64>,
) {
    for (e, b, t, r, step) in &fresh {
        // 離れたときだけ現れる軽い形は、遠くの影を受け持つ
        if step.is_none_or(|s| s.0 == 0) && r.is_some_and(|r| r.start_margin.end > 0.0) {
            continue;
        }
        commands.entity(e).try_insert(Casts(t.radius_vec3a(b.half_extents), b.center.into()));
    }
    let Some(eye) = cams.iter().next().map(|c| c.translation()) else { return };
    *turn = (*turn + 1) % 12;
    for (e, r, t, off) in all.iter().filter(|q| q.0.to_bits() % 12 == *turn) {
        // 切り替えの距離に幅を持たせ、行き来してもちらつかせない
        let far = (r.0 * 42.0).clamp(12.0, FAR_SHADE) * if off { 0.92 } else { 1.0 };
        let hide = t.transform_point(r.1).distance(eye) - r.0 > far;
        if hide && !off {
            commands.entity(e).try_insert(NotShadowCaster);
        } else if !hide && off {
            commands.entity(e).try_remove::<NotShadowCaster>();
        }
    }
}

/// 読み込んだモデル。名前（glb の中の根の名前）で呼び出す。
#[derive(Resource, Default)]
pub struct Models {
    defs: BTreeMap<String, Vec<PartDef>>,
}

/// 部品の名前 → エンティティ。
#[derive(Component, Default, Clone)]
pub struct Parts(pub BTreeMap<String, Entity>);

impl Models {
    /// モデルを置く。根のエンティティを返し、部品の一覧は [`Parts`] に入る。
    pub fn spawn(&self, commands: &mut Commands, name: &str, at: Transform) -> Entity {
        let def = &self.defs.get(name).unwrap_or_else(|| panic!("モデル {name} がない"));
        let mut parts = Parts::default();
        let mut ids: Vec<Entity> = Vec::new();
        for (i, p) in def.iter().enumerate() {
            let e = commands.spawn((if i == 0 { at } else { p.at }, Visibility::Inherited)).id();
            for (mesh, mat, glass, light) in &p.prims {
                // ボルトやホースなどの細部は、見分けられる距離だけで描く。影は大きな部品に任せる。
                // 瓦の1枚ずつなどは、離れると軽い形へ入れ替える
                let part = p.name.as_str();
                let reach = if part.starts_with("fine_") {
                    Some((0.0..0.0, 34.0..42.0))
                } else if part.starts_with("near_") {
                    Some((0.0..0.0, 62.0..76.0))
                } else if part.starts_with("far_") {
                    Some((62.0..76.0, 1e6..1e6))
                } else {
                    None
                };
                for (k, (lighter, range)) in lod::spans(reach, light).into_iter().enumerate() {
                    let mut k = commands.spawn((Mesh3d(lighter.unwrap_or(mesh.clone())), MeshMaterial3d(mat.clone()), ChildOf(e), Step(k)));
                    if *glass || part.starts_with("fine_") {
                        k.insert(NotShadowCaster);
                    }
                    if let Some(r) = range {
                        k.insert(r);
                    }
                }
            }
            if let Some(q) = p.parent {
                commands.entity(e).insert(ChildOf(ids[q]));
            }
            ids.push(e);
            parts.0.insert(p.name.clone(), e);
        }
        commands.entity(ids[0]).insert(parts);
        ids[0]
    }
    /// 色と汚れを変えた素材を作る。
    pub fn tinted(&self, name: &str, color: Color, mats: &mut Assets<PropMat>) -> Handle<PropMat> {
        let mut m = mats.get(&self.mesh(name).1).expect("素材").clone();
        m.base.base_color = color;
        m.extension.params.base = color.to_linear().to_vec4();
        m.extension.params.kind.y = 0.7;
        m.extension.params.kind.z = 0.3;
        // 川の石には苔が付く
        m.extension.params.kind.w = f32::from(name == "loose_rock");
        mats.add(m)
    }
    /// 長く雨ざらしになった色。雨だれ、さび、はげが多い。
    pub fn worn(&self, name: &str, color: Color, mats: &mut Assets<PropMat>) -> Handle<PropMat> {
        let h = self.tinted(name, color, mats);
        let mut m = mats.get_mut(&h).expect("素材");
        (m.extension.params.kind.y, m.extension.params.kind.z) = (1.0, 0.75);
        drop(m);
        h
    }
    /// 名前のない素材を作る。`skin` は質感を借りる素材の名前。
    pub fn made(&self, color: Color, metallic: f32, rough: f32, skin: &str, mats: &mut Assets<PropMat>) -> Handle<PropMat> {
        let h = self.tinted("guardpost", color, mats);
        let mut m = mats.get_mut(&h).expect("素材");
        (m.base.metallic, m.base.perceptual_roughness) = (metallic, rough);
        m.extension.params.skin = skin_of(skin);
        drop(m);
        h
    }
    /// 1つのメッシュと素材だけを取り出す（たくさん並べるもの用）。
    pub fn mesh(&self, name: &str) -> (Handle<Mesh>, Handle<PropMat>) {
        let p = &self.defs[name][0].prims[0];
        (p.0.clone(), p.1.clone())
    }
    /// 部品の位置（根からの相対）。
    pub fn point(&self, model: &str, part: &str) -> Transform {
        let def = &self.defs[model];
        let mut i = def.iter().position(|p| p.name == part);
        let mut t = Transform::default();
        while let Some(k) = i {
            if k == 0 {
                break;
            }
            t = def[k].at * t;
            i = def[k].parent;
        }
        t
    }
    /// 部品から根の手前までの、名前と親に対する位置。
    pub fn chain(&self, model: &str, part: &str) -> Vec<(&str, Transform)> {
        let def = &self.defs[model];
        let mut i = def.iter().position(|p| p.name == part);
        let mut out = Vec::new();
        while let Some(k) = i.filter(|k| *k > 0) {
            out.push((def[k].name.as_str(), def[k].at));
            i = def[k].parent;
        }
        out
    }
    pub fn names(&self, model: &str) -> impl Iterator<Item = &str> {
        self.defs[model].iter().map(|p| p.name.as_str())
    }
    /// 灯りの向き（モデルに書いてある）。
    pub fn aim(&self, model: &str, part: &str) -> Vec3 {
        let e = self.defs[model].iter().find(|p| p.name == part).and_then(|p| p.extras.as_deref()).unwrap_or("");
        let v: Vec<f32> = e
            .split(['[', ']', ','])
            .filter_map(|s| s.trim().parse().ok())
            .collect();
        // Blender の向き（y 前、z 上）から直す
        if let [x, y, z] = v[..] { Vec3::new(x, z, -y).normalize() } else { Vec3::NEG_Z }
    }
}

const FILES: [&str; 16] = ["digger", "shovel", "dozer", "paver", "track_shoe", "village", "vehicles", "props", "site", "works", "lift", "roller", "truck", "kei", "slope", "oldroad"];

#[derive(Resource)]
struct Loading(Vec<Handle<Gltf>>);

/// 模型ごとに焼いた絵。並びは [`FILES`]。地形と同じ別のスレッドで読み、そろってから始める。
#[derive(Resource)]
pub struct Atlases(pub Vec<Option<Image>>);

pub fn read_atlases() -> Vec<Option<Image>> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(FILES.map(|_| None));
    std::thread::scope(|s| {
        for _ in 0..5 {
            s.spawn(|| {
                while let Some(f) = FILES.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let img = crate::textures::atlas(f);
                    done.lock().unwrap()[FILES.iter().position(|q| q == f).unwrap()] = img;
                }
            });
        }
    });
    done.into_inner().unwrap().into()
}

/// 光の格子の位置などを、全部の素材に一度に渡すための小さなテクスチャ。
#[derive(Resource)]
pub struct Info(pub Handle<Image>);

pub struct PropsPlugin;
impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<PropMat>::default())
            .add_systems(Update, small_shadows)
            .add_systems(Startup, |mut c: Commands, a: Res<AssetServer>| {
                c.insert_resource(Loading(FILES.map(|f| a.load(format!("models/{f}.glb"))).to_vec()))
            })
            .add_systems(
                Update,
                (load.run_if(not(resource_exists::<Models>)), village.run_if(resource_added::<Models>), send_info).chain(),
            );
    }
}

fn load(
    mut commands: Commands,
    files: Res<Loading>,
    gltfs: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    gmeshes: Res<Assets<GltfMesh>>,
    gmats: Res<Assets<GltfMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<PropMat>>,
    mut images: ResMut<Assets<Image>>,
    ground: Option<Res<GroundMaterials>>,
    server: Res<AssetServer>,
    atlases: Option<ResMut<Atlases>>,
) {
    let (Some(ground), Some(mut atlases)) = (ground, atlases) else { return };
    if !files.0.iter().all(|f| server.is_loaded_with_dependencies(f)) {
        return;
    }
    // 絵のない模型は、2つめの UV を持たないので、これは読まれない
    let blank = images.add(Image::new_fill(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &[255, 0, 0, 255],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    ));
    let info = images.add(Image::new_fill(
        Extent3d { width: 3, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &[0; 16],
        TextureFormat::Rgba32Float,
        RenderAssetUsages::RENDER_WORLD,
    ));
    let mut out = Models::default();
    // 同じ見た目の素材は GLB ファイルをまたいで共有し、バインドグループ切替を減らす。焼いた絵のある模型だけは、その絵の番号で分ける
    type MatKey = ([u32; 4], u32, u32, bool, [u32; 4], [u32; 4], usize);
    let mut shared: BTreeMap<MatKey, Handle<PropMat>> = BTreeMap::new();
    for (no, ((f, file), atlas)) in files.0.iter().zip(FILES).zip(std::mem::take(&mut atlases.0)).enumerate() {
        let own = if atlas.is_some() { no + 1 } else { 0 };
        let atlas = atlas.map_or(blank.clone(), |a| images.add(a));
        let g = gltfs.get(f).expect("モデル");
        let machine = matches!(file, "digger" | "shovel" | "dozer" | "paver" | "track_shoe" | "lift" | "roller");
        let table: BTreeMap<&str, Handle<PropMat>> = g
            .named_materials
            .iter()
            .map(|(n, h)| {
                let m = gmats.get(h).expect("素材");
                let kind = match n.trim_start_matches("sm_") {
                    "window" => 1.0,
                    "lamp" | "screen" | "ui_white" | "ui_green" | "ui_amber" => 2.0,
                    "glass" => 3.0,
                    "red" => 4.0,
                    _ => 0.0,
                };
                let glass = kind == 3.0;
                let short = n.trim_start_matches("sm_");
                // 人が働く場所の道具は、土にまみれている
                let work = matches!(file, "props" | "works" | "site" | "slope");
                // 石積みの石は、どれも同じ石の色にそろえる。苔はシェーダーが、つながった広がりで付ける
                let color = if short == "moss" { Color::linear_rgb(0.27, 0.26, 0.22) } else if short == "ivory" { Color::srgb_u8(196, 188, 166) } else { m.base_color };
                let base_v = color.to_linear().to_vec4();
                let kind_v = Vec4::new(kind, if machine { 1.0 } else if work { 0.85 } else { 0.5 }, if machine { 0.55 } else if work { 0.6 } else { 0.35 }, 0.0);
                let skin_v = skin_in(file, short);
                let key: MatKey = (
                    base_v.to_array().map(f32::to_bits),
                    m.perceptual_roughness.to_bits(),
                    m.metallic.to_bits(),
                    glass,
                    kind_v.to_array().map(f32::to_bits),
                    skin_v.to_array().map(f32::to_bits),
                    own,
                );
                let handle = shared
                    .entry(key)
                    .or_insert_with(|| {
                        mats.add(PropMat {
                            base: StandardMaterial {
                                base_color: color,
                                perceptual_roughness: m.perceptual_roughness,
                                metallic: m.metallic,
                                alpha_mode: if glass { AlphaMode::Blend } else { AlphaMode::Opaque },
                                cull_mode: if glass { None } else { Some(Face::Back) },
                                ..default()
                            },
                            extension: PropExt {
                                params: PropParams { kind: kind_v, base: base_v, skin: skin_v },
                                light: ground.light.clone(),
                                info: info.clone(),
                                tex_a: ground.tex_a.clone(),
                                tex_b: ground.tex_b.clone(),
                                atlas: atlas.clone(),
                            },
                        })
                    })
                    .clone();
                (&**n, handle)
            })
            .collect();
        let name_of = |h: &Handle<GltfMaterial>| g.named_materials.iter().find(|(_, v)| *v == h).map(|(n, _)| &**n);
        // 親子をたどって、根から順に並べる
        let child: Vec<_> = nodes_of(g, &nodes).iter().flat_map(|n| n.1.children.iter().map(|c| c.id())).collect();
        for (h, n) in nodes_of(g, &nodes) {
            if child.contains(&h) {
                continue;
            }
            let mut list = Vec::new();
            let mut stack = vec![(n, None)];
            while let Some((n, parent)) = stack.pop() {
                let prims = n
                    .mesh
                    .as_ref()
                    .and_then(|m| gmeshes.get(m))
                    .map(|m| {
                        m.primitives
                            .iter()
                            .map(|p| {
                                let k = p.material.as_ref().and_then(name_of).unwrap_or("");
                                (p.mesh.clone(), table[k].clone(), k.ends_with("glass"), vec![])
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let i = list.len();
                list.push(PartDef {
                    // Blender が付ける .001 は取る
                    name: n.name.split('.').next().unwrap_or("").into(),
                    parent,
                    at: n.transform,
                    prims,
                    extras: n.extras.as_ref().map(|e| e.value.clone()),
                });
                stack.extend(n.children.iter().filter_map(|c| nodes.get(c)).map(|c| (c, Some(i))));
            }
            out.defs.insert(list[0].name.clone(), list);
        }
    }
    // ガードレールは、長く雨ざらしの色と質感にする。同じ「白」でも、看板はきれいなまま
    for (_, p) in out.defs.iter_mut().filter(|(n, _)| n.starts_with("guardpost")).flat_map(|(n, d)| d.iter_mut().map(move |p| (n, p))) {
        for q in &mut p.prims {
            let Some(mut m) = mats.get(&q.1).filter(|m| m.extension.params.skin.z == 11.0).cloned() else { continue };
            m.base.base_color = RAIL;
            m.extension.params.base = RAIL.to_linear().to_vec4();
            m.extension.params.skin.z = 15.0;
            q.1 = mats.add(m);
        }
    }
    // 軽い形は、並列にまとめて作る
    let t = std::time::Instant::now();
    let mut kinds: Vec<Handle<Mesh>> = out.defs.values().flatten().flat_map(|p| p.prims.iter().map(|p| p.0.clone())).collect();
    kinds.sort_by_key(|h| h.id());
    kinds.dedup();
    kinds.sort_by_key(|h| std::cmp::Reverse(meshes.get(h).map_or(0, |m| m.count_vertices())));
    let all = &*meshes;
    let made = bevy::tasks::ComputeTaskPool::get().scope(|s| {
        for h in &kinds {
            s.spawn(async move { (h.id(), all.get(h).map(lod::lighter).unwrap_or_default()) });
        }
    });
    let made: BTreeMap<AssetId<Mesh>, Vec<Light>> = made.into_iter().map(|(h, l)| (h, l.into_iter().map(|(m, from)| Light { mesh: meshes.add(m), from }).collect())).collect();
    for p in out.defs.values_mut().flatten().flat_map(|p| &mut p.prims) {
        p.3 = made.get(&p.0.id()).cloned().unwrap_or_default();
    }
    info!("離れて見る形 {:.2}秒", t.elapsed().as_secs_f32());
    commands.insert_resource(Info(info));
    commands.insert_resource(out);
    commands.remove_resource::<Loading>();
}

fn nodes_of<'a>(g: &Gltf, nodes: &'a Assets<GltfNode>) -> Vec<(AssetId<GltfNode>, &'a GltfNode)> {
    g.nodes.iter().filter_map(|h| Some((h.id(), nodes.get(h)?))).collect()
}

/// 窓の明かりなどの、里の様子。
#[derive(Resource, Default)]
pub struct VillageLight {
    /// 灯っている窓の割合の上限（開通すると増える）
    pub life: f32,
}

fn send_info(
    info: Option<Res<Info>>,
    look: Res<GroundLook>,
    sky: Res<Sky>,
    life: Option<Res<VillageLight>>,
    cams: Query<&Transform, With<crate::sky::MainCamera>>,
    machines: Option<Res<crate::machines::Machines>>,
    mut up: ResMut<Uploads>,
    mut last: Local<[f32; 12]>,
) {
    let Some(info) = info else { return };
    let dusk = 1.0 - crate::cavelight::smooth(0.0, 0.16, sun_direction(sky.hour).y);
    let o = look.vol_origin;
    // 目が、どれかの運転席の中にあるか。窓ガラスの映り込みを変える
    let seated = cams.iter().any(|c| {
        machines.iter().flat_map(|m| &m.0).any(|m| {
            let (q, b) = (m.pose.rot().inverse() * (c.translation - m.pose.pos), m.kind.body());
            q.x.abs() < b.x + 0.1 && q.z.abs() < b.y && q.y > 0.5 && q.y < 3.2
        })
    });
    let v = [o.x, o.y, o.z, look.sky_lux, dusk * life.map_or(0.35, |l| l.life), look.rain, VOL[0] as f32 * VOL_STEP, VOL[1] as f32 * VOL_STEP, seated as u8 as f32, 0.0, 0.0, 0.0];
    if *last != v {
        *last = v;
        up.push(&info.0, [0; 3], [3, 1, 1], 48, v.iter().flat_map(|f| f.to_le_bytes()).collect());
    }
}

/// 里の建物と、道沿いの小物を置く。
fn village(
    mut commands: Commands,
    models: Res<Models>,
    sim: Option<Res<Sim>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let Some(sim) = sim else { return };
    let m = |v: i64| v as f32 / METER_G as f32;
    let at = |x: f32, z: f32, yaw: f32| Transform::from_xyz(x, sim.surface(x, z), z).with_rotation(Quat::from_rotation_y(yaw));
    // 遠くの家の影：屋根は軽い形が、壁はこの箱が落とす
    let walls = crate::sim::HOUSE.map(|[w, d]| meshes.add(Cuboid::new(w * 1.9, 2.8, d * 1.9)));
    let shade = mats.add(StandardMaterial::default());
    let mut turn = [0; 3];
    for h in &sim.feat.houses {
        let (x, z) = (h.x as f32 / METER_G as f32, h.z as f32 / METER_G as f32);
        let yaw = h.yaw as f32 / 256.0 * std::f32::consts::TAU;
        // 同じ大きさの家にも2つの形があり、交互に建てる
        let n = &mut turn[h.kind as usize];
        *n += 1;
        models.spawn(&mut commands, &format!("house_{}{}", h.kind, if *n % 2 == 0 { "b" } else { "" }), at(x, z, yaw));
        commands.spawn((
            Mesh3d(walls[h.kind as usize].clone()),
            MeshMaterial3d(shade.clone()),
            at(x, z, yaw) * Transform::from_xyz(0.0, 1.4, 0.0),
            VisibilityRange { start_margin: FAR_SHADE - 14.0..FAR_SHADE - 8.0, end_margin: 1e6..1e6, use_aabb: false },
            bevy::camera::visibility::RenderLayers::layer(crate::foliage::SHADOW_LAYER),
        ));
        let f = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
        let r = f.cross(Vec3::Y);
        if h.kind != 2 && (h.x / 1024) % 2 == 0 {
            let p = Vec3::new(x, 0.0, z) + f * 7.6 + r * 3.4;
            models.spawn(&mut commands, "kei", at(p.x, p.z, yaw + 1.3));
        }
    }
    let road = |i: usize| -> Vec<Vec3> {
        sim.feat.roads[i].points.iter().map(|p| Vec3::new(m(p[0]), p[2] as f32 / METER as f32, m(p[1]))).collect()
    };
    let edge = sim.world.terrain.size as f32 / 4.0 - 3.0;
    // 道沿いを一定の間隔で歩き、横に物を置く
    let walk = |line: &[Vec3], gap: f32, side: f32, f: &mut dyn FnMut(usize, Vec3, Vec3)| {
        let (mut left, mut n) = (gap * 0.5, 0);
        for w in line.windows(2) {
            let d = w[1] - w[0];
            let l = d.with_y(0.0).length();
            let dir = (d.with_y(0.0) / l.max(0.01)).normalize_or(Vec3::X);
            let mut t = left;
            while t < l {
                let p = w[0] + d * (t / l) + Vec3::new(-dir.z, 0.0, dir.x) * side;
                let inside = p.x > 3.0 && p.z > 3.0 && p.x < edge && p.z < edge;
                if inside {
                    f(n, p, dir);
                }
                n += 1;
                t += gap;
            }
            left = t - l;
        }
    };
    let main = road(0);
    // 山側に電柱
    let mut poles: Vec<Vec<Transform>> = Vec::new();
    for (i, side) in [(0, -5.2), (2, -4.4)] {
        let mut row = Vec::new();
        walk(&road(i), 34.0, side, &mut |_, mut p, d| {
            // 分かれ道の口や用水路に立たないよう、道に沿ってずらす
            let on_road = |p: Vec3| {
                let at = [p.x, p.z].map(|v| (v * 1024.0) as i64);
                if sim.feat.canals.iter().any(|c| c.near(at, 1500).is_some()) {
                    return true;
                }
                sim.feat.roads.iter().enumerate().filter(|(k, _)| *k != i).any(|(_, r)| {
                    let half = r.half as f32 / 1024.0 + 1.0;
                    r.points.windows(2).any(|w| {
                        let (a, b) = (crate::sim::feature_point(w[0]).xz(), crate::sim::feature_point(w[1]).xz());
                        let t = ((p.xz() - a).dot(b - a) / (b - a).length_squared().max(1e-3)).clamp(0.0, 1.0);
                        p.xz().distance(a.lerp(b, t)) < half
                    })
                })
            };
            if let Some(q) = [0.0, 3.0, -3.0, 6.0, -6.0, 9.0, -9.0, 12.0, -12.0].map(|s| p + d * s).into_iter().find(|q| !on_road(*q)) {
                p = q;
            }
            let t = Transform::from_xyz(p.x, sim.surface(p.x, p.z), p.z).looking_to(d, Vec3::Y);
            models.spawn(&mut commands, "pole", t);
            row.push(t);
        });
        poles.push(row);
    }
    let wire = mats.add(StandardMaterial { base_color: Color::srgb(0.05, 0.05, 0.055), perceptual_roughness: 0.6, ..default() });
    for row in poles.iter().filter(|r| r.len() > 1) {
        // 細い線の影は、影の画像の細かさでは出せずにちらつくので付けない
        commands.spawn((Mesh3d(meshes.add(wires(row))), MeshMaterial3d(wire.clone()), NotShadowCaster));
    }
    let put = |c: &mut Commands, name: &str, line: &[Vec3], k: usize, side: f32, face: f32| {
        let (a, b) = (line[k], line[k + 1]);
        let d = (b - a).with_y(0.0).normalize();
        let p = a + Vec3::new(-d.z, 0.0, d.x) * side;
        models.spawn(c, name, at(p.x, p.z, f32::atan2(-d.x, -d.z) + face));
    };
    let v = road(2);
    use std::f32::consts::{FRAC_PI_2, PI};
    put(&mut commands, "busstop", &v, 26, -4.6, -FRAC_PI_2);
    put(&mut commands, "mirror", &v, 17, 3.6, PI);
    put(&mut commands, "sign_curve", &v, 12, -3.4, PI);
    put(&mut commands, "shrine", &v, 9, 9.0, FRAC_PI_2);
    let k = main.iter().position(|p| p.z > 727.0).unwrap_or(1);
    put(&mut commands, "sign_guide", &main, k, -4.2, PI);
}

/// 電線。電柱の碍子（がいし）のあいだに、たるんだ線を張る。
fn wires(row: &[Transform]) -> Mesh {
    /// 碍子の位置（電柱のモデルの座標）
    const PINS: [[f32; 2]; 6] = [[-0.8, 9.3], [0.15, 9.3], [0.8, 9.3], [-0.6, 8.5], [0.15, 8.5], [0.6, 8.5]];
    const N: usize = 14;
    /// 実物（直径約1cm）より太い。細いままだと、少し離れただけで1画素に届かず消える
    const R: f32 = 0.024;
    let (mut pos, mut nor, mut idx) = (Vec::<Vec3>::new(), Vec::<Vec3>::new(), Vec::<u32>::new());
    for w in row.windows(2) {
        for [x, y] in PINS {
            let q = Vec3::new(x, y, -0.13);
            let (a, b) = (w[0].transform_point(q), w[1].transform_point(q));
            let d = (b - a).normalize_or(Vec3::X);
            let r = d.cross(Vec3::Y).normalize_or(Vec3::X);
            // 下の低圧線のほうが、わずかに深くたるむ
            let sag = a.distance(b).powi(2) * if y > 9.0 { 0.00042 } else { 0.00052 };
            let base = pos.len() as u32;
            for i in 0..=N {
                let t = i as f32 / N as f32;
                let c = a.lerp(b, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t);
                for k in 0..3 {
                    let n = Quat::from_axis_angle(d, k as f32 * std::f32::consts::TAU / 3.0) * r;
                    pos.push(c + n * R);
                    nor.push(n);
                }
            }
            for i in 0..N as u32 {
                for k in 0..3 {
                    let (p, q) = (base + i * 3 + k, base + i * 3 + (k + 1) % 3);
                    idx.extend([p, q, p + 3, q, q + 3, p + 3]);
                }
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_indices(Indices::U32(idx))
}
