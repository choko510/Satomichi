//! 決まった視点を撮影する（`--shots`）。前回の画像と見比べるため、視点は変えない。

use crate::demo;
use crate::sim::Sim;
use crate::ui::{Page, Ui};
use crate::sky::{MainCamera, Sky};
use crate::voxels::VoxelView;
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};

#[derive(Clone, Copy)]
pub struct View {
    pub name: &'static str,
    pub eye: Vec3,
    pub look: Vec3,
    pub hour: f32,
    pub ev: f32,
    pub mist: f32,
}

#[derive(Resource)]
pub struct Shots {
    pub only: Option<String>,
    views: Vec<View>,
    i: usize,
    frames: u32,
    since: f32,
    taken: bool,
}

pub struct ShotsPlugin(pub Option<String>);
impl Plugin for ShotsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Shots { only: self.0.clone(), views: vec![], i: 0, frames: 0, since: 0.0, taken: false })
            .add_systems(Update, run)
            .add_systems(FixedPreUpdate, crate::demo::sweep);
    }
}

pub fn views(sim: &Sim) -> Vec<View> {
    let l = demo::Line::new(sim);
    let g = |x: f32, z: f32, up: f32| Vec3::new(x, sim.surface(x, z) + up, z);
    // 坑口の位置
    let mut s = 40.0;
    while s < l.len()
        && sim.world.terrain.height_clamped((l.at(s).x * 4.0) as i32, (l.at(s).z * 4.0) as i32)
            < ((l.at(s).y + 6.0) * 1e5) as i32
    {
        s += 0.5;
    }
    let mouth = l.at(s);
    let d = l.dir();
    let r = d.cross(Vec3::Y);
    let v = |name, eye, look, hour, ev, mist| View { name, eye, look, hour, ev, mist };
    let face = l.len() * 0.72;
    // 里の道ばた。電線、家、並木を近くで見る
    let road: Vec<Vec3> = sim.feat.roads[2].points.iter().map(|p| Vec3::new(p[0] as f32 / 1024.0, p[2] as f32 / 1e5, p[1] as f32 / 1024.0)).collect();
    let k = road.len() / 2;
    let yard = crate::sim::feature_point(sim.feat.places[0].yard);
    // 工事の道筋に沿った視点：進んだ距離、右、高さ
    let plans = [1, 2, 3, 4].map(|k| crate::cliff::plan(sim, k));
    let over = crate::cliff::across(sim, &plans[0]);
    let mid = plans[3].iter().map(|q| q.p).sum::<Vec3>() / plans[3].len().max(1) as f32;
    let bends = (mid + Vec3::new(-10.0, 52.0, 74.0), mid + Vec3::new(2.0, 0.0, -2.0));
    let on = |k: usize, name, a: [f32; 3], b: [f32; 3], hour| {
        let p = |v: [f32; 3]| {
            let q = crate::finish::at(&plans[k - 1], v[0]).map_or(Vec3::ZERO, |q| q.p + q.right() * v[1] + Vec3::Y * v[2]);
            if sim.world.solid(crate::sim::to_g(q)) || sim.surface(q.x, q.z) < q.y + 2.0 { q.with_y(q.y.max(sim.surface(q.x, q.z) + 1.6)) } else { q }
        };
        v(name, p(a), p(b), hour, 0.0, 0.2)
    };
    // 工事の入口：看板、仮囲い、ゲート
    let way: Vec<Vec3> = sim.feat.roads[1].points.iter().map(|p| crate::sim::feature_point(*p)).collect();
    let beside = |k: usize, side: f32, up: f32| way[k] + (way[k + 1] - way[k]).with_y(0.0).normalize().cross(Vec3::Y) * side + Vec3::Y * up;
    // 工事の道の先。草の土手が川原へ下りる
    let end = way.len() - 1;
    let past = |far: f32, up: f32| way[end] + (way[end] - way[end - 1]).with_y(0.0).normalize() * far + Vec3::Y * up;
    let side = (way[end] - way[end - 1]).with_y(0.0).normalize().cross(Vec3::Y);
    // 集落の側の行き止まり
    let goal = crate::sim::feature_point(sim.feat.places[0].goal);
    let out = (crate::sim::feature_point(sim.feat.roads[2].points[1]) - crate::sim::feature_point(sim.feat.roads[2].points[0])).with_y(0.0).normalize();
    vec![
        v("gate", beside(4, 3.4, 1.7), beside(7, 2.9, 1.3), 13.0, 0.0, 0.2),
        v("verge", past(13.0, 3.2) + side * 13.0, past(2.0, -1.0) + side * 6.0, 14.0, 0.0, 0.2),
        // 用水路：道の側から、角の柵、暗渠の口
        v("canal", g(376.2, 866.0, 1.9), g(374.2, 800.0, 0.0), 10.0, 0.0, 0.2),
        v("canal_end", g(376.9, 893.0, 1.7), g(376.6, 885.0, -0.4), 14.0, 0.0, 0.2),
        v("canal_turn", g(372.0, 936.5, 2.2), g(380.0, 926.0, 0.0), 10.0, 0.0, 0.2),
        v("signs", beside(2, 0.6, 1.6), beside(6, -0.6, 0.9), 11.0, 0.0, 0.2),
        v("closed", goal + out * 10.5 + Vec3::Y * 1.7, goal + out * 4.0 + Vec3::Y * 0.6, 11.0, 0.0, 0.2),
        v("fence", yard + Vec3::new(-8.6, 1.6, -9.0), yard + Vec3::new(-12.6, 0.9, -12.2), 13.0, 0.0, 0.2),
        v("notice", beside(5, 4.4, 1.5), beside(6, 4.6, 1.05), 13.0, 0.0, 0.2),
        v("road", road[k] + Vec3::Y * 1.7, road[k + 4] + Vec3::Y * 5.0, 15.0, 0.0, 0.2),
        v("digger", l.at(face - 13.5) + Vec3::Y * 1.9 + r * 0.6, l.at(face - 4.0) + Vec3::Y * 1.9 - r * 0.8, 9.0, 0.0, 0.2),
        v("yard", l.at(20.0) + Vec3::Y * 2.4 + r * 6.0, l.at(33.0) + Vec3::Y * 1.2 - r * 1.0, 14.6, 0.0, 0.2),
        v("tunnel", l.at(s + 22.0) + Vec3::Y * 1.7 + r * 1.2, l.at(s + 60.0) + Vec3::Y * 2.0, 9.0, 0.0, 0.2),
        v("tunnel_out", l.at(s + 26.0) + Vec3::Y * 1.7, l.at(s - 20.0) + Vec3::Y * 2.0, 9.0, 0.0, 0.2),
        v("portal", mouth - d * 14.0 - r * 4.5 + Vec3::Y * 2.2, mouth + Vec3::Y * 3.2, 14.6, 0.0, 0.2),
        v("valley", g(60.0, 552.0, 60.0), Vec3::new(330.0, 40.0, 842.0), 7.2, 0.0, 0.5),
        v("rock", l.at(s + 14.0) + Vec3::Y * 1.6 + r * 1.0, l.at(s + 16.0) - r * 3.5 + Vec3::Y * 1.8, 9.0, 0.0, 0.0),
        v("forest", g(240.0, 842.0, 1.7), g(262.0, 857.0, 4.5), 9.5, 0.0, 0.4),
        // 広葉樹がいちばん込んだ所。近くの木の形が最も多く重なる
        v("grove", g(556.0, 108.0, 1.7), g(574.0, 118.0, 6.0), 11.0, 0.0, 0.2),
        v("village", g(326.0, 828.0, 9.0), g(372.0, 812.0, 1.0), 16.6, 0.0, 0.3),
        // 昼の山。遠くの木を写真と見比べる
        v("hills", g(326.0, 828.0, 3.0), g(372.0, 812.0, 12.0), 14.5, 0.0, 0.35),
        v("dusk", g(326.0, 828.0, 9.0), g(372.0, 812.0, 3.0), 19.2, 0.0, 0.3),
        v("night", g(326.0, 828.0, 9.0), g(372.0, 812.0, 5.0), 21.5, 0.0, 0.3),
        // 峡谷、川合、奥の集落
        v("gorge", g(130.0, 548.0, 16.0), Vec3::new(166.0, 62.0, 440.0), 14.0, 0.0, 0.3),
        v("join", g(300.0, 330.0, 30.0), Vec3::new(210.0, 58.0, 290.0), 15.0, 0.0, 0.3),
        v("deep", g(610.0, 280.0, 22.0), Vec3::new(530.0, 76.0, 235.0), 15.5, 0.0, 0.3),
        // 崖の道の上、その対岸、奥の集落への道
        on(1, "cliff", [58.0, -1.5, 2.0], [88.0, 2.0, 3.2], 14.5),
        // 崖の道の作業場。切り立った面の岩肌、砂利、水たまり、舗装が一度に入る
        v("site", g(164.0, 517.0, 1.7), g(167.0, 560.0, 3.2), 13.0, 0.0, 0.2),
        v("across", over.0, over.1, 16.0, 0.0, 0.2),
        on(2, "inner", [48.0, -1.0, 2.0], [66.0, 0.5, 3.0], 15.0),
        // 古い隧道の坑門、坑内の石積み、つづら折りの途中と、全体
        on(3, "old", [44.0, -1.0, 2.2], [70.0, 0.0, 3.0], 11.0),
        on(3, "old_in", [78.0, 0.0, 1.7], [94.0, 0.0, 1.8], 11.0),
        on(4, "bends", [64.0, 1.0, 2.2], [92.0, 0.0, 1.6], 10.0),
        v("bends_all", bends.0, bends.1, 15.0, 0.0, 0.3),
        // 法面が折れる角。枠が浮いていないかを見る
        v("corner", yard + Vec3::new(4.0, 2.0, 2.0), yard + Vec3::new(20.0, 5.0, -14.0), 14.6, 0.0, 0.2),
        v("sun", road[k] + Vec3::Y * 3.0, road[k] + Vec3::Y * 3.0 + crate::sky::sun_direction(16.8) * 50.0 - Vec3::Y * 9.0, 16.8, 0.0, 0.2),
        v("spoil", l.at(2.0) + r * 9.0 + Vec3::Y * 4.0, l.at(12.0) + Vec3::Y * 0.0, 9.0, 0.0, 0.2),
    ]
}

