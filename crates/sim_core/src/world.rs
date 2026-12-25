//! 地形、土、崩落、コンベア、舗装をまとめた世界。1刻みずつ進める。

use crate::collapse::Ceiling;
use crate::edit::*;
use crate::flow::{self, FlowScratch};
use crate::geology::*;
use crate::shape::{AXIS, Shape};
use crate::soil::*;
use crate::terrain::Terrain;
use crate::units::*;
use crate::voxel::{C_CELL, FAR, Voxels, air, surf};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 地表までの岩がこれより薄ければ、上まで掘り抜いた扱いにする（0.75m）。
pub const COVER: i32 = 75_000;
/// バケットの容量（3.2m³）。
pub const BUCKET_CAP: u64 = (M3 * 16 / 5) as u64;
/// 岩がほぐれて増える割合（13/10）。
pub const SWELL: (i64, i64) = (13, 10);
/// 標準の岩を掘る速さ（距離の単位、毎刻み）。
const BASE_RATE: u32 = 4;
/// 踏まれたときの沈みやすさ（種類ごと）。締まりきるまでに、土で約9cm、泥で約14cm沈む。
const SINK: [i32; KINDS] = [18, 24, 78, 48, 40, 122, 56, 0];
/// 舗装の厚さ。
pub const PAVE_THICK: i32 = 8_000;
/// 敷いたばかりの舗装と、昔からある舗装の見分け。
pub const FRESH_ROAD: u8 = 255;
pub const OLD_ROAD: u8 = 128;
/// 使われなくなった細い旧道。ひび割れ、コケと草が入っている
pub const ANCIENT_ROAD: u8 = 40;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum CollapseMode {
    #[default]
    Standard,
    /// 崩落なし
    Sandbox,
    /// 厳しめ
    Craftsman,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Config {
    pub seed: u32,
    /// 1辺のマス数
    pub size: u32,
    pub collapse: CollapseMode,
}

impl Default for Config {
    fn default() -> Self {
        Self { seed: 20261222, size: 4096, collapse: CollapseMode::Standard }
    }
}

/// 土の出入りの帳簿。すべて整数で、1単位も失わない。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Ledger {
    /// 掘った岩（ほぐれる前）
    pub rock: i64,
    /// 掘った岩から出た土
    pub loosened: i64,
    /// ほぐし率の計算で余った分（1/10単位）
    pub rem: i64,
    /// 舗装などで外から持ち込んだ材料
    pub imported: i64,
    /// 坑内に積もった崩れた土
    pub rubble: i64,
    /// 崩れた土のうち、まだ置けていない端数
    pub pending: i64,
    /// 川へ落ちて、下流へ流れていった土
    pub washed: i64,
}

/// コンベア。掘った土を坑外へ運ぶ。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Conveyor {
    /// 出口（g単位）
    pub outlet: Option<[i32; 3]>,
    /// ベルトに載っている土
    pub queue: u64,
    /// 直前の刻みに出した量
    pub flowing: u64,
}

/// 舗装の1区間。描画とバスの走行に使う。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct RoadSample {
    pub at: [i32; 3],
    pub dir: [i16; 2],
    pub half: u16,
    pub machine: u8,
    pub tick: u32,
}

/// 命令の結果。重機の手応えと音に使う。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Feedback {
    pub dug: i64,
    pub pushed: i64,
    /// 掘った岩の種類ごとの量
    pub rock: [i64; 4],
    pub paved: u32,
}

/// 見た目と音のための知らせ。地形には影響しない。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SimEvent {
    /// 天井が崩れそう
    Warn { at: [i32; 3] },
    /// 天井が崩れた
    Collapse { at: [i32; 3], volume: i64 },
    /// 地表まで抜けた
    Opened { at: [i32; 3] },
}

pub type Who = (u8, u8);

pub struct World {
    pub cfg: Config,
    pub tick: u32,
    pub terrain: Terrain,
    pub voxels: Voxels,
    pub geology: Geology,
    pub ledger: Ledger,
    /// バケットの中の土（重機ごと）。乗る人が替わっても、土は重機に残る
    pub buckets: BTreeMap<u8, u64>,
    pub conveyor: Conveyor,
    pub roads: Vec<RoadSample>,
    /// 舗装したマス → 仕上がりの高さ
    pub paved: BTreeMap<u32, i32>,
    pub ceiling: Ceiling,
    pub feedback: BTreeMap<Who, Feedback>,
    pub events: Vec<SimEvent>,
    scratch: FlowScratch,
}

