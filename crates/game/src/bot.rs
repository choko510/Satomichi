//! 自動で遊ぶ人。人と同じ [`Input`] だけを書き、依頼を最初から最後まで終えられるかを確かめる。
//! 計測（`--bench`）と、記録の見本（`--record`）にも使う。作業の代行ではなく、開発用の道具。

use crate::Args;
use crate::machines::{Kind, Machines, wrap};
use crate::mission::{Mission, Stage, markers};
use crate::player::{Tool, board};
use crate::sim::{Sim, feature_point};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use std::collections::VecDeque;

#[derive(Clone, Debug)]
enum Step {
    Wait(f32),
    /// 置き場から外を見る
    Look(f32, f32),
    Use(Tool),
    /// 道具を1回使う
    Click(Vec3),
    Hold(f32),
    /// 壁に手が届くところまで、点へ向かって歩く
    Walk(Vec3),
    /// 保存を別の名前で取っておく、取っておいた保存に戻す
    Keep,
    Kept,
    Board(Kind),
    Leave,
    Outside(bool),
    /// 直線に沿って、貫通するまで掘る
    Tunnel,
    /// 点へ走る。刃や舗装を使うかどうか
    Drive(Vec3, bool),
    /// 道の形になるまで、押してならす
    Shape,
    Pave,
    /// 坑内を歩きながら、壁と天井を吹き付ける
    Coat,
    /// 型枠台車を押して、壁を全部作る
    Form,
    /// 照明を全部付ける
    Lamps,
    /// 線を引く
    Line,
    Ride,
    Hour(f32),
    Save,
    Load,
    Restart,
    Shot(&'static str),
    /// 地面を少し削りながら、点へ押していく
    Push(Vec3),
    /// 宙から、点を見る
    Eye(Vec3, Vec3),
    /// 上から見る。もう一度で戻る
    Above,
    /// 小物の種類を選ぶ
    Pick(usize),
    /// 点を見る
    Aim(Vec3),
    /// 指している小物を消す
    Remove,
    /// 画面を開く（見た目の確認用）
    Page(crate::ui::Page),
}

#[derive(Resource)]
pub struct Bot {
    steps: VecDeque<Step>,
    t: f32,
    k: usize,
    pub done: bool,
    best: f32,
    stuck: f32,
    zone: (f32, f32),
    tidy: usize,
    /// 歩いていて進めない秒数、横へよける残り、前の刻みの場所
    jam: (f32, f32, Vec3),
    /// 保存したときの照合値
    saved: Option<u64>,
}

pub struct BotPlugin;
impl Plugin for BotPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, begin.run_if(resource_added::<Sim>))
            .add_systems(FixedPreUpdate, act.run_if(resource_exists::<Bot>).run_if(|w: Res<crate::warm::Warm>, mut on: Local<bool>| {
                *on |= w.ready;
                *on
            }))
            .add_systems(Update, finish.run_if(resource_exists::<Bot>));
    }
}

