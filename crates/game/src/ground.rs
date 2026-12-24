//! 地表の描画。
//!
//! 高さと土の種類を2枚のテクスチャに置き、変わったタイルだけを書き直す。
//! 形は頂点シェーダーで作るので、土が動いてもメッシュは作り直さない。

use crate::sim::Sim;
use crate::textures;
use bevy::{
    asset::RenderAssetUsages,
    camera::{primitives::Aabb, visibility::NoAutoAabb},
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MeshPipelineKey},
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems, render_asset::RenderAssets, render_resource::*,
        renderer::RenderQueue, texture::GpuImage,
    },
    shader::ShaderRef,
};
use sim_core::worldgen::{MACRO_N, MACRO_ORIGIN, MACRO_STEP};
use sim_core::{METER, METER_G, TILE, geology, soil};
use std::collections::{BTreeMap, BTreeSet};

pub type GroundMat = ExtendedMaterial<StandardMaterial, GroundExt>;

/// 詳しさの違う区画の1辺（マス数）。
const PATCH: usize = 64;
/// いちばん細かい区画の大きさ（m）。
const LOD0: f32 = 16.0;
/// 坑内の光の格子。
pub const VOL: [u32; 3] = [96, 40, 96];
pub const VOL_STEP: f32 = 0.75;
/// 白線の表の、1マスの大きさ（バイト）
pub const LINES: u32 = 8;
/// 遊ぶ範囲の外で、木を1本ずつ植える幅（m）。その先は山肌の模様で表す。
pub const OUTER: f32 = 400.0;
/// その外側で、まばらで大きい板の木を植える幅（m）。稜線に木の形が出る
pub const FAR: f32 = 950.0;

pub struct GroundPlugin;
impl Plugin for GroundPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<GroundMat>::default())
            .init_resource::<HoleMask>()
            .init_resource::<Sprayed>()
            .init_resource::<Uploads>()
            .init_resource::<GroundLook>()
            .add_systems(Update, update_params)
            .add_systems(PostUpdate, (upload_dirty, select_patches).chain().before(crate::voxels::update_voxels).run_if(resource_exists::<Sim>));
        let r = app.sub_app_mut(RenderApp);
        r.init_resource::<Uploads>()
            .add_systems(ExtractSchedule, extract_uploads)
            .add_systems(Render, write_uploads.in_set(RenderSystems::PrepareResources));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Mode {
    /// ハイトマップの地表
    #[default]
    Height,
    /// 坑口の穴を抜く地表
    Holed,
    /// ボクセルの面
    Voxel,
    /// 遠くの山
    Macro,
    /// 覆工や法枠のコンクリート
    Lining,
}

#[derive(ShaderType, Clone, Debug, Default)]
pub struct GroundParams {
    pub vol_origin: Vec4,
    pub vol_size: Vec4,
    pub fault: Vec4,
    pub strata: Vec4,
    pub cursor: Vec4,
    /// 光の線：重機の位置と、点いているか
    pub laser: Vec4,
    /// 光の線：前の向きと、届く距離
    pub laser_dir: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(Mode)]
pub struct GroundExt {
    #[uniform(100)]
    pub params: GroundParams,
    #[texture(101, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub heights: Handle<Image>,
    #[texture(102, sample_type = "u_int", visibility(vertex, fragment))]
    pub cells: Handle<Image>,
    #[texture(103, dimension = "2d_array")]
    #[sampler(104)]
    pub tex_a: Handle<Image>,
    #[texture(105, dimension = "2d_array")]
    pub tex_b: Handle<Image>,
    #[texture(106, sample_type = "float", filterable = false)]
    pub warp: Handle<Image>,
    #[texture(107, sample_type = "u_int")]
    pub layers: Handle<Image>,
    #[texture(108, dimension = "3d")]
    #[sampler(109)]
    pub light: Handle<Image>,
    #[texture(110, sample_type = "u_int")]
    pub holes: Handle<Image>,
    /// 道の白線を引くための表（works.rs の LineMap）
    #[texture(111, sample_type = "float", filterable = false)]
    pub lines: Handle<Image>,
    /// 履帯の跡（tracks.rs）
    #[texture(112, sample_type = "float", filterable = false)]
    pub tracks: Handle<Image>,
    /// 直前のコマから、地表が上がった高さ（m）。動きの情報（モーションベクター）に使う
    #[texture(113, sample_type = "float", filterable = false, visibility(vertex))]
    pub moved: Handle<Image>,
    /// 地表の3次Bスプライン勾配（-sx*4, -sz*4）。16タップ法線計算を1タップにする
    #[texture(114)]
    pub normals: Handle<Image>,
    /// セル補助情報（R = 5x5吹き付けガウスぼかし、G = 周囲3x3均一かつ吹き付け境界外フラグ）
    #[texture(115)]
    pub cell_aux: Handle<Image>,
    pub mode: Mode,
}

impl From<&GroundExt> for Mode {
    fn from(e: &GroundExt) -> Self {
        e.mode
    }
}

const SHADER: &str = "shaders/ground.wesl";

