//! 保存と読み込み。地形は `sim_core` の保存形式、それ以外は読める文字（RON）で書く。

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

const MAGIC: &[u8; 4] = b"STM3";

#[derive(Serialize, Deserialize)]
struct Meta {
    players: Vec<Who>,
    machines: Vec<(Vec3, f32, [f32; 4], bool)>,
    placed: Placed,
    mission: Mission,
    hour: f32,
    mist: f32,
    belt: Vec<Vec3>,
    /// 離れた場所で掘っている間の、もとの現場のベルト
    #[serde(default)]
    home: Option<crate::site::Home>,
    /// 今いない現場のベルト
    #[serde(default)]
    kept: std::collections::BTreeMap<usize, crate::site::Home>,
    /// 現場の小物。無い保存（古い版）では、はじめの並べ方にする
    #[serde(default)]
    yard: Option<std::collections::BTreeMap<u32, crate::yard::Thing>>,
    /// 倒れた木の番号（古い版の保存だけにある）
    #[serde(default, skip_serializing)]
    fallen: Vec<u32>,
    /// 倒れた木の位置
    #[serde(default)]
    felled: Vec<[i32; 2]>,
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
    dir().join(if bot { "bot3.sav" } else { "satomichi3.sav" })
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
    pub yard: ResMut<'w, crate::yard::Yard>,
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
            home: self.belt.home.clone(),
            kept: self.belt.kept.clone(),
            yard: Some(self.yard.things.clone()),
            fallen: Vec::new(),
            felled: self.sim.trees.fallen(),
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
        self.load_from(&slot())
    }
    pub fn load_from(&mut self, path: &std::path::Path) -> Result<(), String> {
        let b = std::fs::read(path).map_err(|e| e.to_string())?;
        let bad = || "保存データを読めません".to_string();
        if b.get(..4) != Some(MAGIC) {
            return Err(bad());
        }
        let n = u32::from_le_bytes(b.get(4..8).ok_or_else(bad)?.try_into().map_err(|_| bad())?) as usize;
        let head = std::str::from_utf8(b.get(8..8 + n).ok_or_else(bad)?).map_err(|_| bad())?;
        let meta: Meta = ron::from_str(head).map_err(|e| e.to_string())?;
        if meta.mission.now >= meta.mission.jobs.len() || meta.mission.jobs.iter().any(|j| j.place >= self.sim.feat.places.len()) {
            return Err(bad());
        }
        let world = World::load(&b[8 + n..], (*self.sim.base).clone())?;
        self.sim.swap(world);
        self.sim.trees.lay_old(&meta.fallen);
        self.sim.trees.lay(&meta.felled);
        let things = meta.yard.unwrap_or_else(|| crate::yard::Yard::new(&self.sim).things);
        self.yard.swap(things);
        *self.placed = meta.placed;
        *self.mission = meta.mission;
        for j in &mut self.mission.jobs {
            j.cliff.plan = crate::cliff::plan(&self.sim, j.place);
        }
        // 開通のあとの、時刻が進む途中だったかもしれない
        (self.sky.hour, self.sky.speed) = (meta.hour, 0.0);
        self.sky.mist = meta.mist;
        (self.belt.path, self.belt.home, self.belt.kept) = (meta.belt, meta.home, meta.kept);
        self.belt.tidy(&self.sim);
        *self.machines = crate::machines::park(&self.sim, self.mission.now);
        for (m, (pos, yaw, a, lights)) in self.machines.0.iter_mut().zip(meta.machines) {
            m.restore(pos, yaw, a);
            m.lights = lights;
        }
        for w in meta.players {
            if let Some(p) = self.players.0.iter_mut().find(|p| p.id == w.id) {
                p.reset(w.pos, w.yaw);
                (p.pitch, p.tool) = (w.pitch, w.tool);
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
        let cfg = self.sim.world.cfg; // 崩落の設定は引き継ぐ
        let fresh = match &self.sim.fresh {
            Some(b) => World::load(b, (*self.sim.base).clone()).ok(),
            None => None,
        };
        let Some(mut w) = fresh else { return };
        w.cfg = cfg;
        self.sim.swap(w);
        let things = crate::yard::Yard::new(&self.sim).things;
        self.yard.swap(things);
        *self.placed = Placed::new(&self.sim, 0);
        *self.mission = Mission::new(&self.sim);
        self.belt.clear();
        let hour = Sky::default().hour;
        (self.sky.hour, self.sky.speed) = (hour, 0.0);
        *self.machines = crate::machines::park(&self.sim, 0);
        let (at, yaw) = spawn_point(&self.sim, 0);
        for p in &mut self.players.0 {
            p.reset(at, yaw);
        }
    }
}

/// 場所 `k` で、最初に立つ場所と向き。
pub fn spawn_point(sim: &Sim, k: usize) -> (Vec3, f32) {
    let place = &sim.feat.places[k];
    let yard = crate::sim::feature_point(place.yard);
    if place.kind.cliff() {
        // 置き場の手前から、重機と、これから切る崖を見る
        let to = crate::sim::feature_point(place.line[place.line.len() / 6]);
        let at = yard + Vec3::new(-1.6, 0.0, place.yard_half[1] as f32 / 1024.0 - 1.6);
        let d = to - at;
        return (at.with_y(sim.surface(at.x, at.z)), f32::atan2(-d.x, -d.z));
    }
    let at = yard + Vec3::new(-14.0, 0.0, 3.0);
    (at.with_y(sim.surface(at.x, at.z)), -std::f32::consts::FRAC_PI_2 + 0.1)
}