impl World {
    /// 平らな地形などから世界を作る（主にテスト用）。
    pub fn from_terrain(cfg: Config, terrain: Terrain) -> Self {
        Self {
            geology: Geology::new(cfg.seed),
            cfg,
            tick: 0,
            terrain,
            voxels: Voxels::default(),
            ledger: Ledger::default(),
            buckets: BTreeMap::new(),
            conveyor: Conveyor::default(),
            roads: Vec::new(),
            paved: BTreeMap::new(),
            ceiling: Ceiling::default(),
            feedback: BTreeMap::new(),
            events: Vec::new(),
            scratch: FlowScratch::default(),
        }
    }

    /// 1刻み進める。命令は番号順に並べ直してから実行するので、渡す順番は結果に影響しない。
    pub fn step(&mut self, edits: &[TerrainEdit]) {
        let mut list: Vec<&TerrainEdit> = edits.iter().collect();
        list.sort_by_key(|e| e.order());
        self.feedback.clear();
        self.events.clear();
        for e in list.into_iter().filter(|e| e.valid()) {
            self.apply(e);
        }
        self.run_conveyor();
        for _ in 0..flow::SUBSTEPS {
            if flow::step(&mut self.terrain, &mut self.scratch) == 0 {
                break;
            }
        }
        self.step_ceiling();
        self.wash();
        self.tick += 1;
    }

    /// 川に落ちた土を、少しずつ下流へ流す。16刻みで川全体をひと回りする。
    fn wash(&mut self) {
        const TURN: usize = 16;
        /// 1回に流れる厚さの上限
        const GULP: i32 = METER * 22 / 100;
        let bed = self.terrain.bed.clone();
        let n = self.terrain.size;
        for &(i, top) in bed.iter().skip(self.tick as usize % TURN).step_by(TURN) {
            let i = i as usize;
            let over = self.terrain.height(i) - top;
            if over <= 0 || self.terrain.soil[i] == 0 {
                continue;
            }
            let v = over.min(GULP).min(self.terrain.soil[i] as i32);
            self.terrain.soil[i] -= v as u32;
            self.ledger.washed += v as i64;
            self.terrain.mark((i % n) as i32, (i / n) as i32);
        }
    }

    /// 掘った土もふくめた、ほぐれた土の総量。
    pub fn loose_total(&self) -> i64 {
        self.terrain.total_soil()
            + self.buckets.values().map(|v| *v as i64).sum::<i64>()
            + self.conveyor.queue as i64
            + self.ledger.rubble
            + self.ledger.pending
            + self.ledger.washed
    }

    /// 地形全体の照合用の値。
    pub fn checksum(&self) -> u64 {
        let l = &self.ledger;
        let mut h = self.terrain.checksum() ^ self.voxels.checksum().rotate_left(17);
        for v in
            [l.rock, l.loosened, l.rem, l.imported, l.rubble, l.pending, l.washed, self.conveyor.queue as i64, self.tick as i64]
        {
            h = (h ^ v as u64).wrapping_mul(0x0000_0100_0000_01B3).rotate_left(9);
        }
        let mut add = |v: u64| h = (h ^ v).wrapping_mul(0x0000_0100_0000_01B3).rotate_left(9);
        let two = |a: i32, b: i32| (a as u32 as u64) << 32 | b as u32 as u64;
        for (k, v) in &self.paved {
            add((*k as u64) << 32 | *v as u32 as u64);
        }
        for (m, v) in &self.buckets {
            add((*m as u64) << 48 | *v);
        }
        if let Some(o) = self.conveyor.outlet {
            add(two(o[0], o[1]));
            add(o[2] as u64);
        }
        for r in &self.roads {
            add(two(r.at[0], r.at[1]));
            add(two(r.at[2], (r.dir[0] as i32) << 16 | r.dir[1] as u16 as i32));
            add((r.half as u64) << 40 | (r.machine as u64) << 32 | r.tick as u64);
        }
        for k in &self.ceiling.check {
            add(k.iter().fold(0, |s, v| s << 16 | *v as u16 as u64));
        }
        for (k, t) in &self.ceiling.weak {
            add(two(k[0], k[1]));
            add(two(k[2], *t as i32));
        }
        h
    }

    fn apply(&mut self, e: &TerrainEdit) {
        let who = (e.player, e.machine);
        match e.kind {
            EditKind::Dig { shape, power, sink } => self.dig(who, &shape, power, sink),
            EditKind::Dump { at, radius, amount } => {
                let have = self.buckets.get(&who.1).copied().unwrap_or(0);
                let n = have.min(amount as u64);
                if n > 0 {
                    self.buckets.insert(who.1, have - n);
                    self.deposit(at, radius as i32, n, Kind::Muck);
                }
            }
            EditKind::Blade { at, dir, half_width, grade, cut } => self.blade(who, at, dir, half_width, grade, cut),
            EditKind::Compact { at, dir, half, amount } => self.compact(at, dir, half, amount),
            EditKind::Shotcrete { at, radius } => self.shotcrete(at, radius as i32),
            EditKind::Outlet { at } => self.conveyor.outlet = Some(at),
            EditKind::Flush => {
                let n = std::mem::take(&mut self.conveyor.queue);
                match self.conveyor.outlet {
                    Some(at) if n > 0 => self.deposit(self.above(at), METER_G * 4, n, Kind::Muck),
                    _ => self.conveyor.queue = n,
                }
            }
            EditKind::Pave { at, dir, half, grade } => self.pave_rect(who, at, dir, half, grade, FRESH_ROAD),
        }
    }