impl MaterialExtension for GroundExt {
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
    fn specialize(
        _: &MaterialExtensionPipeline,
        d: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let defs: &[&str] = match key.bind_group_data {
            Mode::Height => &["HEIGHTMAP"],
            Mode::Holed => &["HEIGHTMAP", "HOLED"],
            Mode::Voxel => &[],
            Mode::Macro => &["MACRO"],
            Mode::Lining => &["LINING"],
        };
        for s in defs {
            d.vertex.shader_defs.push((*s).into());
            if let Some(f) = &mut d.fragment {
                f.shader_defs.push((*s).into());
            }
        }
        // 深さプリパス済みのメインパスでは一致する画素だけを塗り、深度書き込みも省く
        let prepass = d.vertex.shader_defs.contains(&"PREPASS_PIPELINE".into());
        if !prepass
            && key.mesh_key.contains(MeshPipelineKey::DEPTH_PREPASS)
            && let Some(ds) = &mut d.depth_stencil
            && ds.depth_write_enabled == Some(true)
        {
            ds.depth_compare = Some(CompareFunction::Equal);
            ds.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

#[derive(Resource)]
pub struct GroundMaterials {
    pub height: Handle<GroundMat>,
    pub holed: Handle<GroundMat>,
    pub voxel: Handle<GroundMat>,
    pub distant: Handle<GroundMat>,
    pub lining: Handle<GroundMat>,
    pub lines: Handle<Image>,
    pub tracks: Handle<Image>,
    pub heights: Handle<Image>,
    pub cells: Handle<Image>,
    normals: Handle<Image>,
    cell_aux: Handle<Image>,
    moved: Handle<Image>,
    holes: Handle<Image>,
    pub light: Handle<Image>,
    pub tex_a: Handle<Image>,
    pub tex_b: Handle<Image>,
    patch: Handle<Mesh>,
}

/// 新しくできた、地表に穴のある列（8m四方）。
#[derive(Resource, Default)]
pub struct HoleMask(pub Vec<[i16; 2]>);

/// 工事で吹き付けたマスと、そのときの高さ。土がかぶったり削れたりしたら、もとの見た目に戻る。
#[derive(Resource, Default)]
pub struct Sprayed {
    pub epoch: u32,
    cells: BTreeMap<u32, i32>,
    tiles: BTreeSet<usize>,
}
impl Sprayed {
    pub fn new(epoch: u32) -> Self {
        Self { epoch, ..default() }
    }
    pub fn add(&mut self, i: usize, t: &sim_core::Terrain) {
        if self.cells.insert(i as u32, t.height(i)).is_none() {
            self.tiles.insert(i / t.size / TILE * t.tiles() + i % t.size / TILE);
        }
    }
}

/// 見た目だけの設定。計算には戻さない。
#[derive(Resource, Default)]
pub struct GroundLook {
    pub rain: f32,
    /// 工具の照準（位置と半径）。半径 0 で消える
    pub cursor: Vec4,
    /// トンネルの形の光の線（位置と点灯、向きと距離）
    pub laser: [Vec4; 2],
    /// 坑内の光の格子の始まり
    pub vol_origin: Vec3,
    /// 空の明るさ（lux）
    pub sky_lux: f32,
}

struct Upload {
    image: AssetId<Image>,
    origin: [u32; 3],
    size: [u32; 3],
    bytes_per_row: u32,
    data: Vec<u8>,
}

/// GPUのテクスチャへの部分的な書き込み。
#[derive(Resource, Default)]
pub struct Uploads(Vec<Upload>);

impl Uploads {
    pub fn push(&mut self, image: &Handle<Image>, origin: [u32; 3], size: [u32; 3], bytes_per_row: u32, data: Vec<u8>) {
        self.0.push(Upload { image: image.id(), origin, size, bytes_per_row, data });
    }
}

fn extract_uploads(mut main: ResMut<MainWorld>, mut out: ResMut<Uploads>) {
    out.0.append(&mut main.resource_mut::<Uploads>().0);
}

fn write_uploads(mut up: ResMut<Uploads>, images: Res<RenderAssets<GpuImage>>, queue: Res<RenderQueue>) {
    // まだGPU側に無いテクスチャの分は、次のフレームまで残す
    up.0.retain(|u| {
        let Some(img) = images.get(u.image) else { return true };
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &img.texture,
                mip_level: 0,
                origin: Origin3d { x: u.origin[0], y: u.origin[1], z: u.origin[2] },
                aspect: TextureAspect::All,
            },
            &u.data,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(u.bytes_per_row), rows_per_image: Some(u.size[1]) },
            Extent3d { width: u.size[0], height: u.size[1], depth_or_array_layers: u.size[2] },
        );
        false
    });
}

fn data_image(w: usize, h: usize, format: TextureFormat, data: Vec<u8>) -> Image {
    Image::new(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        format,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn linear_data_image(w: usize, h: usize, format: TextureFormat, data: Vec<u8>) -> Image {
    let mut img = data_image(w, h, format, data);
    img.sampler = bevy::image::ImageSampler::linear();
    img
}

/// 指定範囲の3次Bスプライン地表勾配（-sx*4, -sz*4）を Rg16Float バイト列に焼く。
fn bake_normals(heights_m: &[f32], n: usize, x0: usize, z0: usize, w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h * 4);
    let m = (n - 1) as isize;
    let at = |x: isize, z: isize| heights_m[z.clamp(0, m) as usize * n + x.clamp(0, m) as usize];
    for dz in 0..h {
        let z = (z0 + dz) as isize;
        for dx in 0..w {
            let x = (x0 + dx) as isize;
            let sx = ((at(x + 1, z - 1) - at(x - 1, z - 1))
                + 4.0 * (at(x + 1, z) - at(x - 1, z))
                + (at(x + 1, z + 1) - at(x - 1, z + 1)))
                * (1.0 / 12.0);
            let sz = ((at(x - 1, z + 1) - at(x - 1, z - 1))
                + 4.0 * (at(x, z + 1) - at(x, z - 1))
                + (at(x + 1, z + 1) - at(x + 1, z - 1)))
                * (1.0 / 12.0);
            out.extend(half(-sx * 4.0).to_le_bytes());
            out.extend(half(-sz * 4.0).to_le_bytes());
        }
    }
    out
}

/// 指定範囲のセル補助情報（Rg8Unorm）を焼く。
/// R = 5x5 ガウスぼかし吹き付け割合（0..255）、G = 3x3 完全一致かつ吹き付け境界外なら 255。
fn bake_cell_aux(cells: &[u8], n: usize, x0: usize, z0: usize, w: usize, h: usize) -> Vec<u8> {
    let mut gw = [0.0f32; 25];
    let mut gsum = 0.0f32;
    for dz in -2i32..=2 {
        for dx in -2i32..=2 {
            let q = (-((dx * dx + dz * dz) as f32) * 0.42).exp();
            gw[((dz + 2) * 5 + (dx + 2)) as usize] = q;
            gsum += q;
        }
    }
    for q in &mut gw {
        *q /= gsum;
    }
    let mut out = Vec::with_capacity(w * h * 2);
    let m = (n - 1) as isize;
    let idx = |x: isize, z: isize| (z.clamp(0, m) as usize * n + x.clamp(0, m) as usize) * 4;
    for dz in 0..h {
        let z = (z0 + dz) as isize;
        for dx in 0..w {
            let x = (x0 + dx) as isize;
            let ci = idx(x, z);
            let center = [cells[ci], cells[ci + 1], cells[ci + 2], cells[ci + 3]];
            let mut same3 = true;
            'c3: for oz in -1isize..=1 {
                for ox in -1isize..=1 {
                    let k = idx(x + ox, z + oz);
                    if cells[k..k + 4] != center {
                        same3 = false;
                        break 'c3;
                    }
                }
            }
            let mut spray_cnt = 0u8;
            let mut spray_w = 0.0f32;
            for oz in -2isize..=2 {
                for ox in -2isize..=2 {
                    let k = idx(x + ox, z + oz);
                    if cells[k] == FACED {
                        spray_cnt += 1;
                        spray_w += gw[((oz + 2) * 5 + (ox + 2)) as usize];
                    }
                }
            }
            let r = if spray_cnt == 0 {
                0
            } else if spray_cnt == 25 {
                255
            } else {
                (spray_w * 255.0 + 0.5).clamp(1.0, 254.0) as u8
            };
            let g = if same3 && (spray_cnt == 0 || spray_cnt == 25) { 255 } else { 0 };
            out.push(r);
            out.push(g);
        }
    }
    out
}