/// 模型の接写。`m0a`（重機0番を斜め前から。b は斜め後ろ、c は間近）、`h3a`（家3番）。
fn close_up(sim: &Sim, fleet: &crate::machines::Machines, name: &str) -> Option<View> {
    let (what, side) = (name.get(..1)?, name.get(name.len() - 1..)?);
    let k: usize = name.get(1..name.len() - 1)?.parse().ok()?;
    let (pos, yaw, far, up, hour) = match what {
        "m" => fleet.0.get(k).map(|m| (m.pose.pos, m.pose.yaw, 5.6, 1.9, 14.6))?,
        "h" => sim.feat.houses.get(k).map(|h| {
            let (x, z) = (h.x as f32 / 1024.0, h.z as f32 / 1024.0);
            (Vec3::new(x, sim.surface(x, z), z), h.yaw as f32 / 256.0 * std::f32::consts::TAU, 13.0, 2.2, 14.0)
        })?,
        _ => return None,
    };
    let f = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
    let r = f.cross(Vec3::Y);
    let (mut up, mut aim) = (up, if what == "h" { 2.4 } else { 1.5 });
    let (dir, near) = match side {
        // 運転席のまわりと、足まわり
        "e" => {
            (up, aim) = (2.3, 2.0);
            ((f * 0.7 - r).normalize(), 0.6)
        }
        "f" => {
            (up, aim) = (0.9, 0.55);
            ((r + f * 0.5).normalize(), 0.55)
        }
        "a" => ((f + r * 0.75).normalize(), 1.0),
        "b" => ((-f + r * 0.8).normalize(), 1.0),
        "c" => ((r - f * 0.15).normalize(), 0.62),
        _ => ((f - r * 0.8).normalize(), 1.0),
    };
    let eye = pos + dir * far * near;
    let floor = sim.surface(eye.x, eye.z);
    // 坑内の重機は、山の上ではなく重機と同じ高さから見る
    let eye = eye.with_y(if floor > pos.y + 3.5 { pos.y } else { floor.max(pos.y) } + up);
    Some(View { name: Box::leak(name.to_string().into_boxed_str()), eye, look: pos + Vec3::Y * aim, hour, ev: 0.0, mist: 0.2 })
}