    /// 岩をほぐして土の量に直す。端数は次へ繰り越す。
    pub(crate) fn swell(&mut self, rock: i64) -> i64 {
        let t = rock * SWELL.0 + self.ledger.rem;
        self.ledger.rock += rock;
        self.ledger.rem = t % SWELL.1;
        self.ledger.loosened += t / SWELL.1;
        t / SWELL.1
    }

    /// 出てきた土を行き先へ送る。
    fn send(&mut self, who: Who, loose: i64, sink: Sink, at: [i32; 3]) {
        if loose <= 0 {
            return;
        }
        match sink {
            Sink::Bucket => *self.buckets.entry(who.1).or_default() += loose as u64,
            Sink::Conveyor => self.conveyor.queue += loose as u64,
            Sink::Ground => self.deposit(at, METER_G * 9 / 10, loose as u64, Kind::Muck),
        }
    }

    fn rate(&self, power: u16, scale: u32) -> i32 {
        // 端数を刻み番号でならし、平均の速さを正確に保つ
        let q = power as u32 * BASE_RATE * scale / 256;
        let t = self.tick & 255;
        (((t + 1) * q >> 8) - (t * q >> 8)) as i32
    }

    pub(crate) fn dig(&mut self, who: Who, shape: &Shape, power: u16, sink: Sink) {
        if sink == Sink::Bucket && self.buckets.get(&who.1).copied().unwrap_or(0) >= BUCKET_CAP {
            return;
        }
        let ay = shape.ay();
        let reach = shape.reach();
        const MARGIN: i32 = 2;
        let lo = shape.center.map(|c| (c - reach).div_euclid(G) - MARGIN);
        let hi = shape.center.map(|c| (c + reach).div_euclid(G) + 1 + MARGIN);
        let rates = Rock::ALL.map(|r| self.rate(power, r.dig_rate()));
        let soft = self.rate(power, 768);
        // 舗装は、下の土よりずっと硬い
        let tough = self.rate(power, 24);
        let ny = (hi[1] - lo[1] + 1) as usize;
        let mut s = vec![0i32; ny];
        let (mut fb, mut rock, mut loose) = (Feedback::default(), 0i64, 0i64);
        let mut voxel_changes: Vec<([i32; 3], i8)> = Vec::new();
        let mut columns: Vec<(i32, i32)> = Vec::new();

        for z in lo[2]..=hi[2] {
            for x in lo[0]..=hi[0] {
                if !self.terrain.inside(x, z)
                    || x < 2
                    || z < 2
                    || x > self.terrain.size as i32 - 3
                    || z > self.terrain.size as i32 - 3
                {
                    continue;
                }
                let i = self.terrain.idx(x, z);
                let h = self.terrain.height(i);
                if lo[1] * CELL > h {
                    continue;
                }
                let (mut first, mut last) = (None, 0);
                for (k, v) in s.iter_mut().enumerate() {
                    let y = lo[1] + k as i32;
                    let p = [x * G - shape.center[0], y * G - shape.center[1], z * G - shape.center[2]];
                    *v = shape.sdf(p, ay) / (G / C_CELL);
                    if *v < 0 {
                        first.get_or_insert(k);
                        last = k;
                    }
                }
                // 形がこの列で占める高さの範囲
                let span = first.map(|f| {
                    let y0 = if f == 0 {
                        lo[1] * CELL
                    } else {
                        (lo[1] + f as i32) * CELL - CELL * -s[f] / (s[f - 1] - s[f]).max(1)
                    };
                    (y0, (lo[1] + last as i32 + 1) * CELL)
                });
                let open = match span {
                    Some((_, y1)) => y1 + COVER >= h,
                    None => shape.center[1].div_euclid(G) * CELL >= h,
                };
                if open {
                    let Some((y0, _)) = span else { continue };
                    if y0 >= h {
                        continue;
                    }
                    let want = h - y0;
                    let soil = self.terrain.soil[i] as i32;
                    let hard = self.terrain.kind(i) == Kind::Asphalt;
                    let from_soil = want.min(soil).min(if hard { tough } else { soft } * (CELL / 16));
                    let mut from_rock = 0;
                    if from_soil == soil && want > soil {
                        let y = self.terrain.bedrock[i].div_euclid(CELL);
                        let r = self.geology.rock(x, y, z);
                        from_rock = (want - soil).min(rates[r as usize] * (CELL / 16));
                        fb.rock[r as usize] += from_rock as i64;
                    }
                    if from_soil + from_rock == 0 {
                        continue;
                    }
                    self.terrain.soil[i] -= from_soil as u32;
                    self.terrain.bedrock[i] -= from_rock;
                    let m = self.terrain.meta[i];
                    let mut k = if self.terrain.soil[i] > 0 { LOOSENED[kind_of(m) as usize & 7] } else { kind_of(m) };
                    if hard {
                        // 舗装の厚さを抜くまでは、舗装のまま
                        let top = self.paved.get(&(i as u32)).copied().unwrap_or(h);
                        if top - self.terrain.height(i) < PAVE_THICK {
                            k = Kind::Asphalt as u8;
                        } else {
                            self.paved.remove(&(i as u32));
                        }
                    }
                    self.terrain.meta[i] = pack(k, moisture_of(m), compaction_of(m), 255);
                    self.terrain.mark(x, z);
                    // 天井いっぱいまで積もっていた崩れた土は、もうほぐれている
                    let again = self.clear_above(x, z, h);
                    loose += from_soil as i64 + again;
                    rock += (from_rock as i64 - again).max(0);
                    columns.push((x, z));
                } else {
                    let mut hit = false;
                    for (k, &v) in s.iter().enumerate() {
                        if v > 2 * C_CELL {
                            continue;
                        }
                        let y = lo[1] + k as i32;
                        let c = self.voxels.get(x, y, z) as i32;
                        if v >= c || y * CELL > h {
                            continue;
                        }
                        let new = if v >= 0 {
                            v
                        } else if self.exposed(x, y, z) {
                            let sf = self.voxels.get_surf(x, y, z);
                            let r = if surf::is_rubble(sf) { soft } else { rates[self.geology.rock(x, y, z) as usize] };
                            v.max(c.min(16) - r)
                        } else {
                            c.min(C_CELL)
                        };
                        if new < c {
                            voxel_changes.push(([x, y, z], new.max(-127) as i8));
                            hit |= new < 0;
                        }
                    }
                    if hit {
                        columns.push((x, z));
                    }
                }
            }
        }

        for ([x, y, z], c) in voxel_changes {
            let (r, a) = self.carve([x, y, z], c as i32);
            rock += r;
            loose += a;
            if r > 0 {
                fb.rock[self.geology.rock(x, y, z) as usize] += r;
            }
        }
        fb.dug = rock + loose;
        let out = self.swell(rock) + loose;
        let back = shape.az;
        let at = [shape.center[0] - back[0] as i32 * 2, shape.center[1], shape.center[2] - back[2] as i32 * 2];
        self.send(who, out, sink, at);
        for (x, z) in columns {
            self.settle_column(x, z);
        }
        let f = self.feedback.entry(who).or_default();
        f.dug += fb.dug;
        for k in 0..4 {
            f.rock[k] += fb.rock[k];
        }
    }