/// 土の種類の代わりに使う番号。岩が見えているところ
const ROCK: u8 = 8;

/// コンクリートを吹き付けた面。掘ったり土が積もったりして高さが変わると、ただの岩や土に戻る
const FACED: u8 = 9;

fn cell_bytes(t: &sim_core::Terrain, i: usize, faced: Option<i32>) -> [u8; 4] {
    let m = t.meta[i];
    if faced.is_some_and(|h| (t.height(i) - h).abs() < METER / 4) {
        return [FACED, 70, 255, 0];
    }
    // 土が 1cm に満たないところは岩に見せる
    let kind = if t.soil[i] < METER as u32 / 100 { ROCK } else { soil::kind_of(m) };
    [kind, soil::moisture_of(m), soil::compaction_of(m), soil::fresh_of(m)]
}

fn height_m(t: &sim_core::Terrain, i: usize) -> f32 {
    t.height(i) as f32 / METER as f32
}

/// 草の生える所の表。1つの値は 4m 四方で、中身は [`foliage::sprouts`](crate::foliage::sprouts) の印。
/// 株の根元は境目のマスにも立つので、手前の列、手前の行、角のマスだけの値も別に持つ：[全体, 列, 行, 角]
#[derive(Resource, Clone)]
pub struct Growth {
    /// 1辺の数
    n: usize,
    at: Vec<[u8; 4]>,
    /// むらの模様で決まる、生えうる草。地形が変わっても変わらない
    may: Vec<u8>,
    /// 変わるたびに増える
    pub rev: u32,
}
impl Growth {
    const SIDE: usize = 16;
    /// `cell(x, z)` は、そのマスの [`cell_bytes`]。
    fn block(cell: impl Fn(usize, usize) -> [u8; 4]) -> [u8; 4] {
        let mut m = [0; 4];
        for (z, x) in (0..Self::SIDE).flat_map(|z| (0..Self::SIDE).map(move |x| (z, x))) {
            let k = crate::foliage::sprouts(cell(x, z));
            m[0] |= k;
            m[1] |= if x == 0 { k } else { 0 };
            m[2] |= if z == 0 { k } else { 0 };
            m[3] |= if x + z == 0 { k } else { 0 };
        }
        m
    }
    /// `size` マス四方の、[`cell_bytes`] を並べた表から作る。
    fn new(cells: &[u8], size: usize) -> Self {
        let n = size / Self::SIDE;
        let at = (0..n * n)
            .map(|b| {
                Self::block(|x, z| {
                    let i = ((b / n * Self::SIDE + z) * size + b % n * Self::SIDE + x) * 4;
                    [cells[i], cells[i + 1], cells[i + 2], cells[i + 3]]
                })
            })
            .collect();
        let may = std::thread::scope(|s| {
            let part = n.div_ceil(6);
            let jobs: Vec<_> = (0..n).step_by(part).map(|a| s.spawn(move || (a * n..(a + part).min(n) * n).map(|b| crate::foliage::patchy(b % n, b / n)).collect::<Vec<_>>())).collect();
            jobs.into_iter().flat_map(|j| j.join().expect("草の表")).collect()
        });
        Self { n, at, may, rev: 0 }
    }
    /// タイル（8m 四方）が変わった。`c` は、その [`cell_bytes`] の並び。
    fn renew(&mut self, tx: usize, tz: usize, c: &[u8]) {
        for (bz, bx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let m = Self::block(|x, z| {
                let i = ((bz * Self::SIDE + z) * TILE + bx * Self::SIDE + x) * 4;
                [c[i], c[i + 1], c[i + 2], c[i + 3]]
            });
            let k = (tz * 2 + bz) * self.n + tx * 2 + bx;
            if self.at[k] != m {
                self.at[k] = m;
                self.rev += 1;
            }
        }
    }
    /// 4m 四方の区画（x, z）に送る草の組（[`foliage::grown`](crate::foliage::grown)）。
    pub fn get(&self, x: usize, z: usize) -> u8 {
        let g = |x: usize, z: usize, k: usize| if x < self.n && z < self.n { self.at[z * self.n + x][k] } else { 0 };
        if x >= self.n || z >= self.n {
            return 0;
        }
        crate::foliage::grown(g(x, z, 0) | g(x + 1, z, 1) | g(x, z + 1, 2) | g(x + 1, z + 1, 3), self.may[z * self.n + x])
    }
}

