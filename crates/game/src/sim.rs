//! 計算の世界（`sim_core`）と Bevy をつなぐ。
//!
//! 地形を変えたいものは [`Sim::push`] で命令を積むだけ。計算は 60Hz 固定で進む。

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sim_core::worldgen::Features;
use sim_core::{Config, EditKind, METER, METER_G, SimEvent, TerrainEdit, World, world::quantize_axis};

#[derive(Resource)]
pub struct Sim {
    pub world: World,
    pub feat: Features,
    /// 最初の地形。保存データを読むときの土台にする
    pub base: std::sync::Arc<sim_core::Terrain>,
    /// 工事を始める前の世界（最初からやり直すため）
    pub fresh: Option<Vec<u8>>,
    queue: Vec<TerrainEdit>,
    seq: u16,
    /// 記録中の命令
    pub record: Option<Replay>,
    /// 再生中の命令。`next` は次に読む位置
    pub replay: Option<(Replay, usize)>,
    pub events: Vec<SimEvent>,
    pub dirty_tiles_for_voxels: Vec<[i16; 2]>,
    /// 直前の計算にかかった時間（ミリ秒）
    pub step_ms: f32,
    pub paused: bool,
    /// 世界を入れ替えた回数。読み込みややり直しのあと、前の世界の表示を片づける合図
    pub epoch: u32,
    /// 立ち木。幹に当たるかを、画面がなくても調べられるようにここに持つ
    pub trees: Trees,
    /// 建物など、通り抜けられない箱
    pub solids: Vec<Solid>,
    /// コーンや看板など、人は止まり、車なら押し倒せるもの
    pub light: Vec<Solid>,
    /// 人のまわりに転がっている大岩（中心と半径）。見た目の側（bank.rs）が知らせる。地形の計算には関わらない
    pub rocks: Vec<(Vec3, f32)>,
    /// `solids` のうち、はじめの何個が動かせない家か
    pub houses: usize,
}

/// 向きのある箱。
#[derive(Clone, Copy, Debug)]
pub struct Solid {
    pub at: Vec3,
    pub yaw: f32,
    pub half: Vec3,
}
impl Solid {
    pub fn hits(&self, p: Vec3, r: f32) -> bool {
        let q = Quat::from_rotation_y(-self.yaw) * (p - self.at);
        q.x.abs() < self.half.x + r && q.z.abs() < self.half.z + r && q.y.abs() < self.half.y
    }
    /// 足元が `p`、半径 `r` の、立っている人にぶつかるか。低いものはまたげる。
    pub fn blocks(&self, p: Vec3, r: f32) -> bool {
        const STEP: f32 = 0.22;
        p.y + STEP < self.at.y + self.half.y && p.y + 1.8 > self.at.y - self.half.y && self.hits(p.with_y(self.at.y), r)
    }
    /// 上から見て、向きのある四角（`half` は横と前後の半分）と重なっている深さ（m）。
    pub fn depth(&self, at: Vec3, yaw: f32, half: Vec2) -> Option<f32> {
        let d = at - self.at;
        let axes = |yaw: f32| {
            let q = Quat::from_rotation_y(yaw);
            [q * Vec3::X, q * Vec3::Z]
        };
        let (a, b) = (axes(self.yaw), axes(yaw));
        let mut least = f32::MAX;
        for n in a.into_iter().chain(b) {
            let reach = self.half.x * n.dot(a[0]).abs() + self.half.z * n.dot(a[1]).abs() + half.x * n.dot(b[0]).abs() + half.y * n.dot(b[1]).abs();
            least = least.min(reach - d.dot(n).abs());
            if least <= 0.0 {
                return None;
            }
        }
        Some(least)
    }
}