    /// マスを距離 `c` まで空ける。出てきた岩と、崩れた土の量を返す。
    pub(crate) fn carve(&mut self, [x, y, z]: [i32; 3], c: i32) -> (i64, i64) {
        let (old, sf) = (self.voxels.get(x, y, z) as i32, self.voxels.get_surf(x, y, z));
        let cut = (air(c) - air(old)) as i64;
        // 崩れた土は岩の上に積もっているので、先に出てくる
        let left = surf::rubble_in(c, sf);
        let loose = (surf::rubble_in(old, sf) - left) as i64;
        // 吹き付けの表面は、削られたら元の岩に戻る
        let keep = if cut == 0 || left > 0 { sf } else { surf::RAW };
        // 球の中心は i8 に収まらない。丸めずに直すと、あふれて岩に化ける
        self.voxels.set(x, y, z, c.clamp(-127, 127) as i8, keep);
        self.ceiling.touch(x, y, z);
        (cut - loose, self.take_rubble(loose))
    }

    /// 坑内に積もった崩れた土の台帳から引く。前の版の保存では、マスの合計のほうが多いことがある。
    fn take_rubble(&mut self, n: i64) -> i64 {
        let n = n.min(self.ledger.rubble);
        self.ledger.rubble -= n;
        n
    }