/// 地面を描くための表。時間がかかるので、画面とは別のスレッドで作る。
pub struct Prepared {
    heights: Vec<u8>,
    heights_m: Vec<f32>,
    normals: Vec<u8>,
    cells: Vec<u8>,
    cell_aux: Vec<u8>,
    growth: Growth,
    lines: Vec<u8>,
    faced: Vec<bool>,
    range: Vec<[f32; 2]>,
    distant: Vec<Mesh>,
}
impl Prepared {
    pub fn new(sim: &Sim) -> Self {
        let t = &sim.world.terrain;
        let (n, tiles) = (t.size, t.tiles());
        let faced = crate::works::facing(sim);
        let ((heights, heights_m, normals), (growth, cells, cell_aux), lines, distant) = std::thread::scope(|s| {
            let heights = s.spawn(|| {
                let hm: Vec<f32> = (0..n * n).map(|i| height_m(t, i)).collect();
                let hb: Vec<u8> = hm.iter().flat_map(|v| v.to_le_bytes()).collect();
                let nor = bake_normals(&hm, n, 0, 0, n, n);
                (hb, hm, nor)
            });
            let cells = s.spawn(|| {
                let c: Vec<u8> = (0..n * n).flat_map(|i| cell_bytes(t, i, faced[i].then(|| sim.base.height(i)))).collect();
                let aux = bake_cell_aux(&c, n, 0, 0, n, n);
                (Growth::new(&c, n), c, aux)
            });
            let lines = s.spawn(|| crate::works::LineMap::whole(sim));
            let distant = macro_meshes(sim);
            let why = "地面の表";
            (heights.join().expect(why), cells.join().expect(why), lines.join().expect(why), distant)
        });
        let range = (0..tiles * tiles).map(|i| tile_range(t, i % tiles, i / tiles)).collect();
        Self { heights, heights_m, normals, cells, cell_aux, growth, lines, faced, range, distant }
    }
}

/// 地面の素材とテクスチャを用意する。
pub fn setup(
    commands: &mut Commands,
    sim: &Sim,
    look: Prepared,
    baked: [Vec<u8>; 2],
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<GroundMat>,
) {
    let t = &sim.world.terrain;
    let n = t.size;
    let Prepared { heights, heights_m, normals, cells, cell_aux, growth, lines, faced, range, distant } = look;
    let cells_cache = cells.clone();
    let g = &sim.world.geology;
    let gm = |v: i32| v as f32 / METER_G as f32;
    let warp: Vec<u8> = g.warp.iter().flat_map(|v| gm(*v).to_le_bytes()).collect();
    let [a, b] = baked;
    let one = half(1.0).to_le_bytes();
    let mut light = Image::new(
        Extent3d { width: VOL[0], height: VOL[1], depth_or_array_layers: VOL[2] },
        TextureDimension::D3,
        (0..VOL.iter().product::<u32>()).flat_map(|_| [0, 0, 0, 0, 0, 0, one[0], one[1]]).collect(),
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    light.sampler = bevy::image::ImageSampler::linear();
    let blocks = n / 32;
    let ext = GroundExt {
        params: GroundParams {
            vol_origin: Vec4::new(0.0, 0.0, 0.0, 0.4),
            vol_size: Vec4::new(VOL[0] as f32, VOL[1] as f32, VOL[2] as f32, 1.0) * VOL_STEP,
            fault: Vec4::new(
                gm(g.fault_x),
                g.fault_slope_z as f32 / 1024.0,
                g.fault_slope_y as f32 / 1024.0,
                gm(g.fault_half),
            ),
            strata: Vec4::new(g.dip_x as f32 / 1024.0, g.dip_z as f32 / 1024.0, gm(g.thickness), 0.0),
            cursor: Vec4::ZERO,
            laser: Vec4::ZERO,
            laser_dir: Vec4::ZERO,
        },
        heights: images.add(data_image(n, n, TextureFormat::R32Float, heights)),
        cells: images.add(data_image(n, n, TextureFormat::Rgba8Uint, cells)),
        tex_a: images.add(textures::to_image(a, false, true)),
        tex_b: images.add(textures::to_image(b, false, false)),
        warp: images.add(data_image(geology::WARP_N, geology::WARP_N, TextureFormat::R32Float, warp)),
        layers: images.add(data_image(geology::LAYERS, 1, TextureFormat::R8Uint, g.layers.to_vec())),
        light: images.add(light),
        holes: images.add(data_image(blocks, blocks, TextureFormat::R8Uint, vec![0; blocks * blocks])),
        lines: images.add(data_image(n, n, TextureFormat::Rgba16Float, lines)),
        tracks: images.add(data_image(n, n, TextureFormat::Rgba8Unorm, vec![0; n * n * 4])),
        moved: images.add(data_image(n, n, TextureFormat::R16Float, vec![0; n * n * 2])),
        normals: images.add(linear_data_image(n, n, TextureFormat::Rg16Float, normals)),
        cell_aux: images.add(linear_data_image(n, n, TextureFormat::Rg8Unorm, cell_aux)),
        mode: Mode::Height,
    };
    let mut mat = |mode: Mode| {
        mats.add(GroundMat {
            base: StandardMaterial {
                perceptual_roughness: 1.0,
                // 穴を抜くものだけ、影を描くときにも画素ごとの判定をする
                alpha_mode: if mode == Mode::Holed { AlphaMode::Mask(0.5) } else { AlphaMode::Opaque },
                ..default()
            },
            extension: GroundExt { mode, ..ext.clone() },
        })
    };
    let m = GroundMaterials {
        height: mat(Mode::Height),
        holed: mat(Mode::Holed),
        voxel: mat(Mode::Voxel),
        distant: mat(Mode::Macro),
        lining: mat(Mode::Lining),
        lines: ext.lines.clone(),
        tracks: ext.tracks.clone(),
        heights: ext.heights.clone(),
        cells: ext.cells.clone(),
        normals: ext.normals.clone(),
        cell_aux: ext.cell_aux.clone(),
        moved: ext.moved.clone(),
        holes: ext.holes.clone(),
        light: ext.light.clone(),
        tex_a: ext.tex_a.clone(),
        tex_b: ext.tex_b.clone(),
        patch: meshes.add(patch_mesh()),
    };
    for chunk in distant {
        commands.spawn((
            Name::new("遠くの山"),
            Mesh3d(meshes.add(chunk)),
            MeshMaterial3d(m.distant.clone()),
            Transform::default(),
            NotShadowCaster,
        ));
    }
    commands.insert_resource(m);
    commands.insert_resource(growth);
    commands.insert_resource(Patches { tiles: t.tiles(), size: n, range, faced, sent: heights_m, cells_cache, plant_accum: vec![0.0; t.tiles() * t.tiles()], ..default() });
}

pub fn half(v: f32) -> u16 {
    half::f16::from_f32(v).to_bits()
}

/// 区画のメッシュ。大きさ1の正方形で、yが1の頂点は端の下へ折る分。
fn patch_mesh() -> Mesh {
    let n = PATCH + 1;
    let mut pos = Vec::new();
    for z in 0..n {
        for x in 0..n {
            pos.push([x as f32 / PATCH as f32, 0.0, z as f32 / PATCH as f32]);
        }
    }
    let mut idx: Vec<u32> = Vec::new();
    for z in 0..PATCH {
        for x in 0..PATCH {
            let i = (z * n + x) as u32;
            let n = n as u32;
            // sim_core の補間と同じ向きの対角線にする必要はないが、交互に変えて筋を目立たなくする
            if (x + z) % 2 == 0 {
                idx.extend([i, i + n, i + n + 1, i, i + n + 1, i + 1]);
            } else {
                idx.extend([i, i + n, i + 1, i + 1, i + n, i + n + 1]);
            }
        }
    }
    let mut rim: Vec<usize> = (0..n).collect();
    rim.extend((1..n).map(|z| z * n + n - 1));
    rim.extend((0..n - 1).rev().map(|x| (n - 1) * n + x));
    rim.extend((0..n - 1).rev().map(|z| z * n));
    let base = pos.len() as u32;
    for r in &rim {
        let p = pos[*r];
        pos.push([p[0], 1.0, p[2]]);
    }
    for k in 0..rim.len() - 1 {
        let (a, b, c, d) = (rim[k] as u32, rim[k + 1] as u32, base + k as u32, base + k as u32 + 1);
        // 外から見える側だけ。内側は、となりの区画に隠れて見えない
        idx.extend([a, b, c, b, d, c]);
    }
    let count = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count])
        .with_inserted_indices(Indices::U32(idx))
}

