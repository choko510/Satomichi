//! 工事現場の小物。事務所、足場、看板、バリケードなど。
//! 遊ぶ人が、選んで置く、つかんで動かす、消すことができる。地形には影響しない。
//! 足元の土が動いたら、一緒に下がったり傾いたりする。

use crate::machines::{Machines, wrap};
use crate::mission::{Mission, Stage};
use crate::player::{Notice, Player, Players, Tool};
use crate::props::Models;
use crate::sim::{Sim, Solid, feature_point};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI};

/// 小物の種類。
pub struct Kind {
    /// モデルの名前。保存にも使う
    pub model: &'static str,
    pub label: &'static str,
    /// つかむときと、ぶつかる判定に使う大きさの半分
    pub half: [f32; 3],
    /// 通り抜けられないか
    pub hard: bool,
}
const fn kind(model: &'static str, label: &'static str, half: [f32; 3], hard: bool) -> Kind {
    Kind { model, label, half, hard }
}

/// 選べる小物。ホイールで選ぶ順。
pub const KINDS: [Kind; 30] = [
    kind("cone", "カラーコーン", [0.2, 0.37, 0.2], false),
    kind("barricade", "バリケード", [0.6, 0.41, 0.27], false),
    kind("pipe_guard", "単管バリケード", [0.9, 0.42, 0.28], false),
    kind("drum_guard", "クッションドラム", [0.31, 0.43, 0.31], false),
    kind("animal", "タヌキのバリケード", [0.25, 0.47, 0.27], false),
    kind("barpipe", "バリケードの単管", [0.8, 0.3, 0.1], false),
    kind("conebar", "コーンバー", [0.99, 0.36, 0.12], false),
    kind("fence_safety", "安全フェンス", [0.96, 0.9, 0.3], false),
    kind("wall_panel", "仮囲い", [1.5, 1.5, 0.12], false),
    kind("gate", "ゲート", [2.26, 0.8, 0.1], false),
    kind("sign_work", "お知らせの看板", [0.55, 0.87, 0.25], false),
    kind("sign_keepout", "立入禁止の看板", [0.29, 0.8, 0.28], false),
    kind("sign_vehicle", "工事用車両出入口の看板", [0.29, 0.8, 0.28], false),
    kind("sign_slow", "徐行の看板", [0.29, 0.8, 0.28], false),
    kind("arrow_red", "矢印板（赤）", [0.4, 0.24, 0.24], false),
    kind("arrow_yellow", "矢印板（黄）", [0.4, 0.24, 0.24], false),
    kind("sign_stop", "通行止めの看板", [0.35, 0.85, 0.15], false),
    kind("sign_arrow", "矢印の看板", [0.4, 0.62, 0.25], false),
    kind("sign_permit", "許可票", [0.52, 0.88, 0.15], false),
    kind("office", "現場事務所", [2.7, 1.5, 1.4], true),
    kind("toilet", "仮設トイレ", [0.45, 1.2, 0.55], true),
    kind("scaffold", "足場", [2.8, 3.0, 0.55], true),
    kind("tank", "水タンク", [0.55, 0.6, 0.55], true),
    kind("generator", "発電機", [0.75, 0.55, 0.36], true),
    kind("hbeams", "H形鋼の山", [0.9, 0.5, 2.5], true),
    kind("pipes", "鋼管の束", [0.5, 0.22, 2.05], false),
    kind("bags", "土のう", [1.27, 0.25, 0.41], false),
    kind("bigbag", "大型土のう", [0.57, 0.63, 0.57], false),
    kind("tools", "道具置き", [0.65, 0.54, 0.3], false),
    kind("plate_road", PLATE, [0.76, 0.05, 3.0], false),
];
/// 選んでは置けないが、はじめから置いてあるもの
const OTHERS: [Kind; 1] = [kind("bucket_lamp", "回転灯", [0.12, 0.13, 0.12], false)];
/// 地面と同じように扱うので、敷鉄板を選んでいるときだけつかめる。ほかの小物は上に置ける
const PLATE: &str = "敷鉄板";