fn begin(mut commands: Commands, args: Res<Args>, mut sim: ResMut<Sim>, mut time: ResMut<Time<Virtual>>) {
    if args.speed > 0.0 {
        time.set_relative_speed(args.speed);
        time.set_max_delta(std::time::Duration::from_secs_f32(0.25 * args.speed.max(1.0)));
    }
    if args.record.is_some() {
        sim.record = Some(crate::sim::Replay { config: sim.world.cfg, ..default() });
    }
    let (a, _) = markers(&sim);
    let (start, goal) = (feature_point(sim.feat.start), feature_point(sim.feat.goal));
    let line = (goal - start).with_y(0.0).normalize();
    // 終わった重機は、道をふさがないように集落側の脇へどける
    let aside = |k: f32| goal + line * 3.0 + line.cross(Vec3::Y) * k;
    use Step::*;
    let mut s = vec![
        Wait(3.0),
        Look(-1.45, -0.05),
        Wait(1.0),
        Shot("start"),
        Board(Kind::Digger),
        Wait(1.0),
        Shot("cab"),
        Outside(true),
        Tunnel,
        Shot("through"),
        Leave,
        Save,
    ];
    let what = args.bot.as_deref().unwrap_or("all");
    if what == "rest" {
        s = vec![Load, Wait(1.0)];
    }
    if what == "look" {
        // 夕方が進むあいだを、続けて撮る
        s = vec![Load, Wait(1.0)];
        for n in ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"] {
            s.extend([Shot(n), Wait(6.0)]);
        }
    } else if what == "hands" {
        // 手持ちの道具を一通り使う。壁を掘り、吹き付け、灯りを置き、夜にする
        let wall = start + line * 52.0 + line.cross(Vec3::Y) * 6.0 + Vec3::Y * 1.2;
        let floor = start + line * 41.0 + line.cross(Vec3::Y) * 5.0;
        s = vec![Wait(3.0), Walk(wall), Use(Tool::Drill), Hold(6.0), Shot("a"), Use(Tool::Spray), Hold(3.0), Shot("b"), Use(Tool::Lamp), Click(floor)];
        s.extend([Wait(0.5), Use(Tool::Outlet), Click(start + line * 8.0), Wait(1.0), Look(-1.45, -0.05), Hour(20.5), Wait(4.0), Shot("c"), Walk(start + line * 4.0 + Vec3::Y * 1.5), Shot("d"), Hour(24.0), Wait(4.0), Shot("e")]);
    } else if what == "again" {
        // 保存、読み込み、最初からやり直す、がゲームの中で正しく働くか
        let wall = start + line * 52.0 + line.cross(Vec3::Y) * 6.0 + Vec3::Y * 1.2;
        let floor = start + line * 49.0 + line.cross(Vec3::Y) * 4.0;
        s = vec![Wait(3.0), Walk(wall), Use(Tool::Drill), Hold(4.0), Use(Tool::Lamp), Click(floor), Wait(1.0), Shot("a"), Wait(0.5), Save];
        s.extend([Use(Tool::Drill), Hold(6.0), Shot("b"), Wait(0.5), Load, Wait(2.0), Shot("c"), Wait(0.5), Restart, Wait(3.0), Shot("d"), Wait(0.5)]);
    } else if what == "pages" {
        use crate::ui::Page as P;
        s = vec![Wait(1.0), Page(P::Title), Wait(5.0), Shot("a"), Wait(0.5)];
        for (n, p) in [("b", P::Settings), ("c", P::Help), ("d", P::Pause)] {
            s.extend([Page(p), Wait(1.0), Shot(n), Wait(0.5)]);
        }
    } else if what == "flicker" {
        // 題字の視点が動くあいだを続けて撮り、夜の窓や屋根が点滅しないか見る
        s = vec![Wait(1.0), Page(crate::ui::Page::Title), Hour(22.0), Wait(8.0)];
        for n in ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"] {
            s.extend([Shot(n), Wait(0.35)]);
        }
    } else if what == "props" {
        // 小物を置く、つかんで動かす、消す
        let yard = feature_point(sim.feat.yard);
        let at = |x: f32, z: f32| yard + Vec3::new(x, 0.0, z);
        s = vec![Wait(2.0), Look(-1.5, -0.25), Use(Tool::Prop), Pick(12), Aim(at(-6.0, 3.0)), Wait(1.0), Shot("a"), Click(at(-6.0, 3.0)), Pick(0)];
        for k in 0..5 {
            s.push(Click(at(-9.0, 0.5 + k as f32 * 1.1)));
        }
        s.extend([Aim(at(-9.0, 1.6) + Vec3::Y * 0.3), Wait(0.5), Shot("b"), Click(at(-9.0, 1.6) + Vec3::Y * 0.3), Aim(at(-10.5, 1.0)), Wait(1.0), Shot("c"), Click(at(-10.5, 1.0)), Aim(at(-6.0, 1.7) + Vec3::Y * 1.2), Wait(0.5), Remove, Wait(0.8), Shot("d"), Wait(0.5)]);
    } else if what == "push" {
        // 履帯の跡、押される土の粒、上から見る視点を撮る
        let yard = feature_point(sim.feat.yard);
        let at = |x: f32, z: f32| yard + Vec3::new(x, 0.0, z);
        s = vec![Wait(1.0), Board(Kind::Dozer), Drive(at(6.0, 6.0), false), Eye(at(-8.6, 8.6) + Vec3::Y * 1.7, at(-5.6, 5.2) + Vec3::Y * 0.3), Push(at(-1.5, 5.2)), Shot("a"), Push(at(-3.0, 5.0)), Shot("b"), Above];
        s.extend([Drive(at(-2.0, -6.0), false), Look(0.9, -0.35), Wait(0.6), Shot("c"), Wait(0.3), Above, Wait(2.5), Shot("d"), Wait(0.5)]);
    } else if what == "line" {
        s = vec![Load, Wait(1.0), Walk(start), Line, Shot("line"), Ride, Shot("done")];
    } else if what == "finish" {
        // 舗装まで終えた保存から、仕上げだけを通す
        s = vec![Kept, Load, Wait(1.0), Walk(start), Coat, Shot("coated"), Walk(start), Form, Shot("lined"), Lamps, Shot("lit"), Walk(start), Line, Shot("line"), Ride, Shot("done")];
    } else if what == "pave" {
        s = vec![Load, Wait(1.0), Board(Kind::Paver), Pave, Shot("paved"), Leave, Save, Ride, Shot("done")];
    } else if what != "dig" {
        s.extend([Board(Kind::Digger), Drive(goal, false), Drive(aside(9.0), false), Leave, Board(Kind::Dozer), Shot("dozer"), Shape, Shot("shaped"), Drive(goal - line * 4.0, false), Drive(aside(-9.0), false), Leave, Save, Board(Kind::Paver), Pave, Shot("paved"), Leave, Save, Keep, Walk(start), Coat, Shot("coated"), Save, Walk(start), Form, Shot("lined"), Save, Lamps, Shot("lit"), Save, Walk(start), Line, Shot("line"), Save, Ride, Shot("done")]);
    }
    let _ = a;
    commands.insert_resource(Bot { steps: s.into(), t: 0.0, k: 0, done: false, best: 0.0, stuck: 0.0, zone: (0.0, 0.0), tidy: 0,
        jam: (0.0, 1.0, Vec3::ZERO), saved: None });
}