/// 遊ぶ範囲の外の地面の高さ（0.01mm、8m 間隔）。もとの値のままでは、谷底と山すその境目が格子のぎざぎざに折れて見えるので、ならす。
/// 境目の点は、隣り合う点までの地面のいちばん低い所に合わせ、切れ目に崖ができないようにする。
pub fn far_land(sim: &Sim) -> Vec<i32> {
    let n = MACRO_N as i64;
    let play = sim.world.terrain.size as f32 / 4.0;
    // 範囲からの距離（中なら負）
    let off = |x: i64, z: i64| {
        let (wx, wz) = ((MACRO_ORIGIN + x * MACRO_STEP) as f32, (MACRO_ORIGIN + z * MACRO_STEP) as f32);
        (wx, wz, (wx.max(play - wx) - play).max(wz.max(play - wz) - play))
    };
    let mut h = sim.feat.macro_h.clone();
    for z in 0..n {
        for x in 0..n {
            let (wx, wz, d) = off(x, z);
            if d == 0.0 {
                let half = MACRO_STEP as f32 / 2.0;
                let low = (-4..=4)
                    .flat_map(|k| [(k as f32 / 4.0 * half, 0.0), (0.0, k as f32 / 4.0 * half)])
                    .map(|(a, b)| sim.base_height((wx + a).clamp(0.5, play - 0.5), (wz + b).clamp(0.5, play - 0.5)))
                    .fold(f32::MAX, f32::min);
                h[(z * n + x) as usize] = ((low - 0.1) * METER as f32) as i32;
            }
        }
    }
    for _ in 0..3 {
        let old = h.clone();
        let at = |x: i64, z: i64| old[(z.clamp(0, n - 1) * n + x.clamp(0, n - 1)) as usize] as i64;
        for z in 0..n {
            for x in 0..n {
                if off(x, z).2 > 0.0 {
                    let side = at(x - 1, z) + at(x + 1, z) + at(x, z - 1) + at(x, z + 1);
                    let corner = at(x - 1, z - 1) + at(x + 1, z - 1) + at(x - 1, z + 1) + at(x + 1, z + 1);
                    h[(z * n + x) as usize] = ((at(x, z) * 4 + side * 2 + corner) / 16) as i32;
                }
            }
        }
    }
    h
}