fn kind_of(model: &str) -> &'static Kind {
    KINDS.iter().chain(&OTHERS).find(|k| k.model == model).unwrap_or(&KINDS[0])
}

/// 置ける数。描く負担に上限を付ける
pub const MAX: usize = 250;
/// 手が届く距離（m）
pub const REACH: f32 = 14.0;

/// 開通したら片づけるもの
const UNTIL_OPEN: u8 = 1;
/// 土が動いたら無くなるもの（敷鉄板）
const FLAT: u8 = 2;

/// 置いてある小物1つ。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Thing {
    pub model: String,
    pub pos: Vec3,
    pub yaw: f32,
    /// 人が手を付けたものは 0 になり、ひとりでに片づくことがない
    flag: u8,
}
impl Thing {
    pub fn kind(&self) -> &'static Kind {
        kind_of(&self.model)
    }
    fn solid(&self, sim: &Sim) -> Solid {
        solid_at(self.kind(), self.pos.with_y(sim.surface(self.pos.x, self.pos.z)), self.yaw)
    }
}
fn solid_at(k: &Kind, at: Vec3, yaw: f32) -> Solid {
    Solid { at: at + Vec3::Y * k.half[1], yaw, half: Vec3::from_array(k.half) }
}

/// 置いてある小物の一覧。番号は使い回さない。
#[derive(Resource, Clone, Default)]
pub struct Yard {
    pub things: BTreeMap<u32, Thing>,
    /// 変わるたびに増える
    pub rev: u32,
}
impl Yard {
    pub fn new(sim: &Sim) -> Self {
        Self { things: layout(sim).into_iter().enumerate().map(|(i, t)| (i as u32, t)).collect(), rev: 0 }
    }
    pub fn swap(&mut self, things: BTreeMap<u32, Thing>) {
        self.things = things;
        self.rev += 1;
    }
}

/// 通り抜けられない小物の箱。
pub fn boxes(sim: &Sim, things: &[Thing]) -> Vec<Solid> {
    things.iter().filter(|t| t.kind().hard).map(|t| t.solid(sim)).collect()
}

/// 人が小物の道具で今していること。
#[derive(Clone, Copy, Debug, Default)]
pub struct Hand {
    /// 選んでいる種類（[`KINDS`] の番号）
    pub pick: usize,
    /// 見ている向きに対する、小物の向き
    pub turn: f32,
    /// つかんでいる小物
    pub held: Option<u32>,
    /// 指している小物
    pub point: Option<u32>,
    /// 置く場所と向き
    pub spot: Option<(Vec3, f32)>,
    /// 置けない理由
    pub snag: Option<&'static str>,
}

/// 視線と箱の、手前の交点までの距離。
fn hit(s: &Solid, from: Vec3, dir: Vec3) -> Option<f32> {
    let q = Quat::from_rotation_y(-s.yaw);
    let (o, d) = (q * (from - s.at), q * dir);
    let inv = d.map(|v| if v.abs() < 1e-6 { 1e6 } else { 1.0 / v });
    let half = s.half.max(Vec3::splat(0.14));
    let (a, b) = ((-half - o) * inv, (half - o) * inv);
    let (near, far) = (a.min(b).max_element(), a.max(b).min_element());
    (near <= far && far > 0.0).then_some(near.max(0.0))
}