fn finish(
    bot: Res<Bot>,
    args: Res<Args>,
    mut sim: ResMut<Sim>,
    m: Res<Mission>,
    pending: Query<(), With<Screenshot>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !bot.done || !pending.is_empty() {
        return;
    }
    info!("自動操作 終わり：{:?} {}刻み（{:.1}分）", m.stage, sim.world.tick, sim.world.tick as f32 / 3600.0);
    if let (Some(path), Some(mut r)) = (&args.record, sim.record.take()) {
        r.ticks = sim.world.tick;
        r.checksum = Some(sim.world.checksum());
        match r.save(std::path::Path::new(path)) {
            Ok(()) => info!("記録 {path} 命令{}個", r.edits.len()),
            Err(e) => error!("記録できません：{e}"),
        }
    }
    exit.write(AppExit::Success);
}

fn act(mut commands: Commands, mut bot: ResMut<Bot>, mut all: crate::save::Everything, mut ui: ResMut<crate::ui::Ui>, mut local: ResMut<crate::player::Local>) {
    let bot = &mut *bot;
    if let Some(Step::Page(page)) = bot.steps.front() {
        ui.page = *page;
        local.auto = false;
        bot.steps.pop_front();
        return;
    }
    if let Some(Step::Restart) = bot.steps.front() {
        all.restart();
        info!("やり直し {:?} 灯り{} 掘った塊{} {}刻み", all.mission.stage, all.placed.lamps.len(), all.sim.world.voxels.blocks.len(), all.sim.world.tick);
        bot.steps.pop_front();
        return;
    }
    if let Some(s @ (Step::Save | Step::Load)) = bot.steps.front() {
        let saving = matches!(s, Step::Save);
        let before = all.sim.world.checksum();
        let r = if saving { all.save() } else { all.load() };
        let now = all.sim.world.checksum();
        if saving {
            bot.saved = Some(now);
        } else if let Some(want) = bot.saved {
            let same = if now == want { "一致" } else { "不一致" };
            info!("読み込み 保存時{want:016x} 直前{before:016x} 読んだ後{now:016x} {same} 灯り{}", all.placed.lamps.len());
        }
        if let Err(e) = r {
            error!("{e}");
        }
        // 道の縦断（計画の高さとの差）
        let (a, b) = (feature_point(all.sim.feat.start), feature_point(all.sim.feat.goal));
        let n = a.distance(b) as i32 / 4;
        let v: Vec<String> = (0..=n)
            .map(|k| {
                let q = a.lerp(b, k as f32 / n as f32);
                format!("{:.0}:{:+.1}/{:+.1}", q.x, all.sim.ground(q + Vec3::Y * 1.0) - q.y, all.sim.surface(q.x, q.z) - q.y)
            })
            .collect();
        info!("縦断 {}", v.join(" "));
        bot.steps.pop_front();
        return;
    }
    if let Some(Step::Eye(at, to)) = bot.steps.front() {
        local.fly = Some(crate::player::Fly::toward(*at, *to));
        bot.steps.pop_front();
        return;
    }
    if let Some(Step::Above) = bot.steps.front() {
        let eye = all.players.0.first().map_or(Vec3::ZERO, |p| p.pos);
        local.fly = match local.fly {
            Some(_) => None,
            None => Some(crate::player::Fly::above(&all.sim, Transform::from_translation(eye))),
        };
        bot.steps.pop_front();
        return;
    }
    let crate::save::Everything { sim, machines, players, mission: m, placed, sky, .. } = &mut all;
    let dt = 1.0 / 60.0;
    let Some(p) = players.0.first_mut() else { return };
    let Some(step) = bot.steps.front().cloned() else {
        bot.done = true;
        return;
    };
    p.input.go = Vec2::ZERO;
    p.input.primary = false;
    p.input.secondary = false;
    p.input.run = false;
    p.input.board = false;
    bot.t += dt;
    let mut next = false;
    let look_at = |p: &mut crate::player::Player, base: f32, at: Vec3| {
        let d = at - p.input.eye;
        p.yaw = wrap(f32::atan2(-d.x, -d.z) - base);
        p.pitch = d.y.atan2(d.xz().length());
    };
    let start = feature_point(sim.feat.start);
    let goal = feature_point(sim.feat.goal);
    let line = (goal - start).with_y(0.0).normalize();
    let grade = (goal.y - start.y) / (goal - start).xz().length();
    let road_y = |q: Vec3| start.y + (q - start).dot(line) * grade;
    let side = line.cross(Vec3::Y);
    // 沢から置き場へ、ゆるく上がってからトンネルへ下りる
    let fill_y = |q: Vec3| road_y(q) + ((q - start).dot(line) / 22.0).clamp(0.0, 1.0) * (1.0 - ((q - start).dot(line) / 100.0).clamp(0.0, 1.0)) * 1.4;
    match step {
        Step::Wait(s) => next = bot.t > s,
        Step::Hold(s) => {
            p.input.primary = true;
            next = bot.t > s;
        }
        Step::Look(y, x) => {
            (p.yaw, p.pitch) = (y, x);
            next = true;
        }
        Step::Walk(to) => {
            look_at(p, 0.0, to);
            p.input.go.y = 1.0;
            p.input.run = p.pos.distance(to) > 9.0;
            let wall = p.input.hit && p.input.eye.distance(p.input.aim) < 2.6 && p.pos.distance(to) < 6.0;
            next = p.pos.distance(to) < 2.0 || wall || bot.t > 60.0;
            if next {
                info!("歩いた先 {:.1} 狙いまで {:.1}m", p.pos, p.input.eye.distance(p.input.aim));
            }
        }
        Step::Use(t) => {
            p.tool = t;
            next = true;
        }
        Step::Pick(k) => {
            p.hand.pick = k;
            next = true;
        }
        Step::Aim(at) => {
            look_at(p, 0.0, at);
            next = bot.t > 0.3;
        }
        Step::Remove => {
            p.input.remove = true;
            next = true;
        }
        Step::Click(at) => {
            look_at(p, 0.0, at);
            if bot.t > 0.3 {
                p.input.pressed = true;
                next = true;
            }
        }
        Step::Board(kind) => {
            let Some(i) = machines.0.iter().position(|m| m.kind == kind) else { return };
            let to = machines.0[i].pose.pos;
            if p.near == Some(i) || bot.t > 60.0 {
                if p.near != Some(i) {
                    warn!("{}まで歩けないので、そばへ移します", kind.name());
                    p.near = Some(i);
                }
                board(p, machines, sim, &mut |_| {});
                next = p.on.is_some();
            } else {
                look_at(p, 0.0, to + Vec3::Y * 1.5);
                p.input.go.y = 1.0;
                p.input.run = true;
            }
        }
        Step::Leave => {
            board(p, machines, sim, &mut |s| warn!("{s}"));
            next = p.on.is_none() || bot.t > 1.0;
        }
        Step::Outside(b) => {
            if let Some(i) = p.on {
                p.outside[machines.0[i].kind as usize] = b;
            }
            next = true;
        }
        Step::Page(_) | Step::Above | Step::Eye(..) => {}
        Step::Shot(name) => {
            let _ = std::fs::create_dir_all("shots/work");
            info!("撮影 {name} {:.1}分 {:?}", sim.world.tick as f32 / 3600.0, m.stage);
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("shots/work/bot_{name}.png")));
            next = true;
        }
        Step::Tunnel => {
            let Some(i) = p.on else { return };
            let mc = &mut machines.0[i];
            // 切羽を上下に往復しながらなでる
            let off = (mc.pose.pos - start).dot(side);
            let head = f32::atan2(-line.x, -line.z);
            let turn = wrap(head + (off * 0.10).clamp(-0.3, 0.3) - mc.pose.yaw);
            p.input.go.x = (-turn * 2.5).clamp(-1.0, 1.0);
            let y = mc.pose.pos.y;
            let want = grade + ((road_y(mc.pose.pos) - y) * 0.06).clamp(-0.1, 0.1);
            p.input.wheel = ((want - mc.grade) / 0.005).clamp(-3.0, 3.0);
            let t = bot.t;
            let buried = sim.surface(mc.pose.pos.x + line.x * 6.0, mc.pose.pos.z) > y + 0.45;
            let sweep = 2.6;
            let u = (t / sweep).fract();
            let row = (t / sweep) as i32 % 3;
            let x = (u * std::f32::consts::TAU).sin() * 0.44;
            p.yaw = x;
            p.pitch = [0.30, 0.02, -0.12][row as usize];
            p.input.primary = buried;
            if placed.told {
                placed.outlet = 1;
            }
            // もろい岩では、少し進むたびに天井を吹き付けで支える。`zone` は、最後に支えた位置と残り時間
            let s = (mc.pose.pos - start).dot(line);
            let weak = [1.0, 3.0, 5.0].iter().any(|d| {
                let q = mc.pose.pos + line * *d + Vec3::Y * 4.4;
                sim.world.rock_at(crate::sim::to_g(q)) == sim_core::geology::Rock::Fault
            });
            if weak && s > bot.zone.0 + 0.6 {
                bot.zone = (s, 3.0);
            }
            if bot.zone.1 > 0.0 {
                bot.zone.1 -= dt;
                let w = 3.0 - bot.zone.1;
                p.yaw = (w * 4.2).sin() * 0.75;
                p.pitch = 0.35 + (w / 3.0) * 0.55;
                p.input.primary = false;
                p.input.secondary = w > 0.5;
                p.input.go = Vec2::ZERO;
                bot.stuck = 0.0;
                return;
            }
            // 削る量が減ったら前へ出る
            p.input.go.y = if !buried || mc.load < 0.35 { 1.0 } else { 0.25 };
            if s > bot.best + 0.5 {
                bot.best = s;
                bot.stuck = 0.0;
            }
            bot.stuck += dt;
            if sim.world.tick % 1800 == 0 {
                if bot.k == 0 && bot.t > 40.0 {
                    bot.k = 1;
                    let _ = std::fs::create_dir_all("shots/work");
                    commands.spawn(Screenshot::primary_window()).observe(save_to_disk("shots/work/bot_laser.png"));
                }
                info!("掘進 {:.1}分 {:.0}m 横ずれ{off:.1} 高さ{:+.2} 負荷{:.2} ベルト{:.0}m³ {:.1}ms", sim.world.tick as f32 / 3600.0, s, y - road_y(mc.pose.pos), mc.load, sim.world.conveyor.queue as f32 / 1.6e6, sim.step_ms);
            }
            next = (m.did(Stage::Through) && !buried && s > (goal - start).dot(line) - 14.0) || bot.stuck > 60.0;
            if bot.stuck > 60.0 {
                warn!("掘削が止まりました {s:.0}m");
            }
        }
        Step::Drive(to, tool) => {
            next = go(p, machines, to, tool, false) || bot.t > 60.0;
            if next && let Some(i) = p.on {
                info!("移動 {:.0}秒 残り{:.1}m {}", bot.t, machines.0[i].pose.pos.distance(to), if bot.t > 60.0 { machines.0[i].why(sim) } else { String::new() });
            }
        }
        Step::Push(to) => {
            next = go(p, machines, to, true, false) || bot.t > 20.0;
            if let Some(i) = p.on {
                let m = &mut machines.0[i];
                m.cut_y = m.cut_y.min(m.pose.pos.y - 0.2);
            }
        }
        Step::Shape => {
            let Some(i) = p.on else { return };
            let mc = &mut machines.0[i];
            // 往復して、道の高さで押す
            let lane = [0.0, 2.2, -2.2, 0.0][(bot.k / 2) % 4];
            // 真ん中を通る回は坑内から、左右にずらす回は坑口の外から押し抜く。
            // 途切れているのが集落側なら、そちらの出口をならす
            let g = m.gap(if m.did(Stage::Shape) { Stage::Pave } else { Stage::Shape }).map_or(0.0, |g| (g - start).dot(line));
            // つながった後も、舗装機のじゃまになる山が残らないよう仕上げる
            let tidy = m.did(Stage::Shape);
            let zone = if g > 98.0 || tidy { (94.0, 160.0) } else { (0.0, -3.0) };
            if zone != bot.zone && (bot.k > 1 || bot.zone.1 == 0.0) {
                (bot.zone, bot.k) = (zone, 0);
            }
            let from = if bot.zone.0 > 0.0 { bot.zone.0 } else if lane == 0.0 { (g + 12.0).max(58.0) } else { 43.0 };
            let to = bot.zone.1;
            let forward = bot.k % 2 == 1;
            let to = (start + line * if forward { to } else { from } + side * if bot.k == 0 { 0.0 } else { lane }).with_y(0.0);
            let s = (mc.pose.pos - start).dot(line);
            mc.auto_level = true;
            let push = forward && bot.k > 0;
            if push && mc.cut_y != 0.0 {
                let ahead = mc.pose.pos + mc.forward() * 2.7;
                mc.grade = (fill_y(ahead) - fill_y(mc.pose.pos)) / 2.7;
                mc.cut_y = fill_y(mc.pose.pos) + 0.03;
            }
            let hit = go(p, machines, to, push, bot.k > 0 && !forward);
            bot.stuck += dt;
            if (s - bot.best).abs() > 0.5 {
                bot.best = s;
                bot.stuck = 0.0;
            }
            if hit || bot.stuck > 5.0 {
                let v: Vec<String> = (0..12).map(|k| { let q = start + line * (k as f32 * 4.0); format!("{:+.1}", sim.surface(q.x, q.z) - road_y(q)) }).collect();
                info!("ならし {} {:.0}m {:?} 途切れ {:?} 縦断 {}", bot.k, s, m.stage, m.gap(if m.did(Stage::Shape) { Stage::Pave } else { Stage::Shape }).map(|g| (g.x as i32, g.z as i32)), v.join(" "));
                if !hit {
                    let near: Vec<String> = machines.0.iter().map(|m| format!("{:?}({:.1},{:.1})", m.kind, m.pose.pos.x, m.pose.pos.z)).collect();
                    warn!("動けない {} 狙い{:.1},{:.1} {}", machines.0[i].why(sim), to.x, to.z, near.join(" "));
                }
                bot.k += 1;
                bot.stuck = 0.0;
                bot.tidy += tidy as usize;
            }
            next = bot.tidy >= 9 && bot.k.is_multiple_of(2) || bot.t > 900.0;
        }
        Step::Pave => {
            let Some(i) = p.on else { return };
            let mc = &machines.0[i];
            let s = (mc.pose.pos - start).dot(line);
            // いったん起点まで下がってから、終点まで敷く
            if bot.k == 0 {
                if go(p, machines, start - line * 2.0, false, false) || bot.t > 30.0 {
                    info!("舗装を始める {:.0}秒 {}", bot.t, machines.0[i].why(sim));
                    bot.k = 1;
                }
            } else {
                // 人と同じように、向きを変えるあいだは敷かない。引っかかったら、少し前後に動く
                let ahead = start + line * (s + 9.0);
                let head = f32::atan2(-line.x, -line.z);
                let off = wrap(head - mc.pose.yaw).abs();
                bot.stuck = if bot.zone.0 <= 0.0 && (off - bot.best).abs() < 0.002 && off > 0.5 { bot.stuck + dt } else { 0.0 };
                bot.best = off;
                if bot.stuck > 1.0 {
                    (bot.stuck, bot.k) = (0.0, bot.k + 1);
                    bot.zone.0 = 1.2;
                    info!("向きを変えられない。前後に動く {}", mc.why(sim));
                }
                if bot.zone.0 > 0.0 {
                    bot.zone.0 -= dt;
                    p.input.primary = false;
                    p.input.go = Vec2::new(0.0, if bot.k.is_multiple_of(2) { 1.0 } else { -1.0 });
                } else {
                    go(p, machines, ahead, off < 0.5, false);
                }
            }
            if sim.world.tick % 1200 == 0 {
                info!("舗装 {:.0}m {:?} 途切れ {:?} {}", s, m.stage, m.gap(Stage::Pave), machines.0[i].why(sim));
            }
            next = m.did(Stage::Pave) || bot.t > 400.0;
        }
        Step::Coat => {
            // 坑口から奥へ歩きながら、ぐるりと塗る
            let s = (p.pos - start).dot(line);
            let end = (goal - start).dot(line) - 14.0;
            let spin = bot.t * 2.6;
            let side_now = spin.sin();
            p.tool = Tool::Spray;
            p.input.wheel = 1.0;
            p.input.primary = s > 40.0;
            let head = f32::atan2(-line.x, -line.z);
            p.yaw = wrap(head + side_now * 1.25);
            p.pitch = 0.35 + (spin * 0.5).sin() * 0.75;
            // 頭の向きに関係なく、道の真ん中をまっすぐ進む
            let off = (p.pos - start).dot(side);
            let want = line * if s < 38.0 { 1.0 } else { 0.2 } - side * (off * 0.3).clamp(-0.5, 0.5);
            let v = Quat::from_rotation_y(-p.yaw) * want;
            p.input.go = Vec2::new(v.x, -v.z);
            if sim.world.tick % 1200 == 0 {
                info!("吹き付け {s:.0}m 塗れた割合{:?}", m.fin.coat.share);
            }
            next = m.did(Stage::Spray) || s > end || bot.t > 200.0;
            if next {
                info!("吹き付け {:.0}秒 割合{:?} できた{}", bot.t, m.fin.coat.share, m.did(Stage::Spray));
            }
        }
        Step::Form => {
            let f = &m.fin;
            if p.push.is_none() {
                match crate::finish::at(&f.road, f.form.s - crate::finish::HANDLE - 1.0) {
                    Some(q) if p.near_cart.is_none() => {
                        look_at(p, 0.0, q.p + Vec3::Y * 1.5);
                        p.input.go.y = 1.0;
                        p.input.run = p.pos.distance(q.p) > 4.0;
                    }
                    _ => p.input.board = p.near_cart.is_some(),
                }
            } else {
                p.input.go.y = 1.0;
                p.input.run = true;
                p.input.primary = true;
                p.input.pressed = f.form.phase == crate::finish::Phase::Ready;
                if f.form.phase == crate::finish::Phase::Pour && bot.k == 0 && f.form.t > 0.5 {
                    bot.k = 1;
                    let _ = std::fs::create_dir_all("shots/work");
                    commands.spawn(Screenshot::primary_window()).observe(save_to_disk("shots/work/bot_pour.png"));
                }
            }
            next = m.did(Stage::Form) || bot.t > 240.0;
            if next {
                info!("型枠 {:.0}秒 {}区間 できた{}", bot.t, f.blocks, m.did(Stage::Form));
                p.input.board = p.push.is_some();
            }
        }
        Step::Lamps => {
            let f = &m.fin;
            p.tool = Tool::Fit;
            let slots = f.slots(&f.blocks());
            let left = slots.iter().enumerate().find(|(i, _)| !f.lamps.contains(&(*i as u32))).and_then(|(_, s)| Some((f.slot_at(*s)?.0, crate::finish::at(&f.road, s.0 - 3.0)?.p)));
            if let Some((lamp, stand)) = left {
                if p.pos.distance(stand) > 1.6 {
                    look_at(p, 0.0, stand + Vec3::Y * 1.6);
                    p.input.go.y = 1.0;
                    p.input.run = p.pos.distance(stand) > 5.0;
                } else {
                    look_at(p, 0.0, lamp);
                    p.input.primary = true;
                }
            }
            next = (m.did(Stage::Lamp) && f.lit as usize >= slots.len()) || bot.t > 150.0;
            if next {
                info!("照明 {:.0}秒 {}個 できた{}", bot.t, f.lamps.len(), m.did(Stage::Lamp));
            }
        }
        Step::Line => {
            let f = &m.fin;
            let lane = bot.k.min(2);
            // 行って、帰って、また行く
            let back = lane == 1;
            let end = f.len();
            match p.push {
                None => match f.marker {
                    Some((q, _)) if p.near_cart.is_none() => {
                        look_at(p, 0.0, q + Vec3::Y * 1.5);
                        p.input.go.y = 1.0;
                        p.input.run = p.pos.distance(q) > 4.0;
                    }
                    _ => p.input.board = p.near_cart == Some(crate::finish::Cart::Marker) && p.near.is_none(),
                },
                Some(_) => {
                    let (s, _) = crate::finish::project(&f.road, p.pos).unwrap_or((0.0, 0.0));
                    let to = if back { s - 3.5 } else { s + 3.5 };
                    if let Some(q) = crate::finish::at(&f.road, to) {
                        let aim = q.p + q.right() * f.lane(lane, to);
                        let d = aim - p.pos;
                        p.yaw = f32::atan2(-d.x, -d.z);
                        p.pitch = -0.35;
                    }
                    p.input.go.y = 1.0;
                    p.input.run = true;
                    p.input.primary = true;
                    if sim.world.tick % 600 == 0 {
                        info!("白線 {lane} 押す{:?} {s:.0}/{end:.0}m {:.1} {:.0}%", p.push, p.pos, f.painted() * 100.0);
                    }
                    if if back { s < 1.5 } else { s > end - 1.2 } {
                        bot.k += 1;
                        info!("白線 {:.0}秒 {:.0}%", bot.t, f.painted() * 100.0);
                    }
                }
            }
            // 進まなくなったら、早めにあきらめて記録に残す
            let far = f.painted();
            if far > bot.best {
                (bot.best, bot.stuck) = (far, 0.0);
            }
            bot.stuck += dt;
            next = m.did(Stage::Line) || bot.k > 3 || bot.stuck > 45.0;
            if next {
                info!("白線 {:.0}秒 {:.0}% できた{}", bot.t, f.painted() * 100.0, m.did(Stage::Line));
                p.input.board = p.push.is_some();
            }
        }
        Step::Save | Step::Load | Step::Restart => {}
        Step::Keep | Step::Kept => {
            let (a, b) = (crate::save::slot(), crate::save::slot().with_file_name("bot_paved.sav"));
            if let Err(e) = if matches!(step, Step::Keep) { std::fs::copy(a, b) } else { std::fs::copy(b, a) } {
                error!("{e}");
            }
            next = true;
        }
        Step::Hour(h) => {
            sky.hour = h;
            p.lamp_on = h > 19.0;
            next = true;
        }
        Step::Ride => next = m.stage == Stage::Done && bot.t > 6.0 || bot.t > 120.0,
    }
    // 歩いていて何かに引っかかったら、少し横へよける
    if p.on.is_none() && p.input.go.length() > 0.5 {
        let slow = (p.pos - bot.jam.2).xz().length() < 0.4 * dt;
        bot.jam.0 = if bot.jam.0 < 0.0 { (bot.jam.0 + dt).min(0.0) } else if slow { bot.jam.0 + dt } else { 0.0 };
        if bot.jam.0 > 0.8 && p.push != Some(crate::finish::Cart::Form) {
            bot.jam.0 = -1.3;
            bot.jam.1 = -bot.jam.1;
        }
        if bot.jam.0 < 0.0 {
            p.input.go = Vec2::new(bot.jam.1, if bot.jam.0 < -1.0 { -0.6 } else { 0.4 });
        }
    }
    bot.jam.2 = p.pos;
    if next {
        bot.steps.pop_front();
        (bot.t, bot.k, bot.best, bot.stuck, bot.zone) = (0.0, 0, 0.0, 0.0, (0.0, 0.0));
    }
}

/// 点へ向かって走らせる。着いたら true。
fn go(p: &mut crate::player::Player, machines: &Machines, to: Vec3, tool: bool, back: bool) -> bool {
    let Some(m) = p.on.and_then(|i| machines.0.get(i)) else { return true };
    let d = (to - m.pose.pos).with_y(0.0);
    if d.length() < 1.6 {
        return true;
    }
    let head = f32::atan2(-d.x, -d.z) + if back { std::f32::consts::PI } else { 0.0 };
    let turn = wrap(head - m.pose.yaw);
    p.input.go.x = (-turn * 2.5).clamp(-1.0, 1.0);
    p.input.go.y = if turn.abs() > 0.5 { 0.0 } else if back { -1.0 } else { 1.0 };
    p.input.run = !tool;
    if tool && !p.input.primary {
        p.input.pressed = m.working < 0.01 && m.speed.abs() < 0.2;
    }
    p.input.primary = tool;
    p.yaw = 0.0;
    p.pitch = -0.15;
    false
}