/// 遊ぶ範囲の外の山。森の梢の高さまで持ち上げておく。
/// カメラの背後や横をフラスタムカリングで落とせるよう、8×8区画に分けて作る。
fn macro_meshes(sim: &Sim) -> Vec<Mesh> {
    let n = MACRO_N;
    let h = far_land(sim);
    let at = |x: i64, z: i64| {
        h[z.clamp(0, n as i64 - 1) as usize * n + x.clamp(0, n as i64 - 1) as usize] as f32 / METER as f32
    };
    let play = sim.world.terrain.size as f32 / 4.0;
    let mut pos = Vec::with_capacity(n * n);
    let mut nor = Vec::with_capacity(n * n);
    let mut col = Vec::with_capacity(n * n);
    for z in 0..n as i64 {
        for x in 0..n as i64 {
            let (wx, wz) = ((MACRO_ORIGIN + x * MACRO_STEP) as f32, (MACRO_ORIGIN + z * MACRO_STEP) as f32);
            let c = at(x, z);
            let g = Vec3::new(at(x - 1, z) - at(x + 1, z), 2.0 * MACRO_STEP as f32, at(x, z - 1) - at(x, z + 1))
                .normalize();
            // 平らで低いところは田畑、それ以外は森
            let flat = ((g.y - 0.955) / 0.03).clamp(0.0, 1.0) * ((60.0 - c) / 10.0).clamp(0.0, 1.0);
            let forest = 1.0 - flat;
            // 遊ぶ範囲からの距離（中なら負）
            let d = (wx.max(play - wx) - play).max(wz.max(play - wz) - play);
            // 板の木がまばらなところは、すき間が透けないように、梢の下まで持ち上げる
            let ramp = |a: f32| ((d - (a - 30.0)) / 60.0).clamp(0.0, 1.0);
            let up = forest * (ramp(OUTER) * 6.5 + ramp(FAR) * 7.0);
            // 範囲の中へ入る点は沈めて隠す
            let y = if d < 0.0 { c - 6.0 } else { c + up };
            pos.push([wx, y, wz]);
            nor.push(g.to_array());
            col.push([forest, ((OUTER + 20.0 - d) / 50.0).clamp(0.0, 1.0), 0.0, 1.0]);
        }
    }
    let inside = |i: usize| {
        let p: [f32; 3] = pos[i];
        p[0] > 0.5 && p[0] < play - 0.5 && p[2] > 0.5 && p[2] < play - 0.5
    };
    const DIV: usize = 8;
    let step = (n - 1).div_ceil(DIV);
    let mut out = Vec::with_capacity(DIV * DIV);
    for cz in 0..DIV {
        let z0 = cz * step;
        let z1 = ((cz + 1) * step).min(n - 1);
        if z0 >= z1 { continue; }
        for cx in 0..DIV {
            let x0 = cx * step;
            let x1 = ((cx + 1) * step).min(n - 1);
            if x0 >= x1 { continue; }
            let cw = x1 - x0 + 1;
            let ch = z1 - z0 + 1;
            let mut cidx = Vec::new();
            for z in z0..z1 {
                for x in x0..x1 {
                    let i = z * n + x;
                    let q = [i, i + 1, i + n, i + n + 1];
                    if q.iter().all(|k| inside(*k)) {
                        continue;
                    }
                    let lx = (x - x0) as u32;
                    let lz = (z - z0) as u32;
                    let li = lz * cw as u32 + lx;
                    let w = cw as u32;
                    cidx.extend([li, li + w, li + w + 1, li, li + w + 1, li + 1]);
                }
            }
            if cidx.is_empty() {
                continue;
            }
            let mut cpos = Vec::with_capacity(cw * ch);
            let mut cnor = Vec::with_capacity(cw * ch);
            let mut ccol = Vec::with_capacity(cw * ch);
            for z in z0..=z1 {
                let row = z * n;
                cpos.extend_from_slice(&pos[row + x0..=row + x1]);
                cnor.extend_from_slice(&nor[row + x0..=row + x1]);
                ccol.extend_from_slice(&col[row + x0..=row + x1]);
            }
            out.push(
                Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, cpos)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, cnor)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, ccol)
                    .with_inserted_indices(Indices::U32(cidx)),
            );
        }
    }
    out
}

#[derive(Resource, Default)]
pub struct Patches {
    tiles: usize,
    size: usize,
    /// タイルごとの高さの範囲（m）
    range: Vec<[f32; 2]>,
    shown: BTreeMap<(u8, u16, u16), (Entity, bool)>,
    holes: BTreeSet<[i16; 2]>,
    /// コンクリートを吹き付けたマス
    faced: Vec<bool>,
    /// 高さの範囲か穴が変わるたびに増える
    rev: u32,
    /// 高さやセルが書き換わるたびに増える（下草の再ベイク検知用）
    pub cell_rev: u32,
    /// 直近で書き換わった 8m タイル（tx, tz）の集合
    pub dirty_tiles: BTreeSet<(usize, usize)>,
    /// タイルごとの草関連セルの累積高さ変位（m）。微細な整地でも累積で確実に追従しつつ微小揺らぎでの過剰再ベイクを防ぐ
    plant_accum: Vec<f32>,
    /// `range` を、区画の段ごと（1辺 16m、32m…）にまとめたもの。`rev` が変わったら作り直す
    wide: Vec<Vec<[f32; 2]>>,
    wide_rev: Option<u32>,
    /// GPU に送ってある地表の高さ（m）。次に送る高さとの差が、土の動きになる
    sent: Vec<f32>,
    /// GPU に送ってあるセルの写し。変わったタイルの周囲だけ補助表を焼き直すために持つ
    cells_cache: Vec<u8>,
    /// 直前のコマで土が動いたタイル。止まったら差を 0 に戻す
    moving: BTreeSet<usize>,
}
impl Patches {
    pub fn dim(&self) -> i32 {
        self.size as i32
    }
    pub fn cell_at(&self, c: IVec2) -> [u8; 4] {
        let m = self.size as i32 - 1;
        let x = c.x.clamp(0, m) as usize;
        let z = c.y.clamp(0, m) as usize;
        let i = (z * self.size + x) * 4;
        [self.cells_cache[i], self.cells_cache[i + 1], self.cells_cache[i + 2], self.cells_cache[i + 3]]
    }
    pub fn height_at(&self, c: IVec2) -> f32 {
        let m = self.size as i32 - 1;
        let x = c.x.clamp(0, m) as usize;
        let z = c.y.clamp(0, m) as usize;
        self.sent[z * self.size + x]
    }
    pub fn height_lerp(&self, xz: Vec2) -> f32 {
        let g = xz * 4.0;
        let m = self.size as i32 - 2;
        let i = g.floor().as_ivec2().clamp(IVec2::ZERO, IVec2::splat(m));
        let f = g - g.floor();
        let a = self.height_at(i) + (self.height_at(i + IVec2::X) - self.height_at(i)) * f.x;
        let b = self.height_at(i + IVec2::Y) + (self.height_at(i + IVec2::ONE) - self.height_at(i + IVec2::Y)) * f.x;
        a + (b - a) * f.y
    }
    fn gather(&mut self) {
        if self.wide_rev.replace(self.rev) == Some(self.rev) {
            return;
        }
        self.wide.clear();
        let mut n = self.tiles;
        while n > 1 {
            let from = self.wide.last().unwrap_or(&self.range);
            let half = n / 2;
            let up = (0..half * half)
                .map(|i| {
                    let k = (i / half * n + i % half) * 2;
                    [k, k + 1, k + n, k + n + 1].into_iter().map(|k| from[k]).fold([f32::MAX, f32::MIN], |a, b| [a[0].min(b[0]), a[1].max(b[1])])
                })
                .collect();
            self.wide.push(up);
            n = half;
        }
    }
}

fn tile_range(t: &sim_core::Terrain, x: usize, z: usize) -> [f32; 2] {
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for j in 0..=TILE {
        for i in 0..=TILE {
            let h = t.height_clamped((x * TILE + i) as i32, (z * TILE + j) as i32);
            lo = lo.min(h);
            hi = hi.max(h);
        }
    }
    [lo as f32 / METER as f32, hi as f32 / METER as f32]
}