/// 小物の道具。置く、つかむ、向きを変える、消す。60Hz の刻みで動く。
pub fn handle(mut sim: ResMut<Sim>, mut yard: ResMut<Yard>, machines: Res<Machines>, mut players: ResMut<Players>, m: Option<Res<Mission>>, mut say: MessageWriter<Notice>, mut done: Local<Option<(u32, u32)>>) {
    let feet: Vec<Vec3> = players.0.iter().filter(|p| p.on.is_none()).map(|p| p.pos).collect();
    let taken: Vec<u32> = players.0.iter().filter_map(|p| p.hand.held).collect();
    for p in &mut players.0 {
        let i = p.input;
        let h = &mut p.hand;
        if h.held.is_some_and(|k| !yard.things.contains_key(&k)) {
            h.held = None;
        }
        if p.tool != Tool::Prop || p.on.is_some() {
            // 道具を持ち替えたら、つかんでいたものは元の場所に残る
            *h = Hand { pick: h.pick, ..default() };
            continue;
        }
        if i.wheel != 0.0 && h.held.is_none() {
            h.pick = (h.pick as i32 - i.wheel.signum() as i32).rem_euclid(KINDS.len() as i32) as usize;
        }
        if i.turn {
            h.turn = wrap(h.turn + 1.6 / 60.0);
        }
        let ground = if i.hit { i.eye.distance(i.aim) } else { f32::MAX };
        h.point = None;
        if h.held.is_none() {
            let mut best = ground.min(REACH) + 0.3;
            for (k, t) in yard.things.iter().filter(|(k, t)| !taken.contains(k) && (t.kind().label != PLATE || KINDS[h.pick].label == PLATE) && t.pos.distance(i.eye) < REACH + 6.0) {
                if let Some(d) = hit(&t.solid(&sim), i.eye, i.look).filter(|d| *d < best) {
                    (best, h.point) = (d, Some(*k));
                }
            }
        }
        // つかんでいるものは、遠くを見ていても手の届くところに出す
        let at = if ground < REACH { Some(i.aim) } else { h.held.map(|_| p.pos + i.look.with_y(0.0).normalize_or(Vec3::NEG_Z) * 5.0) };
        h.spot = at.filter(|_| h.point.is_none()).map(|q| (q.with_y(sim.surface(q.x, q.z)), wrap(p.yaw + h.turn)));
        let kind = match h.held {
            Some(k) => yard.things[&k].kind(),
            None => &KINDS[h.pick],
        };
        h.snag = h.spot.and_then(|(q, yaw)| {
            let r = Vec2::new(kind.half[0], kind.half[2]).length();
            let s = solid_at(kind, q, yaw);
            // 坑内では、山の表面ではなく床に置くことになるので受け付けない
            if ground < REACH && (i.aim.y - q.y).abs() > 1.2 {
                Some("坑内や壁には置けません")
            } else if sim.solids[..sim.houses].iter().any(|o| o.at.with_y(0.0).distance(q.with_y(0.0)) < r + o.half.x.min(o.half.z)) {
                Some("建物に重なっています")
            } else if kind.hard && machines.0.iter().any(|m| m.pose.pos.distance(q) < r + 2.6) {
                Some("重機に近すぎます")
            } else if kind.hard && feet.iter().any(|f| s.hits(*f + Vec3::Y * 0.3, 0.4)) {
                Some("人に近すぎます")
            } else if h.held.is_none() && yard.things.len() >= MAX {
                Some("これ以上は置けません")
            } else {
                None
            }
        });
        if i.remove
            && let Some(t) = h.held.or(h.point).and_then(|k| yard.things.remove(&k))
        {
            yard.rev += 1;
            (h.held, h.point) = (None, None);
            say.write(Notice(format!("{}を片づけました", t.kind().label)));
        } else if i.cancel {
            h.held = None;
        } else if i.pressed {
            if let Some(k) = h.point {
                // 今の向きのまま持ち上げる
                h.held = Some(k);
                h.turn = wrap(yard.things[&k].yaw - p.yaw);
            } else if let Some(why) = h.snag {
                say.write(Notice(why.into()));
            } else if let Some((pos, yaw)) = h.spot {
                let k = h.held.take().unwrap_or_else(|| yard.things.last_key_value().map_or(0, |(k, _)| k + 1));
                yard.things.insert(k, Thing { model: kind.model.into(), pos, yaw, flag: 0 });
                yard.rev += 1;
            }
        }
    }
    // 開通したら、工事の囲いは片づく。足元の土が動いた敷鉄板も無くなる
    let open = m.is_some_and(|m| m.jobs[0].stage >= Stage::Bus);
    let held: Vec<u32> = players.0.iter().filter_map(|p| p.hand.held).collect();
    let n = yard.things.len();
    if yard.things.values().any(|t| t.flag != 0) {
        yard.things.retain(|k, t| {
            let moved = t.flag & FLAT != 0 && !held.contains(k) && (sim.surface(t.pos.x, t.pos.z) - t.pos.y).abs() > 0.06;
            !(moved || open && t.flag & UNTIL_OPEN != 0)
        });
        yard.rev += u32::from(yard.things.len() != n);
    }
    // ぶつかる判定に反映する
    let now = (sim.epoch, yard.rev);
    if *done != Some(now) {
        *done = Some(now);
        let list: Vec<Thing> = yard.things.values().cloned().collect();
        let add = boxes(&sim, &list);
        let n = sim.houses;
        sim.solids.truncate(n);
        sim.solids.extend(add);
    }
}