/// 立ち木の一覧と、倒れたかどうか。
#[derive(Default)]
pub struct Trees {
    list: Vec<Trunk>,
    /// 計算のタイル（8m四方）ごとの、木の番号
    tiles: Vec<Vec<u32>>,
    /// 新しく倒れた木と、倒れる向き。描画が読む
    pub felled: Vec<(u32, Vec2)>,
}
#[derive(Clone, Copy)]
pub struct Trunk {
    pub at: Vec2,
    /// 幹の半径（m）。低木は 0
    pub r: f32,
    /// もとの地表（0.01mm）
    base: i32,
    /// もとの、根元のまわりでいちばん低い所（0.01mm）
    low: i32,
    /// 根元の広がり（m）。竹は、ひと株に何本も生える
    wide: f32,
    pub up: bool,
}
/// 根元から 50cm の4か所のマス。
fn around(at: Vec2) -> [(i32, i32); 4] {
    [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].map(|d| { let v = (at + d * 0.5) * 4.0; (v.x as i32, v.y as i32) })
}
impl Trunk {
    fn cell(&self) -> [i32; 2] {
        (self.at * 4.0).round().as_ivec2().to_array()
    }
}
impl Trees {
    fn new(sites: &[sim_core::worldgen::Site], base: &sim_core::Terrain, seed: u32) -> Self {
        use sim_core::worldgen::tree;
        let n = base.tiles();
        let mut t = Self { tiles: vec![Vec::new(); n * n], ..default() };
        for s in sites {
            let (x, z) = (s.x.div_euclid(sim_core::G), s.z.div_euclid(sim_core::G));
            let k = s.scale as f32 / 128.0;
            let r = if s.kind == tree::BUSH { 0.0 } else { tree::HEIGHT[s.kind as usize] as f32 * 0.014 * k };
            let tile = (z as usize / sim_core::TILE).min(n - 1) * n + (x as usize / sim_core::TILE).min(n - 1);
            t.tiles[tile].push(t.list.len() as u32);
            let at = Vec2::new(s.x as f32, s.z as f32) / METER_G as f32;
            let y = base.height_clamped(x, z);
            let bamboo = crate::foliage::look(s.kind, Vec3::new(at.x, y as f32 / METER as f32, at.y), seed) == 9;
            let low = around(at).map(|(x, z)| base.height_clamped(x, z)).into_iter().min().unwrap_or(y);
            t.list.push(Trunk { at, r, base: y, low, wide: if bamboo { 2.3 * k } else { 0.7 }, up: true });
        }
        t
    }
    pub fn get(&self, i: usize) -> &Trunk {
        &self.list[i]
    }
    /// 根元の土が大きく動いた木を倒す。`all` なら、すべて調べ直して静かに合わせる。
    fn refresh(&mut self, t: &sim_core::Terrain, all: bool) {
        if all {
            self.felled.clear();
        }
        for (k, ids) in self.tiles.iter().enumerate() {
            if !all && !t.active[k] {
                continue;
            }
            for i in ids {
                let q = &mut self.list[*i as usize];
                if !all && !q.up {
                    continue;
                }
                let h = |dx: f32, dz: f32| t.height_clamped(((q.at.x + dx) * 4.0) as i32, ((q.at.y + dz) * 4.0) as i32);
                let d = h(0.0, 0.0) - q.base;
                // 舗装の上や、そのすぐ脇には残さない
                let paved = (0..17i32).any(|k: i32| {
                    let v = q.at + Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4) * q.wide * ((k + 7) / 8) as f32 / 2.0;
                    let c = |v: f32| ((v * 4.0) as i32).clamp(0, t.size as i32 - 1);
                    t.kind(t.idx(c(v.x), c(v.y))) == sim_core::Kind::Asphalt
                });
                // 真下は残っていても、すぐ横が切り取られたら立っていられない
                let low = around(q.at).map(|(x, z)| t.height_clamped(x, z)).into_iter().min().unwrap_or(q.base);
                let hang = low < q.low - METER / 10 && low < q.base - METER;
                let up = !paved && (-METER * 28 / 100..METER * 16 / 10).contains(&d) && low > q.low - METER * 55 / 100 && !hang;
                if !all && !up {
                    // 低いほうへ倒れる
                    let down = Vec2::new((h(-1.0, 0.0) - h(1.0, 0.0)) as f32, (h(0.0, -1.0) - h(0.0, 1.0)) as f32);
                    self.felled.push((*i, down.normalize_or(Vec2::X)));
                }
                q.up = up;
            }
        }
    }
    /// 足元が `p` のものから `r` m のところに幹がある、立っている木。坑内からは、真上の山の木に当たらない。
    pub fn near(&self, p: Vec3, r: f32) -> impl Iterator<Item = (u32, &Trunk)> {
        let n = (self.tiles.len() as f32).sqrt() as i32;
        let (y, p) = (p.y, p.xz());
        let c = |v: f32| ((v / 8.0).floor() as i32).clamp(0, n - 1);
        let (x0, x1, z0, z1) = (c(p.x - r), c(p.x + r), c(p.y - r), c(p.y + r));
        (z0..=z1)
            .flat_map(move |z| (x0..=x1).map(move |x| (z * n + x) as usize))
            .flat_map(|k| self.tiles.get(k).into_iter().flatten())
            .map(|i| (*i, &self.list[*i as usize]))
            .filter(move |(_, t)| t.up && t.r > 0.0 && (-2.5..8.0).contains(&(y - t.base as f32 / METER as f32)) && t.at.distance_squared(p) < (r + t.r).powi(2))
    }
    /// 倒れた木の位置（25cm 単位）。土が後から元の高さへ戻っても倒れたままなので、地形とは別に保存する。
    /// 番号で残すと、地形の作り方を直したときに別の木を指してしまう
    pub fn fallen(&self) -> Vec<[i32; 2]> {
        self.list.iter().filter(|t| !t.up).map(Trunk::cell).collect()
    }
    /// 保存されていた木を、静かに倒しておく。
    pub fn lay(&mut self, cells: &[[i32; 2]]) {
        let cells: std::collections::BTreeSet<_> = cells.iter().collect();
        for t in self.list.iter_mut().filter(|t| cells.contains(&t.cell())) {
            t.up = false;
        }
    }
    /// 番号で残していた、古い版の保存を読む。`old_trees.bin` は、その版での番号の順にならべた木の位置（25cm 単位の x と z）。
    /// 地形や家の置き方を直すと番号はずれるので、位置に直してから倒す。
    pub fn lay_old(&mut self, ids: &[u32]) {
        let (table, _) = include_bytes!("old_trees.bin").as_chunks::<4>();
        let cells: Vec<[i32; 2]> = ids.iter().filter_map(|i| table.get(*i as usize)).map(|b| [i32::from(u16::from_le_bytes([b[0], b[1]])), i32::from(u16::from_le_bytes([b[2], b[3]]))]).collect();
        self.lay(&cells);
    }
    /// 重機が押し倒す。
    pub fn push_over(&mut self, i: u32, dir: Vec2) {
        let t = &mut self.list[i as usize];
        if t.up {
            t.up = false;
            self.felled.push((i, dir));
        }
    }
}