/// 何コマ待ってから撮るか。残像をならす処理が落ち着くまで待つ。
const SETTLE: u32 = 90;

fn run(
    mut commands: Commands,
    mut shots: ResMut<Shots>,
    sim: Option<Res<Sim>>,
    voxels: Res<VoxelView>,
    warm: Res<crate::warm::Warm>,
    mut sky: ResMut<Sky>,
    mut ui: ResMut<Ui>,
    mut cams: Query<&mut Transform, With<MainCamera>>,
    pending: Query<(), With<Screenshot>>,
    time: Res<Time<Real>>,
    fleet: Option<Res<crate::machines::Machines>>,
    mut exit: MessageWriter<AppExit>,
) {
    let (Some(sim), Some(fleet)) = (sim, fleet) else { return };
    if shots.views.is_empty() {
        let only = shots.only.clone();
        // 調べもの用：「名前:目の位置3つ:見る先3つ:時刻」を直接指定できる
        if let Some(o) = only.as_ref().filter(|o| o.contains(':')) {
            for one in o.split(',') {
                let f: Vec<f32> = one.split(':').skip(1).filter_map(|v| v.parse().ok()).collect();
                if let [a, b, c, d, e, g, h] = f[..] {
                    let name: &'static str = Box::leak(one.split(':').next().unwrap_or("view").to_string().into_boxed_str());
                    // 名前が _ で始まるものは、高さを地面から測る
                    let up = |x: f32, y: f32, z: f32| Vec3::new(x, if name.starts_with('_') { y + sim.surface(x, z) } else { y }, z);
                    shots.views.push(View { name, eye: up(a, b, c), look: up(d, e, g), hour: h, ev: 0.0, mist: 0.2 });
                }
            }
        }
        let named: Vec<View> = views(&sim)
            .into_iter()
            .filter(|v| only.as_ref().is_none_or(|o| o.split(',').any(|p| p == v.name)))
            .collect();
        for v in &named {
            // 「名前:座標」の形で、近くの場所を撮り直すときに使う
            info!("視点 {} 目 {:.1} 先 {:.1}", v.name, v.eye, v.look);
        }
        shots.views.extend(named);
        shots.views.extend(only.iter().flat_map(|o| o.split(',')).filter_map(|n| close_up(&sim, &fleet, n)));
    }
    if shots.i >= shots.views.len() {
        if pending.is_empty() {
            exit.write(AppExit::Success);
        }
        return;
    }
    let shots = &mut *shots;
    // 名前に glide を含む2つの視点の間を、歩く速さで進みながら1コマずつ撮る。残像や、形の切り替わりのちらつきを調べる
    if shots.views.len() == 2 && shots.views[0].name.contains("glide") && voxels.is_idle() && warm.ready {
        const STEP: f32 = 0.09;
        let (a, b) = (shots.views[0], shots.views[1]);
        let n = (a.eye.distance(b.eye) / STEP) as u32;
        shots.frames += 1;
        let k = shots.frames.saturating_sub(SETTLE * 2);
        let t = k as f32 / n as f32;
        for mut c in &mut cams {
            *c = Transform::from_translation(a.eye.lerp(b.eye, t)).looking_at(a.look.lerp(b.look, t), Vec3::Y);
        }
        (sky.hour, sky.ev, sky.instant, sky.mist) = (a.hour, a.ev, true, a.mist);
        if k > 0 && k <= n {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("shots/work/glide/{k:03}.jpg")));
        }
        if k > n + 8 && pending.is_empty() {
            exit.write(AppExit::Success);
        }
        return;
    }
    let v = &shots.views[shots.i];
    for mut t in &mut cams {
        *t = Transform::from_translation(v.eye).looking_at(v.look, Vec3::Y);
    }
    sky.hour = v.hour;
    sky.ev = v.ev;
    sky.instant = true;
    sky.mist = v.mist;
    // 「settings:座標」のように名付けると、その場所を背にして、メニューを撮る
    ui.page = match v.name {
        "loading" => Page::Loading,
        "title" => Page::Title,
        "settings" => Page::Settings,
        "about" => Page::About,
        "help" => Page::Help,
        _ => Page::Play,
    };
    ui.hidden = ui.page == Page::Play;
    if !voxels.is_idle() || !warm.ready {
        shots.frames = 0;
        shots.since = time.elapsed_secs();
        return;
    }
    shots.frames += 1;
    let secs = if shots.i == 0 { 2.0 } else { 0.8 };
    if shots.frames < SETTLE || time.elapsed_secs() - shots.since < secs {
        return;
    }
    if !shots.taken {
        shots.taken = true;
        shots.frames = SETTLE;
        let path = format!("shots/work/{}.png", v.name);
        let _ = std::fs::create_dir_all("shots/work");
        info!("撮影 {path}");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path))
            .observe(|_: On<ScreenshotCaptured>| {});
    }
    if shots.frames > SETTLE + 6 {
        shots.frames = 0;
        shots.taken = false;
        shots.since = time.elapsed_secs();
        shots.i += 1;
    }
}