#[derive(Component)]
struct Item {
    id: u32,
    model: &'static str,
}
/// これから置く小物の見本（プレイヤー番号）
#[derive(Component)]
struct Ghost(u8, &'static str);

pub struct YardPlugin;
impl Plugin for YardPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (place, follow, ghost).chain().run_if(resource_exists::<Sim>).run_if(resource_exists::<Yard>).run_if(resource_exists::<Models>));
    }
}

/// はじめの並べ方。
fn layout(sim: &Sim) -> Vec<Thing> {
    let mut out = Vec::new();
    // 高さは工事前の地形から決め、読み込んだときも同じに扱う
    let mut put = |name: &str, at: Vec3, yaw: f32, flag: u8| out.push(Thing { model: name.into(), pos: at.with_y(sim.base_height(at.x, at.z)), yaw, flag });
    let yard = feature_point(sim.feat.places[0].yard);
    let y = |x: f32, z: f32| yard + Vec3::new(x, 0.0, z);
    for (name, x, z, yaw) in [("office", -1.5, 17.0, 0.0), ("toilet", 3.4, 17.2, 0.0), ("scaffold", 11.6, 12.2, FRAC_PI_2), ("hbeams", 6.6, -15.0, FRAC_PI_2), ("tank", 5.2, 17.0, 0.4), ("generator", 8.0, 16.8, PI)] {
        put(name, y(x, z), yaw, 0);
    }
    // 置き場の道具
    put("sign_permit", y(-5.4, 16.2), 0.15, 0);
    put("tools", y(1.6, 15.8), 0.0, 0);
    put("bucket_lamp", y(8.0, 16.0), 0.0, 0);
    put("pipes", y(6.4, -12.8), FRAC_PI_2 + 0.05, 0);
    put("bags", y(10.6, -11.0), 0.8, 0);
    for (x, z) in [(-12.4, -14.6), (-11.2, -14.8), (-12.3, -13.4)] {
        put("bigbag", y(x, z), x, 0);
    }
    // 沢へ落ちるふち。土を押す真ん中は空けておく
    for (z, k) in [(-13.6, 0), (-11.8, 0), (-10.0, 0), (9.4, 1), (11.0, 1), (12.6, 1), (14.2, 1)] {
        let at = y(-12.6, z);
        if k == 0 {
            put("fence_safety", at, FRAC_PI_2, 0);
        } else {
            put("animal", at, FRAC_PI_2, 0);
            if z < 14.0 {
                put("barpipe", at + Vec3::Z * 0.8, FRAC_PI_2, 0);
            }
        }
    }
    // 工事用の入口：本道からの分かれ道
    let branch: Vec<Vec3> = sim.feat.roads[1].points.iter().map(|p| feature_point(*p)).collect();
    let on = |k: usize, side: f32| {
        let d = (branch[k + 1] - branch[k]).with_y(0.0).normalize();
        (branch[k] + d.cross(Vec3::Y) * side, f32::atan2(d.x, d.z))
    };
    for (k, side, name) in [(6, 4.6, "sign_work"), (6, -4.3, "sign_stop"), (7, 5.4, "wall_panel"), (7, -5.4, "wall_panel"), (4, 4.4, "sign_vehicle"), (6, -3.4, "sign_keepout"), (3, -4.0, "sign_slow"), (8, 4.3, "drum_guard"), (8, -1.0, "drum_guard")] {
        let (p, a) = on(k, side);
        put(name, p, a, UNTIL_OPEN);
    }
    let (p, a) = on(7, 1.7);
    put("gate", p, a, UNTIL_OPEN);
    for k in 0..4 {
        let (p, a) = on(9 + k * 2, 3.3);
        put("cone", p, a, UNTIL_OPEN);
        let (q, _) = on(9 + k * 2, -3.3);
        put("cone", q, a, UNTIL_OPEN);
    }
    for (k, side) in [(19, 3.5), (19, -3.5)] {
        let (p, a) = on(k, side);
        put("barricade", p, a, UNTIL_OPEN);
    }
    let (p, a) = on(1, 6.0);
    put("sign_arrow", p, a + 0.3, UNTIL_OPEN);
    for (k, side, name) in [(10, -4.6, "pipe_guard"), (12, -4.6, "pipe_guard")] {
        let (p, a) = on(k, side);
        put(name, p, a + FRAC_PI_2, UNTIL_OPEN);
    }
    // 重機が通る道に敷いた鉄板
    for (x, z) in [(-9.0, 2.0), (-9.0, 3.6), (-2.9, 2.0), (-2.9, 3.6)] {
        put("plate_road", y(x, z), FRAC_PI_2, FLAT);
    }
    // 集落の側の行き止まり
    let goal = feature_point(sim.feat.places[0].goal);
    let v: Vec<Vec3> = sim.feat.roads[2].points.iter().map(|p| feature_point(*p)).collect();
    let d = (v[1] - v[0]).with_y(0.0).normalize();
    let (r, back) = (d.cross(Vec3::Y), f32::atan2(-d.x, -d.z));
    for (s, side, name) in [(5.0, -1.7, "barricade"), (5.0, 0.0, "barricade"), (5.0, 1.7, "barricade"), (4.2, 3.1, "sign_stop"), (4.0, -3.6, "sign_work"), (6.2, -2.3, "cone"), (6.2, 2.3, "cone"), (6.2, 0.0, "cone"), (5.6, -0.85, "arrow_red"), (5.6, 0.85, "arrow_yellow"), (4.4, 4.2, "sign_keepout")] {
        put(name, goal + d * s + r * side, back + PI * f32::from(name == "none"), UNTIL_OPEN);
    }
    // 崖の2か所の置き場。奥の壁ぎわに、小さくまとめる
    for (k, p) in sim.feat.places.iter().enumerate().filter(|(_, p)| p.kind.cliff()) {
        let c = feature_point(p.yard);
        let (w, l) = (p.yard_half[0] as f32 / 1024.0, p.yard_half[1] as f32 / 1024.0);
        let y = |x: f32, z: f32| c + Vec3::new(x, 0.0, z);
        for (name, x, z, yaw) in [("office", w - 3.2, l - 1.8, 0.0), ("toilet", w - 7.2, l - 1.4, 0.0), ("sign_permit", w - 8.6, l - 1.6, 0.1), ("bigbag", -w + 1.0, l - 1.4, 0.3), ("bigbag", -w + 2.3, l - 1.2, 1.1), ("tools", 0.2 - k as f32 * 0.6, l - 1.0, 0.0)] {
            put(name, y(x, z), yaw, 0);
        }
    }
    out
}

