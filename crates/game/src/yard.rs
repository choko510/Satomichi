//! 工事現場の小物。事務所、足場、看板、バリケードなど。
//! 置くだけのもので、地形には影響しない。足元の土が動いたら、一緒に下がったり傾いたりする。

use crate::mission::{Mission, Stage};
use crate::props::Models;
use crate::sim::{Sim, feature_point};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

/// 通り抜けられないもの：モデル、置き場からの位置（x、z）、向き、半分の大きさ。
#[allow(clippy::type_complexity)]
pub const SOLID: [(&str, [f32; 2], f32, [f32; 3]); 6] = [
    ("office", [-1.5, 17.0], 0.0, [2.7, 1.5, 1.4]),
    ("toilet", [3.4, 17.2], 0.0, [0.45, 1.2, 0.55]),
    ("scaffold", [11.6, 12.2], FRAC_PI_2, [2.8, 3.0, 0.55]),
    ("hbeams", [6.6, -15.0], FRAC_PI_2, [0.9, 0.5, 2.5]),
    ("tank", [5.2, 17.0], 0.4, [0.55, 0.6, 0.55]),
    ("generator", [8.0, 16.8], PI, [0.75, 0.55, 0.36]),
];

/// 開通したら片づけるもの
const UNTIL_OPEN: u8 = 1;
/// 土が動いたら無くなるもの（敷鉄板）
const FLAT: u8 = 2;

#[derive(Component)]
struct Item {
    flag: u8,
    yaw: f32,
    /// はじめの地面の高さ
    base: f32,
}

pub struct YardPlugin;
impl Plugin for YardPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (place, follow).chain().run_if(resource_exists::<Sim>).run_if(resource_exists::<Models>));
    }
}

fn place(mut commands: Commands, sim: Res<Sim>, models: Res<Models>, m: Res<Mission>, old: Query<(Entity, &Item)>, mut made: Local<Option<(u32, bool)>>) {
    let open = m.stage >= Stage::Bus;
    if *made == Some((sim.epoch, open)) {
        return;
    }
    *made = Some((sim.epoch, open));
    for (e, _) in &old {
        commands.entity(e).despawn();
    }
    let mut put = |name: &str, at: Vec3, yaw: f32, flag: u8| {
        if open && flag & UNTIL_OPEN != 0 {
            return;
        }
        // はじめの高さは工事前の地形から決め、読み込んだときも同じに扱う
        let base = sim.base_height(at.x, at.z);
        let e = models.spawn(&mut commands, name, Transform::from_translation(at.with_y(sim.surface(at.x, at.z))).with_rotation(Quat::from_rotation_y(yaw)));
        commands.entity(e).insert(Item { flag, yaw, base });
    };
    let yard = feature_point(sim.feat.yard);
    let y = |x: f32, z: f32| yard + Vec3::new(x, 0.0, z);
    for (name, at, yaw, _) in SOLID {
        put(name, y(at[0], at[1]), yaw, 0);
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
    for (k, side, name) in [(6, 4.6, "sign_work"), (6, -4.3, "sign_stop"), (7, 5.4, "wall_panel"), (7, -5.4, "wall_panel")] {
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
    // 重機が通る道に敷いた鉄板
    for (x, z) in [(-9.0, 2.0), (-9.0, 3.6), (-2.9, 2.0), (-2.9, 3.6)] {
        put("plate_road", y(x, z), FRAC_PI_2, FLAT);
    }
    // 集落の側の行き止まり
    let goal = feature_point(sim.feat.goal);
    let v: Vec<Vec3> = sim.feat.roads[2].points.iter().map(|p| feature_point(*p)).collect();
    let d = (v[1] - v[0]).with_y(0.0).normalize();
    let (r, back) = (d.cross(Vec3::Y), f32::atan2(-d.x, -d.z));
    for (s, side, name) in [(5.0, -1.7, "barricade"), (5.0, 0.0, "barricade"), (5.0, 1.7, "barricade"), (4.2, 3.1, "sign_stop"), (4.0, -3.6, "sign_work"), (6.2, -2.3, "cone"), (6.2, 2.3, "cone"), (6.2, 0.0, "cone")] {
        put(name, goal + d * s + r * side, back + PI * f32::from(name == "none"), UNTIL_OPEN);
    }
}

/// 足元の土に合わせる。
fn follow(mut commands: Commands, sim: Res<Sim>, time: Res<Time>, mut items: Query<(Entity, &Item, &mut Transform)>) {
    let k = 1.0 - (-time.delta_secs() * 8.0).exp();
    for (e, i, mut t) in &mut items {
        let p = t.translation;
        let y = sim.surface(p.x, p.z);
        if i.flag & FLAT != 0 {
            if (y - i.base).abs() > 0.06 {
                commands.entity(e).despawn();
            }
            continue;
        }
        let h = |dx: f32, dz: f32| sim.surface(p.x + dx, p.z + dz);
        let n = Vec3::new(h(-0.6, 0.0) - h(0.6, 0.0), 1.2, h(0.0, -0.6) - h(0.0, 0.6)).normalize();
        let want = Quat::from_rotation_arc(Vec3::Y, Vec3::Y.lerp(n, 0.25).normalize()) * Quat::from_rotation_y(i.yaw);
        if (y - p.y).abs() > 0.003 || t.rotation.angle_between(want) > 0.004 {
            t.translation.y += (y - p.y) * k;
            t.rotation = t.rotation.slerp(want, k);
        }
    }
}
