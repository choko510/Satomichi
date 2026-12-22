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
    pub changed_for_trees: Vec<[i16; 2]>,
    /// 直前の計算にかかった時間（ミリ秒）
    pub step_ms: f32,
    pub paused: bool,
    /// 建物など、通り抜けられない箱
    pub solids: Vec<Solid>,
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
}

const HOUSE: [[f32; 2]; 3] = [[5.3, 3.7], [4.2, 3.2], [3.5, 2.7]];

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
            changed_for_trees: Vec::new(),
            step_ms: 0.0,
            paused: false,
            solids: Vec::new(),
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
        s
    }

    /// 命令を積む。次の刻みで実行される。
    pub fn push(&mut self, player: u8, machine: u8, kind: EditKind) {
        if self.replay.is_some() {
            return; // 再生中は記録にある命令だけを使う
        }
        self.queue.push(TerrainEdit { tick: self.world.tick, player, machine, seq: self.seq, kind });
        self.seq = self.seq.wrapping_add(1);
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

    /// 工事を始める前の、地表の高さ（m）。
    pub fn base_height(&self, x: f32, z: f32) -> f32 {
        self.base.height_clamped((x * 4.0) as i32, (z * 4.0) as i32) as f32 / METER as f32
    }

    /// 地表の高さ（m）。坑内は見ない。
    pub fn surface(&self, x: f32, z: f32) -> f32 {
        let (u, v) = (x * 4.0, z * 4.0);
        let (i, j) = (u.floor() as i32, v.floor() as i32);
        let (a, b) = (u - u.floor(), v - v.floor());
        let g = |i: i32, j: i32| self.world.terrain.height_clamped(i, j) as f32 / METER as f32;
        (g(i, j) * (1.0 - a) + g(i + 1, j) * a) * (1.0 - b) + (g(i, j + 1) * (1.0 - a) + g(i + 1, j + 1) * a) * b
    }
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