/// 一覧に合わせて、モデルを出したり消したりする。
fn place(mut commands: Commands, sim: Res<Sim>, models: Res<Models>, yard: Res<Yard>, old: Query<(Entity, &Item)>, mut made: Local<Option<(u32, u32)>>) {
    let now = (sim.epoch, yard.rev);
    if *made == Some(now) {
        return;
    }
    let fresh = made.is_none_or(|m| m.0 != sim.epoch);
    *made = Some(now);
    let mut have = Vec::new();
    for (e, i) in &old {
        if !fresh && yard.things.get(&i.id).is_some_and(|t| t.kind().model == i.model) {
            have.push(i.id);
        } else {
            commands.entity(e).despawn();
        }
    }
    for (id, t) in yard.things.iter().filter(|(id, _)| !have.contains(id)) {
        let at = Transform::from_translation(t.pos.with_y(sim.surface(t.pos.x, t.pos.z))).with_rotation(Quat::from_rotation_y(t.yaw));
        let e = models.spawn(&mut commands, t.kind().model, at);
        commands.entity(e).insert(Item { id: *id, model: t.kind().model });
    }
}

/// 足元の土に合わせる。つかんでいるものは、置く場所へ動かす。
fn follow(sim: Res<Sim>, time: Res<Time>, players: Res<Players>, yard: Res<Yard>, mut items: Query<(&Item, &mut Transform)>) {
    let k = 1.0 - (-time.delta_secs() * 8.0).exp();
    for (i, mut t) in &mut items {
        let Some(thing) = yard.things.get(&i.id) else { continue };
        let held = players.0.iter().find(|p| p.hand.held == Some(i.id)).and_then(|p| p.hand.spot);
        if let Some((at, yaw)) = held {
            // 持ち上げている間は、少し浮かせる
            let q = 1.0 - (-time.delta_secs() * 18.0).exp();
            t.translation = t.translation.lerp(at + Vec3::Y * 0.12, q);
            t.rotation = t.rotation.slerp(Quat::from_rotation_y(yaw), q);
            continue;
        }
        if thing.flag & FLAT != 0 {
            continue;
        }
        let p = thing.pos;
        let y = sim.surface(p.x, p.z);
        let h = |dx: f32, dz: f32| sim.surface(p.x + dx, p.z + dz);
        let n = Vec3::new(h(-0.6, 0.0) - h(0.6, 0.0), 1.2, h(0.0, -0.6) - h(0.0, 0.6)).normalize();
        let want = Quat::from_rotation_arc(Vec3::Y, Vec3::Y.lerp(n, 0.25).normalize()) * Quat::from_rotation_y(thing.yaw);
        let to = p.with_y(y);
        if t.translation.distance(to) > 0.003 || t.rotation.angle_between(want) > 0.004 {
            t.translation = t.translation.lerp(to, k);
            t.rotation = t.rotation.slerp(want, k);
        }
    }
}