/// 変わったタイルをGPUへ送る。
fn upload_dirty(
    mut sim: ResMut<Sim>,
    mats: Option<Res<GroundMaterials>>,
    patches: Option<ResMut<Patches>>,
    mut mask: ResMut<HoleMask>,
    mut up: ResMut<Uploads>,
    mut sprayed: ResMut<Sprayed>,
    growth: Option<ResMut<Growth>>,
    mut epoch: Local<u32>,
) {
    let (Some(mats), Some(mut patches), Some(mut growth)) = (mats, patches, growth) else { return };
    let tiles = patches.tiles;
    let sim = &mut *sim;
    let swapped = *epoch != sim.epoch;
    let still = std::mem::take(&mut patches.moving);
    if swapped {
        // 世界が入れ替わった。前の坑口の穴をふさぐ
        *epoch = sim.epoch;
        if sprayed.epoch != sim.epoch {
            *sprayed = Sprayed::new(sim.epoch);
        }
        patches.holes.clear();
        patches.rev += 1;
        mask.0.clear();
        let n = tiles as u32;
        up.push(&mats.holes, [0; 3], [n, n, 1], n, vec![0; tiles * tiles]);
    }
    for k in std::mem::take(&mut sprayed.tiles) {
        sim.world.terrain.dirty[k] = true;
    }
    if sim.world.terrain.dirty.iter().any(|d| *d) {
        let size = sim.world.terrain.size;
        let mut changed_tiles: Vec<(usize, usize)> = Vec::new();
        for tz in 0..tiles {
            for tx in 0..tiles {
                let t = &mut sim.world.terrain;
                if !std::mem::take(&mut t.dirty[tz * tiles + tx]) {
                    continue;
                }
                changed_tiles.push((tx, tz));
                sim.dirty_tiles_for_voxels.push([tx as i16, tz as i16]);
                let mut h = Vec::with_capacity(TILE * TILE * 4);
                let mut c = Vec::with_capacity(TILE * TILE * 4);
                let mut d = Vec::with_capacity(TILE * TILE * 2);
                let mut moved = false;
                let mut plant_dirty = false;
                let mut max_plant_up = 0.0f32;
                let mut touched: Vec<(usize, usize, f32)> = Vec::new();
                let plant_kind = |k: u8| matches!(k, 0 | 1 | 5 | 8 | 9);
                for z in 0..TILE {
                    for x in 0..TILE {
                        let gx = tx * TILE + x;
                        let gz = tz * TILE + z;
                        let i = gz * t.size + gx;
                        let now = height_m(t, i);
                        h.extend(now.to_le_bytes());
                        let up = if swapped { 0.0 } else { now - patches.sent[i] };
                        patches.sent[i] = now;
                        moved |= up != 0.0;
                        d.extend(half(up).to_le_bytes());
                        let faced = sprayed.cells.get(&(i as u32)).copied().or_else(|| patches.faced[i].then(|| sim.base.height(i)));
                        let cb = cell_bytes(t, i, faced);
                        if !swapped {
                            let old_cb = &patches.cells_cache[i * 4..i * 4 + 4];
                            let cell_changed = old_cb != cb;
                            if cell_changed || up != 0.0 {
                                if plant_kind(old_cb[0]) || plant_kind(cb[0]) {
                                    if cell_changed {
                                        plant_dirty = true;
                                    } else {
                                        max_plant_up = max_plant_up.max(up.abs());
                                    }
                                } else if !plant_dirty && up.abs() > 0.01 {
                                    touched.push((gx, gz, up.abs()));
                                }
                            }
                        }
                        patches.cells_cache[i * 4..i * 4 + 4].copy_from_slice(&cb);
                        c.extend(cb);
                    }
                }
                // 草の生えないマスが変わった場合も、隣接 ±1 マスに草・稲があれば累積変位へ反映する
                if !swapped && !plant_dirty && !touched.is_empty() {
                    for &(gx, gz, du) in &touched {
                        let x0 = gx.saturating_sub(1);
                        let x1 = (gx + 1).min(size - 1);
                        let z0 = gz.saturating_sub(1);
                        let z1 = (gz + 1).min(size - 1);
                        'near: for nz in z0..=z1 {
                            for nx in x0..=x1 {
                                if plant_kind(patches.cells_cache[(nz * size + nx) * 4]) {
                                    max_plant_up = max_plant_up.max(du);
                                    break 'near;
                                }
                            }
                        }
                    }
                }
                if !swapped {
                    let acc = &mut patches.plant_accum[tz * tiles + tx];
                    *acc += max_plant_up;
                    if plant_dirty || *acc >= 0.03 {
                        *acc = 0.0;
                        patches.dirty_tiles.insert((tx, tz));
                    }
                }
                growth.renew(tx, tz, &c);
                let (o, s) = ([(tx * TILE) as u32, (tz * TILE) as u32, 0], [TILE as u32, TILE as u32, 1]);
                up.push(&mats.heights, o, s, TILE as u32 * 4, h);
                up.push(&mats.cells, o, s, TILE as u32 * 4, c);
                if moved {
                    patches.moving.insert(tz * tiles + tx);
                    up.push(&mats.moved, o, s, TILE as u32 * 2, d);
                }
                let r = tile_range(t, tx, tz);
                if patches.range[tz * tiles + tx] != r {
                    patches.range[tz * tiles + tx] = r;
                    patches.rev += 1;
                }
            }
        }
        // 変わったタイルの周囲マージン込みで法線とセル補助表を更新する
        if !changed_tiles.is_empty() {
            patches.cell_rev = patches.cell_rev.wrapping_add(1);
        }
        if swapped {
            // ワールド入れ替え時は全草を foliage::reset_trees 側で一括再ベイクするため個別キューは不要
            patches.dirty_tiles.clear();
            patches.plant_accum.fill(0.0);
        }
        if swapped || changed_tiles.len() > 64 {
            // 大量タイル変更・ワールド読み込み時は1回で全画面を並列再計算して送信する
            let (norm_buf, aux_buf) = std::thread::scope(|s| {
                let n_job = s.spawn(|| bake_normals(&patches.sent, size, 0, 0, size, size));
                let a_job = s.spawn(|| bake_cell_aux(&patches.cells_cache, size, 0, 0, size, size));
                (n_job.join().unwrap(), a_job.join().unwrap())
            });
            up.push(&mats.normals, [0, 0, 0], [size as u32, size as u32, 1], size as u32 * 4, norm_buf);
            up.push(&mats.cell_aux, [0, 0, 0], [size as u32, size as u32, 1], size as u32 * 2, aux_buf);
        } else {
            for (tx, tz) in changed_tiles {
                let nx0 = (tx * TILE).saturating_sub(1);
                let nz0 = (tz * TILE).saturating_sub(1);
                let nx1 = ((tx + 1) * TILE + 1).min(size);
                let nz1 = ((tz + 1) * TILE + 1).min(size);
                let (nw, nh) = (nx1 - nx0, nz1 - nz0);
                up.push(&mats.normals, [nx0 as u32, nz0 as u32, 0], [nw as u32, nh as u32, 1], nw as u32 * 4, bake_normals(&patches.sent, size, nx0, nz0, nw, nh));
                let ax0 = (tx * TILE).saturating_sub(2);
                let az0 = (tz * TILE).saturating_sub(2);
                let ax1 = ((tx + 1) * TILE + 2).min(size);
                let az1 = ((tz + 1) * TILE + 2).min(size);
                let (aw, ah) = (ax1 - ax0, az1 - az0);
                up.push(&mats.cell_aux, [ax0 as u32, az0 as u32, 0], [aw as u32, ah as u32, 1], aw as u32 * 2, bake_cell_aux(&patches.cells_cache, size, ax0, az0, aw, ah));
            }
        }
    }
    for k in still.difference(&patches.moving) {
        let o = [(k % tiles * TILE) as u32, (k / tiles * TILE) as u32, 0];
        up.push(&mats.moved, o, [TILE as u32, TILE as u32, 1], TILE as u32 * 2, vec![0; TILE * TILE * 2]);
    }
    for c in mask.0.drain(..) {
        if patches.holes.insert(c) && c[0] >= 0 && c[1] >= 0 {
            patches.rev += 1;
            up.push(&mats.holes, [c[0] as u32, c[1] as u32, 0], [1, 1, 1], 1, vec![1]);
        }
    }
}