/// 家の大きさの半分（m）。
pub const HOUSE: [[f32; 2]; 3] = [[5.3, 3.7], [4.2, 3.2], [3.5, 2.7]];

/// 操作の記録。命令だけを残せば、同じ地形を作り直せる。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Replay {
    pub config: Config,
    pub ticks: u32,
    /// 最後の地形の照合用の値。再生の結果と比べる
    pub checksum: Option<u64>,
    /// 重機の見た目の動き（刻み、番号、位置と向き、関節）。再生で映すためだけに使い、地形には影響しない
    #[serde(default)]
    pub moves: Vec<(u32, u8, [i32; 6], [i16; 4])>,
    pub edits: Vec<TerrainEdit>,
}

impl Replay {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        ron::from_str(&s).map_err(|e| format!("{}: {e}", path.display()))
    }
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        // 命令を1行に1つ書く。差分を読みやすくするため
        let mut s = format!(
            "(config: {}, ticks: {}, checksum: {:?}, moves: {}, edits: [\n",
            ron::to_string(&self.config).map_err(|e| e.to_string())?,
            self.ticks,
            self.checksum,
            ron::to_string(&self.moves).map_err(|e| e.to_string())?
        );
        for e in &self.edits {
            s.push_str(&ron::to_string(e).map_err(|e| e.to_string())?);
            s.push_str(",\n");
        }
        s.push_str("])\n");
        std::fs::write(path, s).map_err(|e| e.to_string())
    }
}

