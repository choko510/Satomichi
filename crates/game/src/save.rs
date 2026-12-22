//! 保存と読み込み。地形は `sim_core` の保存形式、それ以外は読める文字（RON）で書く。

use crate::foliage::Forest;
use crate::machines::Machines;
use crate::mission::Mission;
use crate::player::{Placed, Players, Tool};
use crate::sim::Sim;
use crate::site::Belt;
use crate::sky::Sky;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sim_core::World;
use std::path::PathBuf;

const MAGIC: &[u8; 4] = b"STM1";

#[derive(Serialize, Deserialize)]
struct Meta {
    players: Vec<Who>,
    machines: Vec<(Vec3, f32, [f32; 4], bool)>,
    placed: Placed,
    mission: Mission,
    hour: f32,
    mist: f32,
    belt: Vec<Vec3>,
}
#[derive(Serialize, Deserialize)]
struct Who {
    id: u8,
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    on: Option<usize>,
    tool: Tool,
}

/// 保存先。実行ファイルと一緒に持ち運べるよう、素材フォルダの隣に置く。
pub fn dir() -> PathBuf {
    crate::textures::asset_dir().join("../saves")
}
/// 自動操作のときは、遊ぶ人の保存に触らない。
pub static FOR_BOT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn slot() -> PathBuf {
    let bot = FOR_BOT.load(std::sync::atomic::Ordering::Relaxed);
    dir().join(if bot { "bot.sav" } else { "satomichi.sav" })
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct Everything<'w> {
    pub sim: ResMut<'w, Sim>,
    pub machines: ResMut<'w, Machines>,
    pub players: ResMut<'w, Players>,
    pub placed: ResMut<'w, Placed>,
    pub mission: ResMut<'w, Mission>,
    pub sky: ResMut<'w, Sky>,
    pub belt: ResMut<'w, Belt>,
    pub forest: Option<ResMut<'w, Forest>>,
}

impl Everything<'_> {
    pub fn save(&self) -> Result<(), String> {
        let meta = Meta {
            players: self
                .players
                .0
                .iter()
                .map(|p| Who { id: p.id, pos: p.pos, yaw: p.yaw, pitch: p.pitch, on: p.on, tool: p.tool })
                .collect(),
            machines: self.machines.0.iter().map(|m| (m.pose.pos, m.pose.yaw, m.j.a, m.lights)).collect(),
            placed: self.placed.clone(),
            mission: self.mission.clone(),
            hour: self.sky.hour,
            mist: self.sky.mist,
            belt: self.belt.path.clone(),
        };
        let head = ron::to_string(&meta).map_err(|e| e.to_string())?;
        let mut b = MAGIC.to_vec();
        b.extend((head.len() as u32).to_le_bytes());
        b.extend(head.as_bytes());
        b.extend(self.sim.world.save());
        std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
        // 書いている途中で止まっても前の保存が残るよう、別の名前で書いてから置き換える
        let tmp = slot().with_extension("tmp");
        std::fs::write(&tmp, b).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, slot()).map_err(|e| e.to_string())
    }

    pub fn load(&mut self) -> Result<(), String> {
        let b = std::fs::read(slot()).map_err(|e| e.to_string())?;
        let bad = || "保存データを読めません".to_string();
        if b.get(..4) != Some(MAGIC) {
            return Err(bad());
        }
        let n = u32::from_le_bytes(b.get(4..8).ok_or_else(bad)?.try_into().map_err(|_| bad())?) as usize;
        let head = std::str::from_utf8(b.get(8..8 + n).ok_or_else(bad)?).map_err(|_| bad())?;
        let meta: Meta = ron::from_str(head).map_err(|e| e.to_string())?;
        let world = World::load(&b[8 + n..], (*self.sim.base).clone())?;
        self.replace(world);
        *self.placed = meta.placed;
        *self.mission = meta.mission;
        self.sky.hour = meta.hour;
        self.sky.mist = meta.mist;
        self.belt.path = meta.belt;
        for (m, (pos, yaw, a, lights)) in self.machines.0.iter_mut().zip(meta.machines) {
            m.place(pos, yaw);
            m.j.a = a;
            m.lights = lights;
            m.driver = None;
        }
        for w in meta.players {
            if let Some(p) = self.players.0.iter_mut().find(|p| p.id == w.id) {
                p.teleport(w.pos);
                (p.yaw, p.pitch, p.tool) = (w.yaw, w.pitch, w.tool);
                p.on = w.on.filter(|i| *i < self.machines.0.len());
                if let Some(i) = p.on {
                    self.machines.0[i].driver = Some(p.id);
                }
            }
        }
        Ok(())
    }

    /// 最初からやり直す。
    pub fn restart(&mut self) {
        let mut cfg = self.sim.world.cfg;
        cfg.collapse = self.sim.world.cfg.collapse;
        let fresh = match &self.sim.fresh {
            Some(b) => World::load(b, (*self.sim.base).clone()).ok(),
            None => None,
        };
        let Some(mut w) = fresh else { return };
        w.cfg = cfg;
        self.replace(w);
        *self.placed = Placed::new(&self.sim);
        *self.mission = Mission::default();
        self.belt.path.clear();
        let hour = Sky::default().hour;
        (self.sky.hour, self.sky.speed) = (hour, 0.0);
        *self.machines = crate::machines::park(&self.sim);
        let (at, yaw) = spawn_point(&self.sim);
        for p in &mut self.players.0 {
            p.on = None;
            p.teleport(at);
            (p.yaw, p.pitch) = (yaw, 0.0);
        }
    }

    fn replace(&mut self, mut w: World) {
        // 前の世界で掘ったところも、描き直す
        let old: Vec<_> = self.sim.world.voxels.blocks.keys().copied().collect();
        let new: Vec<_> = w.voxels.blocks.keys().copied().collect();
        w.voxels.dirty.extend(old);
        w.voxels.dirty.extend(new);
        w.terrain.dirty.fill(true);
        self.sim.world = w;
        self.sim.events.clear();
        if let Some(f) = &mut self.forest {
            f.revive();
        }
    }
}

/// 最初に立つ場所と向き。
pub fn spawn_point(sim: &Sim) -> (Vec3, f32) {
    let at = crate::sim::feature_point(sim.feat.yard) + Vec3::new(-14.0, 0.0, 3.0);
    (at.with_y(sim.surface(at.x, at.z)), -std::f32::consts::FRAC_PI_2 + 0.1)
}