/// カメラに近いほど細かい区画を並べる。
fn select_patches(
    mut commands: Commands,
    mats: Option<Res<GroundMaterials>>,
    patches: Option<ResMut<Patches>>,
    cameras: Query<&Transform, With<crate::sky::MainCamera>>,
    mut boxes: Query<&mut Aabb>,
    mut last: Local<Option<(Vec3, u32)>>,
) {
    let (Some(mats), Some(mut p)) = (mats, patches) else { return };
    let Some(eye) = cameras.iter().next().map(|t| t.translation) else { return };
    // 目も地形も動いていなければ、答えは前と同じ
    if last.replace((eye, p.rev)) == Some((eye, p.rev)) {
        return;
    }
    let p = &mut *p;
    p.gather();
    let top = (p.tiles as f32 * 8.0 / LOD0).log2() as u8;
    let mut want: BTreeMap<(u8, u16, u16), (bool, [f32; 2])> = BTreeMap::new();
    let mut stack = vec![(top, 0u16, 0u16)];
    while let Some((lod, x, z)) = stack.pop() {
        let size = LOD0 * (1 << lod) as f32;
        let n = (size / 8.0) as usize;
        let (tx, tz) = (x as usize * n, z as usize * n);
        let r = p.wide[lod as usize][z as usize * (p.tiles / n) + x as usize];
        let lo = Vec3::new(x as f32 * size, r[0], z as f32 * size);
        let hi = lo + Vec3::new(size, r[1] - r[0], size);
        let d = (lo - eye).max(eye - hi).max(Vec3::ZERO).length();
        let holed = p.holes.iter().any(|h| {
            (h[0] as usize) >= tx && (h[0] as usize) < tx + n && (h[1] as usize) >= tz && (h[1] as usize) < tz + n
        });
        if lod > 0 && (d < size * 1.7 || holed) {
            for k in 0..4 {
                stack.push((lod - 1, x * 2 + (k & 1), z * 2 + (k >> 1)));
            }
        } else {
            want.insert((lod, x, z), (holed, r));
        }
    }
    p.shown.retain(|k, (e, h)| {
        let keep = want.get(k).is_some_and(|w| w.0 == *h);
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
    for (k, (holed, r)) in want {
        let size = LOD0 * (1 << k.0) as f32;
        let aabb = Aabb::from_min_max(Vec3::new(0.0, r[0] - size * 0.05, 0.0), Vec3::new(1.0, r[1], 1.0));
        match p.shown.get(&k) {
            Some((e, _)) => {
                if let Ok(mut b) = boxes.get_mut(*e)
                    && (b.center != aabb.center || b.half_extents != aabb.half_extents)
                {
                    *b = aabb;
                }
            }
            None => {
                let e = commands
                    .spawn((
                        Mesh3d(mats.patch.clone()),
                        MeshMaterial3d(if holed { mats.holed.clone() } else { mats.height.clone() }),
                        Transform::from_xyz(k.1 as f32 * size, 0.0, k.2 as f32 * size)
                            .with_scale(Vec3::new(size, 1.0, size)),
                        aabb,
                        NoAutoAabb,
                    ))
                    .id();
                p.shown.insert(k, (e, holed));
            }
        }
    }
}

fn update_params(look: Res<GroundLook>, mats: Option<Res<GroundMaterials>>, mut assets: ResMut<Assets<GroundMat>>) {
    if !look.is_changed() {
        return;
    }
    let Some(m) = mats else { return };
    for h in [&m.height, &m.holed, &m.voxel, &m.distant, &m.lining] {
        if let Some(mut a) = assets.get_mut(h) {
            let p = &mut a.extension.params;
            p.strata.w = look.rain;
            p.cursor = look.cursor;
            [p.laser, p.laser_dir] = look.laser;
            p.vol_size.w = look.sky_lux;
            p.vol_origin = look.vol_origin.extend(0.4);
        }
    }
}