/// 置く前の見本を、置く場所に出す。
fn ghost(mut commands: Commands, models: Res<Models>, time: Res<Time>, players: Res<Players>, mut old: Query<(Entity, &Ghost, &mut Transform)>) {
    let want = |p: &Player| p.hand.spot.filter(|_| p.tool == Tool::Prop && p.on.is_none() && p.hand.held.is_none() && p.hand.snag.is_none());
    let mut have = Vec::new();
    for (e, g, mut t) in &mut old {
        match players.0.iter().find(|p| p.id == g.0).and_then(|p| Some((want(p)?, p))) {
            Some(((at, yaw), p)) if KINDS[p.hand.pick].model == g.1 => {
                let q = 1.0 - (-time.delta_secs() * 25.0).exp();
                t.translation = t.translation.lerp(at + Vec3::Y * 0.12, q);
                t.rotation = t.rotation.slerp(Quat::from_rotation_y(yaw), q);
                have.push(g.0);
            }
            _ => commands.entity(e).despawn(),
        }
    }
    for p in players.0.iter().filter(|p| !have.contains(&p.id)) {
        if let Some((at, yaw)) = want(p) {
            let name = KINDS[p.hand.pick].model;
            let e = models.spawn(&mut commands, name, Transform::from_translation(at + Vec3::Y * 0.12).with_rotation(Quat::from_rotation_y(yaw)));
            commands.entity(e).insert(Ghost(p.id, name));
        }
    }
}