impl Sim {
    pub fn new(world: World, feat: Features) -> Self {
        let mut s = Self {
            base: std::sync::Arc::new(world.terrain.clone()),
            fresh: None,
            world,
            feat,
            queue: Vec::new(),
            seq: 0,
            record: None,
            replay: None,
            events: Vec::new(),
            dirty_tiles_for_voxels: Vec::new(),
            step_ms: 0.0,
            paused: false,
            epoch: 0,
            trees: Trees::default(),
            solids: Vec::new(),
            light: Vec::new(),
            rocks: Vec::new(),
            houses: 0,
        };
        s.solids = s
            .feat
            .houses
            .iter()
            .map(|h| {
                let (x, z) = (h.x as f32 / METER_G as f32, h.z as f32 / METER_G as f32);
                let [w, d] = HOUSE[h.kind as usize];
                Solid {
                    at: Vec3::new(x, s.surface(x, z) + 2.0, z),
                    yaw: h.yaw as f32 / 256.0 * std::f32::consts::TAU,
                    half: Vec3::new(w, 3.0, d),
                }
            })
            .collect();
        s.houses = s.solids.len();
        s.trees = Trees::new(&s.feat.trees, &s.base, s.world.cfg.seed);
        s.trees.refresh(&s.world.terrain, true);
        s
    }

    /// 世界を入れ替える。前の世界に向けて積んだ命令や、描き直しの予定は捨てる。
    pub fn swap(&mut self, w: World) {
        self.world = w;
        self.world.terrain.dirty.fill(true);
        // となりのブロックの分も入っているので、置き換えずに足す
        let all: Vec<_> = self.world.voxels.blocks.keys().copied().collect();
        self.world.voxels.dirty.extend(all);
        self.queue.clear();
        self.events.clear();
        self.dirty_tiles_for_voxels.clear();
        self.seq = 0;
        self.trees.refresh(&self.world.terrain, true);
        self.epoch += 1;
    }

    /// 命令を積む。次の刻みで実行される。
    pub fn push(&mut self, player: u8, machine: u8, kind: EditKind) {
        if self.replay.is_some() {
            return; // 再生中は記録にある命令だけを使う
        }
        self.queue.push(TerrainEdit { tick: self.world.tick, player, machine, seq: self.seq, kind });
        self.seq = self.seq.wrapping_add(1);
    }

    /// 次の刻みで反映される命令。
    #[cfg(test)]
    pub fn waiting(&self) -> impl Iterator<Item = &TerrainEdit> {
        self.queue.iter()
    }

    /// 1刻み進める。
    pub fn step(&mut self) {
        let t = std::time::Instant::now();
        let mut edits = std::mem::take(&mut self.queue);
        if let Some((r, next)) = &mut self.replay {
            edits.clear();
            while *next < r.edits.len() && r.edits[*next].tick <= self.world.tick {
                edits.push(r.edits[*next]);
                *next += 1;
            }
        }
        for e in &mut edits {
            e.tick = self.world.tick;
        }
        if let Some(r) = &mut self.record {
            r.edits.extend(&edits);
            r.ticks = self.world.tick + 1;
        }
        self.world.step(&edits);
        self.events.append(&mut self.world.events);
        self.trees.refresh(&self.world.terrain, false);
        self.seq = 0;
        self.step_ms = t.elapsed().as_secs_f32() * 1000.0;
    }

    pub fn replay_done(&self) -> bool {
        self.replay.as_ref().is_some_and(|(r, _)| self.world.tick >= r.ticks)
    }

    /// 足元の高さ（m）。まわりの4マスをなめらかにつなぐ。
    pub fn ground(&self, p: Vec3) -> f32 {
        let (u, v) = (p.x * 4.0, p.z * 4.0);
        let (x, z) = (u.floor(), v.floor());
        let (a, b) = (u - x, v - z);
        let r = (p.y * METER as f32) as i32;
        let g = |i: i32, j: i32| self.world.ground(x as i32 + i, z as i32 + j, r) as f32 / METER as f32;
        (g(0, 0) * (1.0 - a) + g(1, 0) * a) * (1.0 - b) + (g(0, 1) * (1.0 - a) + g(1, 1) * a) * b
    }