    /// 空間に面しているか。面していない岩は掘れない（表面から順に削れる）。
    fn exposed(&self, x: i32, y: i32, z: i32) -> bool {
        [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)].iter().any(|(dx, dy, dz)| {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            self.voxels.get(nx, ny, nz) < 0 || ny * CELL > self.terrain.height_clamped(nx, nz)
        }) || self.voxels.get(x, y, z) < 0
    }

    /// 地表より上のボクセルを初期値へ戻す。後で土が積もっても空洞が残らない。
    fn clear_above(&mut self, x: i32, z: i32, old_h: i32) -> i64 {
        let h = self.terrain.height(self.terrain.idx(x, z));
        self.erase(x, z, h.div_euclid(CELL) + 1..=old_h.div_euclid(CELL) + 2)
    }

    /// 1列のマスを初期値へ戻す。そこにあった崩れた土は台帳から引き、量を返す。
    fn erase(&mut self, x: i32, z: i32, ys: std::ops::RangeInclusive<i32>) -> i64 {
        let mut rubble = 0;
        for y in ys {
            rubble += surf::rubble_in(self.voxels.get(x, y, z) as i32, self.voxels.get_surf(x, y, z)) as i64;
            self.voxels.set(x, y, z, FAR, 0);
        }
        self.take_rubble(rubble)
    }

    /// 掘ったマスの上の岩が薄くなったら、床まで落とす。
    fn settle_column(&mut self, x: i32, z: i32) {
        let i = self.terrain.idx(x, z);
        let h = self.terrain.height(i);
        let top = h.div_euclid(CELL);
        let Some(y) = (top - 2..=top).rev().find(|y| self.voxels.get(x, *y, z) < 0) else {
            return;
        };
        let floor = self.voxels.floor_below(x, y, z, 160).unwrap_or(h.min(y * CELL));
        let roof = self.voxels.ceiling_above(x, y, z, 4).unwrap_or(h).min(h);
        // 残っていた薄い岩は、ほぐれて土になる
        let crust = (h - roof.max(floor)).max(0);
        // 床に積もっていた崩れた土は、地表の土として数え直す。岩のまま残すと、次に掘ったときに、もう一度ほぐれて増える
        let mut rubble = 0;
        if floor < self.terrain.bedrock[i] {
            let top = floor.div_euclid(CELL) + 1;
            let low = (top - 160..top).rev().find(|y| !surf::is_rubble(self.voxels.get_surf(x, *y, z))).unwrap_or(top - 161);
            rubble = self.erase(x, z, low + 1..=top);
            self.terrain.bedrock[i] = floor - rubble as i32;
        }
        // 床から上は、積もった土と空になる。床と新しい地表の間にも、空洞を残さない
        let hung = self.erase(x, z, floor.div_euclid(CELL) + 1..=h.div_euclid(CELL) + 2);
        let rock = (crust as i64 - self.terrain.soil[i] as i64 - hung).max(0);
        self.terrain.soil[i] += (self.swell(rock) + rubble + hung) as u32;
        let m = self.terrain.meta[i];
        self.terrain.meta[i] =
            pack(if self.terrain.soil[i] > 0 { Kind::Muck as u8 } else { kind_of(m) }, moisture_of(m), 0, 255);
        self.terrain.mark(x, z);
        self.events.push(SimEvent::Opened { at: [x * G, h_to_g(floor), z * G] });
    }

    /// 円の中へ土を均等に置く。置いた量は必ず `amount` と一致する。
    pub(crate) fn deposit(&mut self, at: [i32; 3], radius: i32, amount: u64, kind: Kind) {
        let (cx, cz) = (at[0], at[2]);
        let mut cells = Vec::new();
        let r = radius.div_euclid(G) + 1;
        let (ix, iz) = (cx.div_euclid(G), cz.div_euclid(G));
        for z in iz - r..=iz + r {
            for x in ix - r..=ix + r {
                let (dx, dz) = (x * G - cx, z * G - cz);
                if self.terrain.inside(x, z) && dx * dx + dz * dz <= radius * radius {
                    cells.push((x, z));
                }
            }
        }
        // 地中で落とした土は、コンベアに載せる
        let buried = cells.is_empty() || {
            let m = self.terrain.size as i32 - 1;
            let (x, z) = (ix.clamp(0, m), iz.clamp(0, m));
            self.voxels.get(x, at[1].div_euclid(G), z) < 0
        };
        if buried {
            self.conveyor.queue += amount;
            return;
        }
        let n = cells.len() as u64;
        for (k, (x, z)) in cells.into_iter().enumerate() {
            let v = amount / n + u64::from((k as u64) < amount % n);
            self.add_soil(x, z, v as u32, kind as u8);
        }
    }

    fn add_soil(&mut self, x: i32, z: i32, v: u32, kind: u8) {
        if v == 0 {
            return;
        }
        let i = self.terrain.idx(x, z);
        let m = self.terrain.meta[i];
        let k = if v > 60 || self.terrain.soil[i] == 0 { kind } else { kind_of(m) };
        self.terrain.soil[i] += v;
        self.terrain.meta[i] = pack(k, moisture_of(m), 0, 255);
        self.terrain.mark(x, z);
    }

    /// `at` の真下の地表の、すぐ上。
    fn above(&self, at: [i32; 3]) -> [i32; 3] {
        let m = self.terrain.size as i32 - 1;
        let (x, z) = (at[0].div_euclid(G).clamp(0, m), at[2].div_euclid(G).clamp(0, m));
        [at[0], h_to_g(self.terrain.height_clamped(x, z)) + G, at[2]]
    }

    fn run_conveyor(&mut self) {
        let c = &mut self.conveyor;
        c.flowing = 0;
        let Some(at) = c.outlet else { return };
        if c.queue == 0 {
            return;
        }
        // ベルトの長さのぶん、少し遅れて出てくる
        let n = (c.queue / 40 + 200).min(c.queue).min(M3 as u64);
        c.queue -= n;
        c.flowing = n;
        let top = self.above(at);
        // 多いときは、広い範囲へばらまく
        let wide = (n * METER_G as u64 / M3 as u64) as i32;
        self.deposit(top, METER_G * 3 / 4 + wide, n, Kind::Muck);
    }

    /// 長方形の中のマスを、前後 `v`、左右 `u`（g単位）とともに列挙する。
    fn rect(&self, at: [i32; 2], dir: [i16; 2], hu: i32, v0: i32, v1: i32) -> Vec<(i32, i32, i32, i32)> {
        let (dx, dz) = (dir[0] as i32, dir[1] as i32);
        let r = (isqrt((hu * hu + v0.abs().max(v1.abs()).pow(2)) as u32) as i32).div_euclid(G) + 1;
        let (cx, cz) = (at[0].div_euclid(G), at[1].div_euclid(G));
        let mut out = Vec::new();
        for z in cz - r..=cz + r + 1 {
            for x in cx - r..=cx + r + 1 {
                if !self.terrain.inside(x, z) {
                    continue;
                }
                let (px, pz) = (x * G - at[0], z * G - at[1]);
                let v = (px * dx + pz * dz) >> 10;
                let u = (-px * dz + pz * dx) >> 10;
                if u.abs() <= hu && v >= v0 && v <= v1 {
                    out.push((x, z, u, v));
                }
            }
        }
        out
    }

    fn blade(&mut self, who: Who, at: [i32; 3], dir: [i16; 2], half_width: u16, grade: i16, cut: u16) {
        // 刃の高さがそのマスの地表よりずっと下なら、そこは崖か坑内なので触らない
        const REACH: i32 = 250_000;
        let step = |d: i16| (d as i32 * 3 + 512) >> 10;
        let (ox, oz) = (step(dir[0]), step(dir[1]));
        let mut moves = Vec::new();
        for (x, z, _, v) in self.rect([at[0], at[2]], dir, half_width as i32, -G * 3 / 2, G) {
            let i = self.terrain.idx(x, z);
            let plane = g_to_h(at[1] + (grade as i32 * v >> 10));
            let excess = self.terrain.height(i) - plane;
            let (tx, tz) = (x + ox, z + oz);
            if excess <= 0 || excess > REACH || !self.terrain.inside(tx, tz) {
                continue;
            }
            let j = self.terrain.idx(tx, tz);
            if self.terrain.height(j) - plane > REACH {
                continue;
            }
            let from_soil = (self.terrain.soil[i] as i32).min(excess).min(METER * 3 / 2);
            let from_rock = (excess - from_soil).min(cut as i32);
            let from_rock = if from_soil == self.terrain.soil[i] as i32 { from_rock.max(0) } else { 0 };
            if from_soil + from_rock > 0 {
                moves.push((x, z, tx, tz, from_soil, from_rock));
            }
        }
        let mut pushed = 0i64;
        for (x, z, tx, tz, soil, rock) in moves {
            let i = self.terrain.idx(x, z);
            // 前のマスから届いた土が混ざっていても、運ぶ量は計算したときの値を使う
            let k = LOOSENED[kind_of(self.terrain.meta[i]) as usize & 7];
            self.terrain.soil[i] -= soil as u32;
            self.terrain.bedrock[i] -= rock;
            let m = self.terrain.meta[i];
            self.terrain.meta[i] = pack(k, moisture_of(m), compaction_of(m).saturating_add(24), 200);
            self.terrain.mark(x, z);
            let out = self.swell(rock as i64) + soil as i64;
            pushed += out;
            self.add_soil(tx, tz, out as u32, if soil > rock { k } else { Kind::Muck as u8 });
        }
        self.feedback.entry(who).or_default().pushed += pushed;
    }

    /// 踏み固める。まだ締まっていない土は沈み、沈んだ分は両わきへ盛り上がる（轍）。
    fn compact(&mut self, at: [i32; 2], dir: [i16; 2], half: [u16; 2], amount: u8) {
        let hu = half[0] as i32;
        let cells = self.rect(at, dir, hu, -(half[1] as i32), half[1] as i32);
        let mut moves = Vec::new();
        for (x, z, u, _) in cells {
            let i = self.terrain.idx(x, z);
            let m = self.terrain.meta[i];
            let k = match kind_of(m) {
                7 => continue,
                0 | 1 if compaction_of(m) > 200 => Kind::Dirt as u8,
                k => k,
            };
            if self.terrain.soil[i] == 0 || compaction_of(m) == 255 {
                continue;
            }
            // 締まるほど沈まなくなる。湿った土は、乾いた土の倍ほど沈む
            let loose = (255 - compaction_of(m)) as i32 * amount as i32;
            let sink = (loose * SINK[kind_of(m) as usize & 7] / 256 * (128 + moisture_of(m) as i32)) >> 8;
            let sink = sink.min(self.terrain.soil[i] as i32 / 4);
            // 端から1マスおきに2マス分、外側へ分ける
            let side = if u >= 0 { 1 } else { -1 };
            if sink > 0 {
                moves.push((i, sink, [1, 2].map(|n| {
                    let d = side * (hu + n * G - G / 4) - u;
                    let px = x + ((-d * dir[1] as i32 >> 10) + G / 2).div_euclid(G);
                    let pz = z + ((d * dir[0] as i32 >> 10) + G / 2).div_euclid(G);
                    (px, pz)
                }), (x, z), k));
            }
            self.terrain.meta[i] = pack(
                k,
                moisture_of(m),
                compaction_of(m).saturating_add(amount),
                fresh_of(m).saturating_sub(amount / 2),
            );
            let n = self.terrain.tiles();
            let t = z as usize / TILE * n + x as usize / TILE;
            // 締めるだけなら崩れやすくはならないので、流れの計算は起こさない
            self.terrain.touched[t] = true;
            self.terrain.dirty[t] = true;
        }
        for (i, sink, to, (x, z), k) in moves {
            let h = self.terrain.height(i);
            // 崖や舗装の上へは寄せない
            let ok = |w: &World, (px, pz): (i32, i32)| {
                w.terrain.inside(px, pz) && {
                    let j = w.terrain.idx(px, pz);
                    (w.terrain.height(j) - h).abs() < CELL && w.terrain.kind(j) != Kind::Asphalt
                }
            };
            if !to.iter().all(|p| ok(self, *p)) {
                continue;
            }
            self.terrain.soil[i] -= sink as u32;
            self.terrain.mark(x, z);
            for ((px, pz), v) in to.into_iter().zip([sink - sink / 3, sink / 3]) {
                let j = self.terrain.idx(px, pz);
                let m = self.terrain.meta[j];
                self.terrain.soil[j] += v as u32;
                // 盛り上がった土は、踏んだ土と同じ種類でゆるい
                let k = if v > 60 && LOOSENED[k as usize & 7] == k { k } else { kind_of(m) };
                self.terrain.meta[j] = pack(k, moisture_of(m), compaction_of(m).saturating_sub(4), fresh_of(m));
                self.terrain.mark(px, pz);
            }
        }
    }

    fn shotcrete(&mut self, at: [i32; 3], radius: i32) {
        let lo = at.map(|c| (c - radius).div_euclid(G));
        let hi = at.map(|c| (c + radius).div_euclid(G) + 1);
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                for x in lo[0]..=hi[0] {
                    let d = [x * G - at[0], y * G - at[1], z * G - at[2]];
                    if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > radius * radius {
                        continue;
                    }
                    let c = self.voxels.get(x, y, z);
                    if (-40..60).contains(&c) && self.voxels.get_surf(x, y, z) == surf::RAW {
                        self.voxels.set(x, y, z, c, surf::SHOTCRETE);
                        self.ceiling.touch(x, y, z);
                    }
                }
            }
        }
    }

    /// `age` は舗装の新しさ（締まりの欄に入れる）。見た目だけに使う。
    pub(crate) fn pave_rect(&mut self, who: Who, at: [i32; 3], dir: [i16; 2], half: [u16; 2], grade: i16, age: u8) {
        const FIT: i32 = 60_000; // 60cmまでの凹凸はならす
        let mut done = 0;
        let hu = half[0] as i32;
        for (x, z, u, v) in self.rect([at[0], at[2]], dir, hu, -(half[1] as i32), half[1] as i32) {
            let i = self.terrain.idx(x, z);
            let plane = g_to_h(at[1] + (grade as i32 * v >> 10));
            let h = self.terrain.height(i);
            let diff = plane - h;
            if diff.abs() <= FIT {
                if diff >= 0 {
                    self.terrain.soil[i] += diff as u32;
                    self.ledger.imported += diff as i64;
                } else {
                    // 削った分は路肩へ寄せる
                    let soil = (-diff).min(self.terrain.soil[i] as i32);
                    let rock = -diff - soil;
                    self.terrain.soil[i] -= soil as u32;
                    self.terrain.bedrock[i] -= rock;
                    let out = self.swell(rock as i64) + soil as i64;
                    let side = (hu + METER_G * 3 / 4) * if u >= 0 { 1 } else { -1 } - u;
                    let sx = x + ((-side * dir[1] as i32 >> 10) + G / 2).div_euclid(G);
                    let sz = z + ((side * dir[0] as i32 >> 10) + G / 2).div_euclid(G);
                    if self.terrain.inside(sx, sz) && (self.terrain.height_clamped(sx, sz) - plane) < METER {
                        self.add_soil(sx, sz, out as u32, Kind::Muck as u8);
                    } else {
                        self.conveyor.queue += out as u64;
                    }
                }
                let lack = PAVE_THICK - self.terrain.soil[i] as i32;
                if lack > 0 {
                    self.terrain.bedrock[i] -= lack;
                    self.terrain.soil[i] += lack as u32;
                    self.ledger.imported += lack as i64;
                }
                self.terrain.meta[i] = pack(Kind::Asphalt as u8, 0, age, 0);
                self.terrain.mark(x, z);
            } else {
                // 坑内の床
                let y = (plane + METER).div_euclid(CELL);
                let Some(floor) = self.voxels.floor_below(x, y, z, 12) else {
                    continue;
                };
                if (floor - plane).abs() > FIT {
                    continue;
                }
                let (mut rock, mut again) = (0i64, 0i64);
                let py = plane.div_euclid(CELL);
                for yy in py - 3..=py + 3 {
                    let (c, sf) = (self.voxels.get(x, yy, z) as i32, self.voxels.get_surf(x, yy, z));
                    let val = ((plane - yy * CELL) / (CELL / C_CELL)).clamp(-127, 127);
                    let new = if yy * CELL <= plane { c.max(val) } else { c.min(val) };
                    let top = (yy - py).abs() <= 1;
                    let (cut, had) = ((air(new) - air(c)) as i64, surf::rubble_in(c, sf) as i64);
                    // 舗装に替わるマスと、路盤で埋めるマスの崩れた土は、先にどける。もうほぐれている
                    let left = if top || cut < 0 { 0 } else { surf::rubble_in(new, sf) as i64 };
                    let dug = if cut > 0 { had - surf::rubble_in(new, sf) as i64 } else { 0 };
                    rock += cut.max(0) - dug;
                    again += self.take_rubble(had - left);
                    let sf = match sf {
                        _ if top => surf::ASPHALT,
                        s if left == 0 && surf::is_rubble(s) => surf::RAW,
                        s => s,
                    };
                    self.voxels.set(x, yy, z, new as i8, sf);
                }
                let out = self.swell(rock) + again;
                self.conveyor.queue += out as u64;
            }
            done += 1;
            self.paved.insert(i as u32, plane);
        }
        if done > 0 {
            self.roads.push(RoadSample { at, dir, half: half[0], machine: who.1, tick: self.tick });
            self.feedback.entry(who).or_default().paved += done;
        }
    }

    /// `y_ref` の高さにいるものから見た、足元の高さ（0.01mm）。坑内なら坑内の床。
    pub fn ground(&self, x: i32, z: i32, y_ref: i32) -> i32 {
        let h = self.terrain.height_clamped(x, z);
        if y_ref + METER * 3 / 2 >= h && self.voxels.get(x, y_ref.div_euclid(CELL), z) >= 0 {
            return h;
        }
        let y = y_ref.div_euclid(CELL);
        for up in [1, 2, 0, 3, 4, 5, 6] {
            if let Some(f) = self.voxels.floor_below(x, y + up, z, 60) {
                return f;
            }
        }
        h
    }

    /// 地点が岩や土の中か。g単位。
    pub fn solid(&self, p: [i32; 3]) -> bool {
        let q = p.map(|v| (v + G / 2).div_euclid(G));
        let m = self.terrain.size as i32 - 1;
        let (x, z) = (q[0].clamp(0, m), q[2].clamp(0, m));
        g_to_h(p[1]) < self.terrain.height_clamped(x, z) && self.voxels.get(x, q[1], z) >= 0
    }
}

/// 小数の向きを命令用の整数に直す。
pub fn quantize_axis(v: [f32; 3]) -> [i16; 3] {
    v.map(|c| (c * AXIS as f32).round() as i16)
}