    /// 車輪や足が乗る高さ（m）。`p` は体の足元の高さの点、`up` はそこから上を見る高さ。
    /// 坑内の壁や岩壁の中に入ったマスは、山の表面の高さになってしまうので数えない。全部がそうなら `None`。
    pub fn footing(&self, p: Vec3, up: f32) -> Option<f32> {
        /// これより高いマスは、乗り越える段ではなく壁とみなす（m）
        const WALL: f32 = 1.5;
        let (u, v) = (p.x * 4.0, p.z * 4.0);
        let (x, z) = (u.floor(), v.floor());
        let (a, b) = (u - x, v - z);
        let r = ((p.y + up) * METER as f32) as i32;
        let t = &self.world.terrain;
        let (mut sum, mut all) = (0.0, 0.0);
        for (i, j, w) in [(0, 0, (1.0 - a) * (1.0 - b)), (1, 0, a * (1.0 - b)), (0, 1, (1.0 - a) * b), (1, 1, a * b)] {
            let (cx, cz) = (x as i32 + i, z as i32 + j);
            let y = self.world.ground(cx, cz, r) as f32 / METER as f32;
            let k = cz.clamp(0, t.size as i32 - 1) as usize * t.size + cx.clamp(0, t.size as i32 - 1) as usize;
            // やわらかい土の山には、埋まらずに乗り上げる
            let rock = t.bedrock[k] as f32 / METER as f32 > p.y + WALL;
            if y > p.y + WALL && (rock || y > p.y + 4.0) {
                continue;
            }
            sum += y * w;
            all += w;
        }
        (all > 0.02).then(|| sum / all)
    }

    /// 川や支流の中なら、その水面の高さ（m）。
    pub fn water(&self, p: Vec3) -> Option<f32> {
        let at = [p.x, p.z].map(|v| (v * METER_G as f32) as i64);
        if let Some(q) = self.feat.canals.iter().find_map(|c| c.near(at, sim_core::worldgen::Canal::HALF)) {
            return Some(q.1 as f32 / METER as f32);
        }
        [(&self.feat.river, self.feat.river_half), (&self.feat.stream, self.feat.stream_half)].into_iter().find_map(|(line, half)| {
            let q = line.iter().map(|q| feature_point(*q)).min_by(|a, b| a.xz().distance_squared(p.xz()).total_cmp(&b.xz().distance_squared(p.xz())))?;
            (q.xz().distance(p.xz()) < half as f32 / METER_G as f32 + 2.0).then_some(q.y)
        })
    }

    /// 工事を始める前の、地表の高さ（m）。
    pub fn base_height(&self, x: f32, z: f32) -> f32 {
        smooth_height(&self.base, x, z)
    }

    /// 地表の高さ（m）。坑内は見ない。
    pub fn surface(&self, x: f32, z: f32) -> f32 {
        smooth_height(&self.world.terrain, x, z)
    }
}

/// マスの間をつないだ高さ（m）。
fn smooth_height(t: &sim_core::Terrain, x: f32, z: f32) -> f32 {
    let (u, v) = (x * 4.0, z * 4.0);
    let (i, j) = (u.floor() as i32, v.floor() as i32);
    let (a, b) = (u - u.floor(), v - v.floor());
    let g = |i: i32, j: i32| t.height_clamped(i, j) as f32 / METER as f32;
    (g(i, j) * (1.0 - a) + g(i + 1, j) * a) * (1.0 - b) + (g(i, j + 1) * (1.0 - a) + g(i + 1, j + 1) * a) * b
}

/// m → 命令の座標（g単位）。
pub fn to_g(p: Vec3) -> [i32; 3] {
    [p.x, p.y, p.z].map(|v| (v * METER_G as f32).round() as i32)
}
pub fn len_g(v: f32) -> u16 {
    (v * METER_G as f32).round().clamp(0.0, 65535.0) as u16
}
pub fn dir_g(v: Vec3) -> [i16; 3] {
    quantize_axis(v.into())
}
pub fn dir2_g(v: Vec2) -> [i16; 2] {
    [v.x, v.y].map(|c| (c * 1024.0).round() as i16)
}
/// 命令の座標 → m。
pub fn from_g(p: [i32; 3]) -> Vec3 {
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / METER_G as f32
}

/// 道の端など、地形生成の座標（g単位の x, z と 0.01mm の高さ）を m に直す。
pub fn feature_point(p: [i64; 3]) -> Vec3 {
    Vec3::new(p[0] as f32 / METER_G as f32, p[2] as f32 / METER as f32, p[1] as f32 / METER_G as f32)
}
