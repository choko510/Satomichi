//! 自動で遊ぶ人。人と同じ [`Input`] だけを書き、依頼を最初から最後まで終えられるかを確かめる。
//! 計測（`--bench`）と、記録の見本（`--record`）にも使う。作業の代行ではなく、開発用の道具。

use crate::Args;
use crate::machines::{Kind, Machines, wrap};
use crate::mission::{Mission, Stage};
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
    /// 旗を選んで、別の場所へ移る
    Goto(usize),
    /// 道筋に沿って、崖を切り開く（山の中なら掘り抜く）
    Bench,
    /// 道筋に沿って押してならす
    Level,
    /// 道筋に沿って舗装する
    Lay,
    /// 使い終わった重機を、置き場へ戻す
    Park,
    /// 動いている土の数を、書き出しながら待つ
    Settle,
    /// 道筋の上の点（距離、右、高さ）から、別の点を見る
    See([f32; 3], [f32; 3]),
    /// 浮いた石を全部落とす
    Poke,
    /// 工事の前か後の写真が撮れるのを待つ
    Photo(bool),
    /// 古い石積みを、手持ちの削岩機ではがす
    Peel,
    /// 法面を守る。前の7割は網、残りは吹き付け
    Guard,
    Press,
    Posts,
    /// 軽トラで、できた道を走り抜ける
    Cruise,
    Hour(f32),
    Save,
    Load,
    Restart,
    Shot(&'static str),
    /// 地面を少し削りながら、点へ押していく
    Push(Vec3),
    /// 乗っている重機を、点までまっすぐ運ぶ（速い車くらいの速さ。地形は無視する）
    Carry(Vec3),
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
    /// 上から見て、小物を選び、点を指す（最後が真なら、左ボタンも押す）
    Point(usize, bool, Vec3, bool),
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
    // 設定の読み込みで崩落の設定が変わっていることがある
    let cfg = sim.world.cfg;
    if let Some(r) = &mut sim.record {
        r.config = cfg;
    }
    let (start, goal) = (feature_point(sim.feat.places[0].start), feature_point(sim.feat.places[0].goal));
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
    // 奥の道は木が深いので、道の上から見る
    let views = |n: [&'static str; 4]| {
        let list = if what.starts_with("old") {
            [([40.0, -1.2, 2.3], [70.0, 0.0, 2.6]), ([92.0, 0.6, 2.0], [110.0, 0.0, 2.2]), ([138.0, 0.0, 2.0], [122.0, 0.0, 2.2]), ([212.0, 1.0, 2.6], [186.0, 0.0, 2.8])]
        } else if what.starts_with("bends") {
            [([6.0, -1.0, 2.2], [30.0, 1.0, 2.6]), ([64.0, 1.0, 2.4], [92.0, 0.0, 1.6]), ([150.0, 0.0, 2.4], [178.0, 0.0, 2.0]), ([300.0, 0.0, 2.4], [330.0, 0.0, 2.0])]
        } else if what.contains("deep") || what == "cut2" || what == "last" {
            [([22.0, -1.5, 2.2], [40.0, 1.5, 3.0]), ([50.0, -1.0, 2.2], [66.0, 0.5, 3.0]), ([92.0, 0.0, 1.8], [110.0, 0.0, 2.2]), ([160.0, -1.5, 2.6], [142.0, 1.0, 2.8])]
        } else {
            [([48.0, -27.0, 7.0], [78.0, 4.0, 4.0]), ([58.0, -1.5, 2.2], [92.0, 2.5, 4.0]), ([8.0, -10.0, 9.0], [34.0, 5.0, 5.0]), ([128.0, -12.0, 9.0], [150.0, 5.0, 4.0])]
        };
        list.into_iter().zip(n).flat_map(|((a, b), n)| [See(a, b), Wait(7.0), Shot(n), Wait(2.0)]).chain([Above]).collect::<Vec<_>>()
    };
    if what == "rest" {
        s = vec![Load, Wait(1.0)];
    }
    if what == "look" {
        // 夕方が進むあいだを、続けて撮る
        s = vec![Load, Wait(1.0)];
        for n in ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"] {
            s.extend([Shot(n), Wait(6.0)]);
        }
    } else if what == "above" {
        // 上から見る画面。斜め、真下、画面の端へ寄った札（重なりと、明るさの変わり方を見る）
        s = vec![Wait(2.0)];
        for (n, at, to) in [("a", [120.0, 120.0, 800.0], [135.0, 0.0, 690.0]), ("b", [125.0, 150.0, 700.0], [125.5, 0.0, 699.0]), ("c", [140.0, 150.0, 640.0], [139.0, 0.0, 641.0]), ("d", [100.0, 90.0, 560.0], [0.0, 40.0, 500.0])] {
            s.extend([Eye(Vec3::from(at), Vec3::from(to)), Wait(5.0), Shot(n), Wait(0.5)]);
        }
    } else if what == "cabs" {
        // 運転席から前が見えるか。窓のある3台
        s = vec![Wait(2.0)];
        for (k, a, b) in [(Kind::Shovel, "a", "b"), (Kind::Dozer, "c", "d"), (Kind::Truck, "e", "f")] {
            s.extend([Board(k), Outside(false), Look(0.0, -0.06), Wait(1.5), Shot(a), Wait(0.3), Look(0.5, -0.35), Wait(1.0), Shot(b), Wait(0.3), Leave, Wait(0.3)]);
        }
    } else if what == "carry" {
        // 掘削機を別の現場へ運んで掘り、もとの現場へ戻る。ベルトが、もとの出口から伸びたままにならないか
        let (yard, far) = (feature_point(sim.feat.places[0].yard), feature_point(sim.feat.places[1].yard));
        let (home, way, there) = (Eye(yard + Vec3::new(-22.0, 42.0, 2.0), yard - Vec3::X * 6.0), Eye(yard + Vec3::new(-70.0, 95.0, 20.0), yard - Vec3::Z * 34.0), Eye(far + Vec3::new(-6.0, 38.0, 8.0), far));
        s = vec![Wait(2.0), Board(Kind::Digger), home.clone(), Wait(1.5), Shot("a"), Wait(0.3), Carry(yard.lerp(far, 0.25)), way, Wait(1.0), Shot("b"), Wait(0.3)];
        s.extend([Carry(far), Look(0.0, -0.5), Hold(6.0), there, Hold(4.0), Shot("c"), Hold(0.3), Carry(yard), home, Wait(1.5), Shot("d"), Wait(0.3)]);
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
        let yard = feature_point(sim.feat.places[0].yard);
        let at = |x: f32, z: f32| yard + Vec3::new(x, 0.0, z);
        s = vec![Wait(2.0), Look(-1.5, -0.25), Use(Tool::Prop), Pick(12), Aim(at(-6.0, 3.0)), Wait(1.0), Shot("a"), Click(at(-6.0, 3.0)), Pick(0)];
        for k in 0..5 {
            s.push(Click(at(-9.0, 0.5 + k as f32 * 1.1)));
        }
        s.extend([Aim(at(-9.0, 1.6) + Vec3::Y * 0.3), Wait(0.5), Shot("b"), Click(at(-9.0, 1.6) + Vec3::Y * 0.3), Aim(at(-10.5, 1.0)), Wait(1.0), Shot("c"), Click(at(-10.5, 1.0)), Aim(at(-6.0, 1.7) + Vec3::Y * 1.2), Wait(0.5), Remove, Wait(0.8), Shot("d"), Wait(0.5)]);
    } else if what == "build" {
        // 上から見て、柵やコーンを並べる
        let yard = feature_point(sim.feat.places[0].yard);
        let at = |x: f32, z: f32| yard + Vec3::new(x, 0.0, z);
        let (cone, fence, pair) = (0, 7, crate::yard::KINDS.len());
        s = vec![Wait(1.5), Eye(at(-4.0, 20.0) + Vec3::Y * 17.0, at(-3.0, 2.0)), Wait(1.0), Point(fence, true, at(-10.0, 7.0), true), Point(fence, true, at(3.0, 7.0), true), Point(fence, true, at(3.0, 0.0), false), Wait(0.6), Shot("a"), Wait(0.3)];
        s.extend([Point(fence, true, at(3.0, 0.0), true), Point(cone, true, at(-10.0, 3.0), true), Point(cone, true, at(0.0, 3.0), true), Point(cone, true, at(0.0, -4.0), true), Point(pair, true, at(-11.0, -2.0), true), Point(pair, true, at(-3.0, -2.0), true), Wait(0.6), Shot("b"), Wait(0.3)]);
        // 川沿いの斜面に
        let c = feature_point(sim.feat.places[1].start);
        let up = |x: f32, z: f32| { let q = c + Vec3::new(x, 0.0, z); q.with_y(sim.surface(q.x, q.z)) };
        s.extend([Eye(up(-9.0, 9.0) + Vec3::Y * 5.0, up(0.0, -4.0)), Wait(2.5)]);
        for (k, line, x, z) in [(fence, true, -6.0, -7.0), (fence, true, 5.0, -7.0), (3, false, -4.0, -3.0), (10, false, -1.0, -4.0), (22, false, 2.0, -4.0), (26, false, 4.5, -3.5), (24, false, 0.0, 0.0)] {
            s.push(Point(k, line, up(x, z), true));
        }
        s.extend([Wait(1.0), Shot("c"), Wait(0.3)]);
    } else if what == "push" {
        // 履帯の跡、押される土の粒、上から見る視点を撮る
        let yard = feature_point(sim.feat.places[0].yard);
        let at = |x: f32, z: f32| yard + Vec3::new(x, 0.0, z);
        s = vec![Wait(1.0), Board(Kind::Dozer), Drive(at(6.0, 6.0), false), Eye(at(-8.6, 8.6) + Vec3::Y * 1.7, at(-5.6, 5.2) + Vec3::Y * 0.3), Push(at(-1.5, 5.2)), Shot("a"), Push(at(-3.0, 5.0)), Shot("b"), Above];
        s.extend([Drive(at(-2.0, -6.0), false), Look(0.9, -0.35), Wait(0.6), Shot("c"), Wait(0.3), Above, Wait(2.5), Shot("d"), Wait(0.5)]);
    } else if what == "cliff" || what == "deep" {
        let k = if what == "cliff" { 1 } else { 2 };
        s = vec![Wait(2.0), Goto(k), Wait(1.5), Shot("yard"), Board(Kind::Digger), Outside(true), Bench, Shot("cut"), Park, Save];
        s.extend(views(["cut_a", "cut_b", "cut_c", "cut_d"]));
        s.extend([Board(Kind::Dozer), Level, Shot("level"), Park, Board(Kind::Paver), Lay, Shot("paved"), Park, Save, Keep, Poke, Board(Kind::Lift), Outside(true), Guard, Shot("slope"), Park]);
        s.extend(views(["slope_a", "slope_b", "slope_c", "slope_d"]));
        s.push(Save);
        if k == 2 {
            s.extend([Coat, Form, Shot("lined"), Lamps, Save]);
        }
        s.extend([Board(Kind::Roller), Press, Shot("rolled"), Park, Posts, Shot("rail"), Save, Line, Shot("line"), Save, Ride, Shot("done"), Save]);
        s.extend(views(["done_a", "done_b", "done_c", "done_d"]));
        s.extend([Board(Kind::Truck), Cruise, Shot("truck")]);
    } else if what == "old" || what == "bends" {
        // 古い峠の隧道と、つづら折り
        let k = if what == "old" { 3 } else { 4 };
        s = vec![Wait(2.0), Goto(k), Photo(false), Wait(3.0), Shot("yard")];
        s.extend(views(["now_a", "now_b", "now_c", "now_d"]));
        s.extend([Board(Kind::Digger), Outside(true), Bench, Shot("cut"), Park, Save]);
        if k == 3 {
            s.extend([Peel, Shot("peeled"), Save, Board(Kind::Digger), Outside(true), Bench, Shot("wide"), Park, Save]);
        }
        s.extend(views(["cut_a", "cut_b", "cut_c", "cut_d"]));
        s.extend([Board(Kind::Dozer), Level, Shot("level"), Park, Board(Kind::Paver), Lay, Shot("paved"), Park, Save, Keep, Poke, Board(Kind::Lift), Outside(true), Guard, Shot("slope"), Park, Save]);
        if k == 3 {
            s.extend([Coat, Form, Shot("lined"), Lamps, Save]);
        }
        s.extend([Board(Kind::Roller), Press, Shot("rolled"), Park, Posts, Shot("rail"), Save, Line, Shot("line"), Save, Ride, Shot("done"), Photo(true), Wait(12.0), Shot("pair"), Save]);
        s.extend(views(["done_a", "done_b", "done_c", "done_d"]));
        s.extend([Board(Kind::Truck), Cruise, Shot("truck")]);
    } else if what == "old0" {
        // 石積みをはがした保存から、切り広げだけ
        s = vec![Load, Wait(1.0), Board(Kind::Digger), Outside(true), Bench, Shot("wide"), Park, Save];
        s.extend(views(["cut_a", "cut_b", "cut_c", "cut_d"]));
    } else if what == "probe" {
        s = vec![Load, Wait(1.0), Board(Kind::Dozer), Level];
    } else if what == "old3" || what == "bends3" {
        // 白線まで終えた保存から、支柱と開通だけ
        s = vec![Load, Wait(1.0), Posts, Shot("rail"), Save, Ride, Shot("done"), Photo(true), Wait(12.0), Shot("pair"), Save];
        s.extend(views(["done_a", "done_b", "done_c", "done_d"]));
        s.extend([Board(Kind::Truck), Cruise, Shot("truck")]);
    } else if what == "old1" || what == "bends1" {
        // 切り終えた保存から、舗装まで
        s = vec![Load, Wait(1.0), Board(Kind::Dozer), Level, Shot("level"), Park, Board(Kind::Paver), Lay, Shot("paved"), Park, Save, Keep];
        s.extend(views(["cut_a", "cut_b", "cut_c", "cut_d"]));
    } else if what == "old2" || what == "bends2" {
        // 舗装まで終えた保存から、開通まで
        s = vec![Kept, Load, Wait(1.0), Poke, Board(Kind::Lift), Outside(true), Guard, Shot("slope"), Park, Save];
        if what == "old2" {
            s.extend([Coat, Form, Shot("lined"), Lamps, Save]);
        }
        s.extend([Board(Kind::Roller), Press, Shot("rolled"), Park, Posts, Shot("rail"), Save, Line, Shot("line"), Save, Ride, Shot("done"), Photo(true), Wait(12.0), Shot("pair"), Save]);
        s.extend(views(["done_a", "done_b", "done_c", "done_d"]));
        s.extend([Board(Kind::Truck), Cruise, Shot("truck")]);
    } else if what == "cut1" || what == "cut2" {
        // 切り開くところだけ
        s = vec![Wait(2.0), Goto(if what == "cut1" { 1 } else { 2 }), Wait(1.5), Board(Kind::Digger), Outside(true), Bench, Park, Save];
        s.extend(views(["a", "b", "c", "d"]));
    } else if what == "still" {
        // 舗装まで終えた保存を読み、土が止まるまでを見る
        s = vec![Kept, Load, Settle];
    } else if what == "peek" {
        s = vec![Load, Wait(60.0)];
        s.extend(views(["a", "b", "c", "d"]));
    } else if what == "cliff1" || what == "deep1" {
        // 切り開いた保存から、ならしと舗装を通す
        s = vec![Load, Wait(1.0), Board(Kind::Dozer), Level, Shot("level"), Park, Board(Kind::Paver), Lay, Shot("paved"), Park, Save, Keep];
    } else if what == "every" {
        // 3つの道を、1つの世界で続けて通す
        s.extend([Board(Kind::Digger), Drive(goal, false), Drive(aside(9.0), false), Leave, Board(Kind::Dozer), Shape, Drive(goal - line * 4.0, false), Drive(aside(-9.0), false), Leave, Save, Board(Kind::Paver), Pave, Leave, Save, Walk(start), Coat, Save, Walk(start), Form, Save, Lamps, Save, Walk(start), Line, Save, Ride, Shot("done0"), Save]);
        for k in [1, 2] {
            s.extend([Goto(k), Wait(1.5), Board(Kind::Digger), Outside(true), Bench, Park, Save, Board(Kind::Dozer), Level, Park, Board(Kind::Paver), Lay, Park, Save, Poke, Board(Kind::Lift), Outside(true), Guard, Park, Save]);
            if k == 2 {
                s.extend([Coat, Form, Lamps, Save]);
            }
            s.extend([Board(Kind::Roller), Press, Park, Posts, Save, Line, Save, Ride, Shot(["", "done1", "done2"][k]), Save, Board(Kind::Truck), Cruise, Shot(["", "truck1", "truck2"][k]), Leave]);
        }
        s.push(Save);
    } else if what == "last" {
        // 奥の道の白線だけを残した保存から、開通まで
        s = vec![Load, Wait(1.0), Line, Save, Ride, Shot("done"), Save];
        s.extend(views(["done_a", "done_b", "done_c", "done_d"]));
        s.extend([Board(Kind::Truck), Cruise, Shot("truck")]);
    } else if what == "shape" {
        // 掘り抜いた保存から、ならしだけを通す
        s = vec![Load, Wait(1.0), Board(Kind::Digger), Drive(goal, false), Drive(aside(9.0), false), Leave, Board(Kind::Dozer), Shape, Shot("shaped")];
    } else if what == "roll" || what == "roll_deep" {
        // 転圧だけ残した保存から、開通まで
        s = vec![Load, Wait(1.0), Board(Kind::Roller), Press, Park, Ride, Shot("done"), Save];
        s.extend(views(["done_a", "done_b", "done_c", "done_d"]));
        s.extend([Board(Kind::Truck), Cruise, Shot("truck")]);
    } else if what == "cliff2" || what == "deep2" {
        // 舗装まで終えた保存から、残りだけを通す
        s = vec![Kept, Load, Wait(1.0), Poke, Board(Kind::Lift), Outside(true), Guard, Shot("slope"), Park];
        s.extend(views(["slope_a", "slope_b", "slope_c", "slope_d"]));
        if what == "deep2" {
            s.extend([Coat, Form, Shot("lined"), Lamps]);
        }
        s.extend([Board(Kind::Roller), Press, Shot("rolled"), Park, Posts, Shot("rail"), Save, Line, Shot("line"), Save, Ride, Shot("done"), Save]);
        s.extend(views(["done_a", "done_b", "done_c", "done_d"]));
        s.extend([Board(Kind::Truck), Cruise, Shot("truck")]);
    } else if what == "places" {
        // 上から見て、場所を選ぶ
        s = vec![Wait(1.0), Above, Wait(1.0), Shot("a"), Wait(0.3), Goto(1), Wait(2.0), Shot("b"), Above, Wait(1.0), Shot("c"), Wait(0.3), Goto(2), Wait(2.0), Shot("d"), Wait(0.5)];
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
    let moving: Vec<String> = (0..sim.world.terrain.active.len()).filter(|i| sim.world.terrain.active[*i]).take(6).map(|i| { let n = sim.world.terrain.size / sim_core::BLOCK as usize; format!("({},{})", i % n * 8, i / n * 8) }).collect();
    info!("自動操作 終わり：{:?} {}刻み（{:.1}分） 動いている土{} {}", m.stage, sim.world.tick, sim.world.tick as f32 / 3600.0, sim.world.terrain.active_count(), moving.join(" "));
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
        let (a, b) = (feature_point(all.sim.feat.places[0].start), feature_point(all.sim.feat.places[0].goal));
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
    if let Some(Step::See(a, b)) = bot.steps.front() {
        let plan = &all.mission.cliff.plan;
        let p = |v: &[f32; 3]| {
            let q = crate::finish::at(plan, v[0]).map_or(Vec3::ZERO, |q| q.p + q.right() * v[1] + Vec3::Y * v[2]);
            // 坑内では、天井の上の地面へ出ない
            if all.sim.world.solid(crate::sim::to_g(q)) || all.sim.surface(q.x, q.z) < q.y + 2.0 { q.with_y(q.y.max(all.sim.surface(q.x, q.z) + 1.6)) } else { q }
        };
        local.fly = Some(crate::player::Fly::toward(p(a), p(b)));
        bot.steps.pop_front();
        return;
    }
    if let Some(Step::Point(k, line, at, tap)) = bot.steps.front().cloned() {
        let at = at.with_y(all.sim.surface(at.x, at.z));
        local.build = true;
        let last = bot.t > 0.25;
        if let (Some(p), Some(f)) = (all.players.0.first_mut(), local.fly) {
            p.hand.pick = k;
            p.hand.line = line;
            p.sky = Some(crate::player::Sky { eye: f.pos, look: (at - f.pos).normalize(), at: Some(at), tap: tap && last });
        }
        bot.t += 1.0 / 60.0;
        if last {
            bot.t = 0.0;
            bot.steps.pop_front();
        }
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
    let crate::save::Everything { sim, machines, players, mission: m, placed, sky, belt, .. } = &mut all;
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
    let start = feature_point(sim.feat.places[m.now].start);
    let goal = feature_point(sim.feat.places[m.now].goal);
    let line = (goal - start).with_y(0.0).normalize();
    let grade = (goal.y - start.y) / (goal - start).xz().length();
    let road_y = |q: Vec3| start.y + (q - start).dot(line) * grade;
    let side = line.cross(Vec3::Y);
    // 沢から置き場へ、ゆるく上がってからトンネルへ下りる
    let fill_y = |q: Vec3| road_y(q) + ((q - start).dot(line) / 22.0).clamp(0.0, 1.0) * (1.0 - ((q - start).dot(line) / 100.0).clamp(0.0, 1.0)) * 1.4;
    match step {
        Step::Wait(s) => next = bot.t > s,
        Step::Photo(after) => next = m.photo[usize::from(after)] && local.fly.is_none() || bot.t > 200.0,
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
        Step::Point(..) => next = true,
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
        Step::Carry(to) => {
            let Some(m) = p.on.and_then(|i| machines.0.get_mut(i)) else { return };
            let d = (to - m.pose.pos).with_y(0.0);
            let q = m.pose.pos + d.clamp_length_max(0.6);
            m.place(q.with_y(sim.surface(q.x, q.z)), f32::atan2(-d.x, -d.z));
            m.speed = 1.0;
            next = d.length() < 0.6;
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
        Step::Page(_) | Step::Above | Step::Eye(..) | Step::See(..) => {}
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
                info!("掘進 {:.1}分 {:.0}m 横ずれ{off:.1} 高さ{:+.2} 負荷{:.2} ベルト{:.0}m³ {}点 {:.1}ms", sim.world.tick as f32 / 3600.0, s, y - road_y(mc.pose.pos), mc.load, sim.world.conveyor.queue as f32 / 1.6e6, belt.path.len(), sim.step_ms);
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
        Step::Settle => {
            if sim.world.tick.is_multiple_of(600) {
                let t = &sim.world.terrain;
                let n = t.size / sim_core::BLOCK as usize;
                let list: Vec<String> = (0..t.active.len()).filter(|i| t.active[*i]).take(8).map(|i| format!("({},{})", i % n * 8, i / n * 8)).collect();
                info!("動いている土 {:.0}秒 {} ベルト{:.1} {:.2}ms {}", bot.t, t.active_count(), sim.world.conveyor.queue as f32 / 1.6e6, sim.step_ms, list.join(" "));
            }
            next = bot.t > 400.0 || sim.world.terrain.active_count() == 0;
        }
        Step::Park => {
            if let Some(i) = p.on {
                machines.0[i] = crate::machines::park(sim, m.now).0.swap_remove(i);
                board(p, machines, sim, &mut |s| warn!("{s}"));
                p.on = None;
            }
            next = true;
        }
        Step::Goto(k) => {
            local.go = Some(k);
            next = true;
        }
        Step::Bench => {
            let Some(i) = p.on else { return };
            let mc = &mut machines.0[i];
            let plan = &m.cliff.plan;
            let len = plan.last().map_or(0.0, |q| q.s);
            let (s, lat) = crate::finish::project(plan, mc.pose.pos).unwrap_or((0.0, 0.0));
            let (Some(q), Some(a)) = (crate::finish::at(plan, s), crate::finish::at(plan, s.max(-2.0) + 6.0)) else { return };
            let d = way_out(sim, m.now, mc.pose.pos, s).unwrap_or(a.p) - mc.pose.pos;
            let turn = wrap(f32::atan2(-d.x, -d.z) - mc.pose.yaw);
            p.input.go.x = (-turn * 2.5).clamp(-1.0, 1.0);
            let y = mc.pose.pos.y;
            let want = (a.p.y - q.p.y) / 6.0 + ((q.p.y - y) * 0.06).clamp(-0.1, 0.1);
            p.input.wheel = ((want - mc.grade) / 0.005).clamp(-3.0, 3.0);
            let far = d.with_y(0.0).length() > 9.0 || lat.abs() > 5.0;
            p.input.primary = !far && turn.abs() < 0.9 && s > -1.0;
            let sweep = (bot.t / 2.6 * std::f32::consts::TAU).sin();
            p.yaw = if m.kind == sim_core::worldgen::SiteKind::Old && m.did(Stage::Peel) {
                // 外からの視点は車体の横にあるので、腕の向きを見ながら左右へ同じだけ振る
                (p.yaw + (sweep * 0.55 - mc.j.a[0]) * 0.12).clamp(-1.1, 1.1)
            } else {
                sweep * 0.44
            };
            // 登りでは、その分だけ上を向く。下を向いたままだと床を深く掘ってしまう
            p.pitch = [0.30, 0.02, -0.12][(bot.t / 2.6) as usize % 3] + ((a.p.y - q.p.y) / 6.0).max(0.0) * 1.4;
            // もろい岩の所では、天井を吹き付けで支えてから進む
            let f = mc.forward();
            let roof = sim.surface(mc.pose.pos.x + f.x * 3.0, mc.pose.pos.z + f.z * 3.0) > y + 6.0;
            let weak = roof && [1.0, 3.0, 5.0].iter().any(|k| sim.world.rock_at(crate::sim::to_g(mc.pose.pos + f * *k + Vec3::Y * 4.4)) == sim_core::geology::Rock::Fault);
            if weak && s > bot.zone.0 + 0.6 {
                bot.zone = (s, 3.0);
            }
            if bot.zone.1 > 0.0 {
                bot.zone.1 -= dt;
                let w = 3.0 - bot.zone.1;
                (p.yaw, p.pitch) = ((w * 4.2).sin() * 0.75, 0.35 + (w / 3.0) * 0.55);
                (p.input.primary, p.input.secondary) = (false, w > 0.5);
                p.input.go = Vec2::ZERO;
                bot.stuck = 0.0;
                return;
            }
            p.input.go.y = if turn.abs() > 0.7 { 0.0 } else { 1.0 };
            // もう穴が開いているので、広げ終わるまで前へ出ない
            if m.kind == sim_core::worldgen::SiteKind::Old && m.did(Stage::Peel) && plan.iter().any(|q| q.covered && (s + 3.6..s + 4.7).contains(&q.s) && crate::old::shut(sim, q) != [false; 5]) && bot.stuck < 12.0 {
                p.input.go.y = 0.0;
                if sim.world.tick.is_multiple_of(120) {
                    let c = mc.cutter();
                    let v = crate::finish::project(plan, c).unwrap_or_default();
                    let left: Vec<String> = plan.iter().filter(|q| q.covered && (s + 3.6..s + 4.7).contains(&q.s)).map(|q| format!("{:.1}{:?}", q.s, crate::old::shut(sim, q).map(u8::from))).collect();
                    info!("残り 車{s:.1} 刃{:.1},{:.1},{:.1} {left:?}", v.0, v.1, c.y - q.p.y);
                }
            }
            if s > bot.best + 0.5 {
                (bot.best, bot.stuck) = (s, 0.0);
            }
            bot.stuck += dt;
            if sim.world.tick.is_multiple_of(900) {
                info!("切り開き {:.0}秒 {s:.0}/{len:.0}m 横{lat:.1} 高さ{:+.2} 切れた{:.0}% ベルト{:.0}m³ {}点 {:.1}ms {:?}", bot.t, y - q.p.y, m.cliff.cut * 100.0, sim.world.conveyor.queue as f32 / 1.6e6, belt.path.len(), sim.step_ms, m.stage);
            }
            if bot.k == 0 && s > len * 0.3 {
                bot.k = 1;
                let _ = std::fs::create_dir_all("shots/work");
                commands.spawn(Screenshot::primary_window()).observe(save_to_disk("shots/work/bot_bench.png"));
            }
            let first = m.kind == sim_core::worldgen::SiteKind::Old && !m.did(Stage::Peel);
            next = if first { m.did(Stage::Cut) } else { s > len - 1.0 } || bot.stuck > 50.0;
            if next {
                let left: Vec<String> = plan.iter().filter(|q| !q.covered).filter_map(|q| { let h = [0.4, 2.0, 3.0].map(|k| { let v = q.p + q.up() * k; ((sim.surface(v.x, v.z) - q.p.y) * 10.0).round() / 10.0 }); h.iter().any(|h| *h >= 0.75).then(|| format!("{:.0}{h:?}", q.s)) }).collect();
                info!("切れていない {left:?}");
                info!("切り開き {:.0}秒 {s:.0}m 切れた{:.0}% 広げた{:.0}% 残り{:?} 土{:?} できた{} {}", bot.t, m.cliff.cut * 100.0, m.old.wide * 100.0, m.old.short, (m.old.dump, m.cliff.dump, sim.world.ledger.loosened / 1_600_000), m.did(Stage::Cut), if bot.stuck > 50.0 { mc.why(sim) } else { String::new() });
            }
        }
        Step::Level | Step::Lay | Step::Press | Step::Cruise => {
            let Some(i) = p.on else { return };
            let road = if matches!(step, Step::Press | Step::Cruise) && !m.fin.road.is_empty() { &m.fin.road } else { &m.cliff.plan };
            let len = road.last().map_or(0.0, |q| q.s);
            let mc = &mut machines.0[i];
            let (s, lat) = crate::finish::project(road, mc.pose.pos).unwrap_or((0.0, 0.0));
            // 行きは前へ、帰りは後ろ向きに
            let back = bot.k % 2 == 1;
            let lane = match step {
                Step::Level => [-1.2, -1.2, 0.6, 0.6, -2.0, -2.0, 0.0, 0.0][bot.k % 8],
                Step::Press => [-1.7, -1.7, 0.0, 0.0, 1.7, 1.7][bot.k % 6],
                _ => 0.0,
            };
            // 坑内と坑口の近くでは、壁に当たらないよう内側へ寄る
            let lane = if road.iter().any(|p| p.covered && (p.s - s).abs() < 9.0) { lane * 0.6 } else { lane };
            let reach = if matches!(step, Step::Cruise) { 7.0 + mc.speed.max(0.0) * 0.5 } else { 5.0 };
            let Some(q) = crate::finish::at(road, if back { s - reach } else { s + reach }) else { return };
            let to = if matches!(step, Step::Cruise) && s < -1.0 { start } else { way_out(sim, m.now, mc.pose.pos, s).unwrap_or(q.p + q.right() * lane) };
            let d = to - mc.pose.pos;
            let turn = wrap(f32::atan2(-d.x, -d.z) + if back { std::f32::consts::PI } else { 0.0 } - mc.pose.yaw);
            (p.yaw, p.pitch) = (0.0, -0.12);
            if matches!(step, Step::Cruise) {
                p.input.go = Vec2::new((-turn * 2.2).clamp(-1.0, 1.0), if turn.abs() > 0.5 && mc.speed > 5.0 { -0.5 } else { 1.0 });
            } else {
                p.input.go = Vec2::new((-turn * 2.5).clamp(-1.0, 1.0), if turn.abs() > 0.5 { 0.0 } else if back { -1.0 } else { 1.0 });
            }
            p.input.run = matches!(step, Step::Level) && back;
            let tool = matches!(step, Step::Lay) && (s > -1.0 && turn.abs() < 0.4) || matches!(step, Step::Level) && !back;
            if tool {
                p.input.pressed = mc.working < 0.01 && mc.speed.abs() < 0.2;
                p.input.primary = true;
                if matches!(step, Step::Level)
                    && let (Some(a), Some(b)) = (crate::finish::at(road, s), crate::finish::at(road, s + 2.7))
                {
                    mc.auto_level = true;
                    mc.grade = (b.p.y - a.p.y) / 2.7;
                    mc.cut_y = a.p.y + 0.02;
                }
            }
            if (s - bot.best).abs() > 0.4 {
                (bot.best, bot.stuck) = (s, 0.0);
            }
            bot.stuck += dt;
            if sim.world.tick.is_multiple_of(900) {
                info!("{step:?} {:.0}秒 {} {s:.0}/{len:.0}m 横{lat:.1} 速さ{:.1} {:?} 途切れ{:?}", bot.t, bot.k, mc.speed, m.stage, m.gap(if matches!(step, Step::Level) { Stage::Shape } else { Stage::Pave }).map(|g| crate::finish::project(road, g).map(|g| g.0 as i32)));
            }
            let end = if back { s < 1.5 } else { s > len + if matches!(step, Step::Lay | Step::Press) { 3.5 } else { -1.5 } };
            if end || bot.stuck > 6.0 {
                if !end {
                    warn!("{step:?} {s:.0}m で動けない {}", mc.why(sim));
                }
                (bot.k, bot.stuck) = (bot.k + 1, 0.0);
            }
            next = match step {
                Step::Level => m.did(Stage::Shape) && bot.k >= 4 && !back || bot.k >= 14,
                Step::Lay => m.did(Stage::Pave) || bot.k >= 6,
                Step::Press => m.did(Stage::Roll) || bot.k >= 9,
                _ => bot.k >= 1,
            } || bot.t > 700.0;
            if next || matches!(step, Step::Level) && (bot.t % 60.0) < dt {
                // 床のでこぼこ。左、真ん中、右の、計画からの高さと、ほぐれた土の厚さ
                let rows: Vec<String> = road
                    .iter()
                    .map(|q| (q.s, [-1.25, 0.0, 1.25].map(|x| sim.ground(q.p + q.right() * x + Vec3::Y * 1.2) - q.p.y), sim.world.terrain.soil[sim.world.terrain.idx((q.p.x * 4.0) as i32, (q.p.z * 4.0) as i32)] as f32 / 1e5))
                    .filter(|r| r.1.iter().any(|h| *h > 0.12))
                    .map(|r| format!("{:.0}:{:+.1}/{:+.1}/{:+.1}土{:.1}", r.0, r.1[0], r.1[1], r.1[2], r.2))
                    .collect();
                info!("床の盛り上がり {} {}", bot.k, rows.join(" "));
                if let Some((g, _)) = m.gap(if matches!(step, Step::Level) { Stage::Shape } else { Stage::Pave }).and_then(|g| crate::finish::project(road, g)) {
                    let rows: Vec<String> = (-3..=5).filter_map(|k| crate::finish::at(road, g + k as f32)).map(|q| format!("{:.0}:{}", q.s, [-2.0, -1.25, 0.0, 1.25, 2.0].map(|x| { let v = q.p + q.right() * x; let y = sim.ground(v + Vec3::Y * 1.2); let up = (4..30).map(|k| k as f32 * 0.2).find(|h| sim.world.solid(crate::sim::to_g(v.with_y(y + h)))).unwrap_or(9.9); format!("{:+.2}^{up:.1}", y - q.p.y) }).join("/"))).collect();
                    info!("途切れの床 {}", rows.join(" "));
                }
            }
            if next {
                info!("{step:?} 終わり {:.0}秒 {} 形{} 舗装{} 転圧{:.0}%", bot.t, bot.k, m.did(Stage::Shape), m.did(Stage::Pave), m.cliff.rolled_part(&m.fin) * 100.0);
            }
        }
        Step::Poke => {
            p.tool = Tool::Drill;
            let c = &m.cliff;
            if let Some(r) = c.rocks.iter().filter(|r| !r.fell).min_by(|a, b| a.at.distance_squared(p.pos).total_cmp(&b.at.distance_squared(p.pos))) {
                let foot = crate::finish::project(&c.plan, r.at).and_then(|(s, _)| crate::finish::at(&c.plan, s)).map_or(r.at, |q| q.p);
                if p.pos.with_y(0.0).distance(foot.with_y(0.0)) > 1.6 {
                    // 坑道は曲がっているので、道に沿って歩く
                    let s = |v: Vec3| crate::finish::project(&c.plan, v).map_or(0.0, |v| v.0);
                    let (a, b) = (s(p.pos), s(foot));
                    let to = if (b - a).abs() > 5.0 { crate::finish::at(&c.plan, a + (b - a).signum() * 4.0).map_or(foot, |q| q.p) } else { foot };
                    look_at(p, 0.0, to + Vec3::Y * 1.6);
                    p.input.go.y = 1.0;
                    p.input.run = true;
                } else {
                    look_at(p, 0.0, r.at);
                    p.input.primary = true;
                    if bot.k == 0 {
                        bot.k = 1;
                        commands.spawn(Screenshot::primary_window()).observe(save_to_disk("shots/work/bot_poke.png"));
                    }
                }
            }
            next = m.did(Stage::Scale) || bot.t > 180.0;
            if next {
                info!("浮石 {:.0}秒 足{:.0} 残り{:?} {}/{} できた{}", bot.t, p.pos, c.rocks.iter().filter(|r| !r.fell).map(|r| r.at.round()).collect::<Vec<_>>(), c.rocks.iter().filter(|r| r.fell).count(), c.rocks.len(), m.did(Stage::Scale));
            }
        }
        Step::Peel => {
            p.tool = Tool::Drill;
            let o = &m.old;
            let plan = &m.cliff.plan;
            // 坑内は道の真ん中を歩く
            let line = |v: Vec3| (0..o.line.len()).min_by(|a, b| o.line[*a].distance_squared(v).total_cmp(&o.line[*b].distance_squared(v))).unwrap_or(0);
            let here = line(p.pos);
            let far = p.pos.distance(o.line[here]) > 6.0;
            if let Some(s) = o.stones.iter().filter(|s| !o.fell.contains(&s.group) && s.group % 100 % 3 < 2 && (0.9..1.9).contains(&(s.at.translation.y - o.line[line(s.at.translation)].y))).min_by(|a, b| a.at.translation.distance_squared(p.pos).total_cmp(&b.at.translation.distance_squared(p.pos))) {
                let to = line(s.at.translation);
                let ahead = to as i32 - here as i32;
                if far || ahead.abs() > 2 {
                    let q = if far { plan[(0..plan.len()).min_by(|a, b| plan[*a].p.distance_squared(p.pos).total_cmp(&plan[*b].p.distance_squared(p.pos))).unwrap_or(0).max(3)].p.lerp(o.line[here], 0.5) } else { o.line[(here as i32 + ahead.signum() * 3) as usize] };
                    look_at(p, 0.0, q + Vec3::Y * 1.6);
                    p.input.go.y = 1.0;
                    p.input.run = ahead.abs() > 8;
                } else {
                    look_at(p, 0.0, s.at.translation);
                    p.input.primary = true;
                    if bot.k == 0 && o.fell.len() > 3 && !o.poke.is_empty() {
                        bot.k = 1;
                        commands.spawn(Screenshot::primary_window()).observe(save_to_disk("shots/work/bot_peel.png"));
                    }
                }
            }
            next = m.did(Stage::Peel) || bot.t > 200.0;
            if next || sim.world.tick.is_multiple_of(900) {
                info!("石積み {:.0}秒 {}/{} 足元{here}m できた{}", bot.t, o.fell.len(), o.groups.len(), m.did(Stage::Peel));
            }
        }
        Step::Guard => {
            let Some(i) = p.on else { return };
            let mc = &mut machines.0[i];
            let c = &m.cliff;
            let (s, _) = crate::finish::project(&c.plan, mc.pose.pos).unwrap_or((0.0, 0.0));
            let n = c.cols.len();
            let open = |q: &crate::cliff::Col| !q.netted() && (q.sprayed.count_ones() as usize) < q.rows();
            let todo = c.cols.iter().enumerate().filter(|(_, q)| open(q)).min_by(|a, b| a.1.pts[0].distance_squared(mc.pose.pos).total_cmp(&b.1.pts[0].distance_squared(mc.pose.pos)));
            // かごを上げる
            if let Some((k, q)) = todo {
                let to = crate::finish::project(&c.plan, q.pts[0]).map_or(s, |v| v.0);
                let ahead = to - s;
                let Some(a) = crate::finish::at(&c.plan, s + 5.0 * ahead.signum()) else { return };
                let d = way_out(sim, m.now, mc.pose.pos, s).unwrap_or(a.p - a.right() * 0.8) - mc.pose.pos;
                let back = ahead < 0.0;
                let turn = wrap(f32::atan2(-d.x, -d.z) + if back { std::f32::consts::PI } else { 0.0 } - mc.pose.yaw);
                // 離れた所へ移るときは、かごを下げて走る（トンネルもくぐれる）
                let far = ahead.abs() > 12.0;
                p.input.wheel = if far { -1.0 } else { 1.0 };
                let low = mc.j.a[1] < 0.0;
                // かごが岩の上に乗って下がらないときは、上げたまま少し動く
                bot.stuck = if far && !low { bot.stuck + dt } else { 0.0 };
                if ahead.abs() > 1.3 && (low || !far || bot.stuck > 6.0) {
                    p.input.go = Vec2::new((-turn * 2.5).clamp(-1.0, 1.0), if turn.abs() > 0.6 { 0.0 } else { ahead.signum() });
                }
                let spray = k * 10 >= n * 7;
                mc.auto_level = spray;
                let row = if spray { (0..q.rows()).find(|k| q.sprayed >> k & 1 == 0).unwrap_or(0) } else { q.rows() / 2 };
                look_at(p, mc.pose.yaw, q.mid(row));
                p.input.primary = ahead.abs() < 4.5;
                if bot.k < 2 && (bot.k == 0 && k > 3 && q.net > 0.3 || spray && k * 10 > n * 8) {
                    let name = ["net", "spray"][usize::from(spray)];
                    bot.k = 1 + usize::from(spray);
                    commands.spawn(Screenshot::primary_window()).observe(save_to_disk(format!("shots/work/bot_{name}.png")));
                }
            }
            if sim.world.tick.is_multiple_of(900) {
                let what = todo.map(|(k, q)| format!("{k}番 {:.0}m {:?} 網{:.1} 杭{} 塗{:b}/{}", crate::finish::project(&c.plan, q.pts[0]).map_or(0.0, |v| v.0), q.pts, q.net, q.pins, q.sprayed, q.rows()));
                info!("法面 {:.0}秒 {s:.0}m {:.0}% 列{n} {what:?} {}", bot.t, c.slope_part() * 100.0, machines.0[i].why(sim));
                if s < 0.0 {
                    let near: Vec<String> = machines.0.iter().map(|m| format!("{:?}({:.1},{:.1})", m.kind, m.pose.pos.x, m.pose.pos.z)).collect();
                    info!("出口 {:?} 入力{:?} {} {}", way_out(sim, m.now, machines.0[i].pose.pos, s), p.input.go, machines.0[i].why(sim), near.join(" "));
                }
            }
            next = m.did(Stage::Slope) || bot.t > 400.0;
            if next {
                info!("法面 {:.0}秒 {:.0}% 列{n} できた{}", bot.t, c.slope_part() * 100.0, m.did(Stage::Slope));
            }
        }
        Step::Posts => {
            p.tool = Tool::Fit;
            let c = &m.cliff;
            let mut slots = c.slots(&m.fin);
            slots.extend(c.mirror_slots(&m.fin));
            if let Some((_, q, r)) = slots.iter().filter(|s| !c.posts.contains(&s.0)).min_by(|a, b| a.1.distance_squared(p.pos).total_cmp(&b.1.distance_squared(p.pos))) {
                let stand = *q + *r * 1.9;
                if p.pos.with_y(0.0).distance(stand.with_y(0.0)) > 2.4 {
                    // 道に沿って歩く。まっすぐ向かうと、斜面に当たる
                    let s = |v: Vec3| crate::finish::project(&c.plan, v).map_or(0.0, |v| v.0);
                    let (a, b) = (s(p.pos), s(stand));
                    let to = if (b - a).abs() > 6.0 { crate::finish::at(&c.plan, a + (b - a).signum() * 4.0).map_or(stand, |q| q.p) } else { stand };
                    look_at(p, 0.0, to + Vec3::Y * 1.6);
                    p.input.go.y = 1.0;
                    p.input.run = p.pos.distance(stand) > 6.0;
                } else {
                    look_at(p, 0.0, *q + Vec3::Y * 0.4);
                    p.input.primary = true;
                    if bot.k == 0 && c.posts.len() > 6 && c.driving.is_some_and(|d| d.1 > 0.3) {
                        bot.k = 1;
                        commands.spawn(Screenshot::primary_window()).observe(save_to_disk("shots/work/bot_hammer.png"));
                    }
                }
            }
            next = m.did(Stage::Rail) && (c.bends.is_empty() || m.did(Stage::Mirror)) || bot.t > 420.0;
            if next {
                info!("支柱 足{:?} 残り{:?} {:.0}秒 {}/{} できた{}", p.pos, slots.iter().filter(|s| !c.posts.contains(&s.0)).map(|s| (s.1, sim.surface(s.1.x, s.1.z))).collect::<Vec<_>>(), bot.t, c.posts.len(), slots.len(), m.did(Stage::Rail));
            }
        }
        Step::Coat => {
            // 坑口から奥へ歩きながら、ぐるりと塗る
            let plan = &m.cliff.plan;
            let (s, off) = crate::finish::project(plan, p.pos).unwrap_or((0.0, 0.0));
            let from = plan.iter().find(|q| q.covered).map_or(0.0, |q| q.s) - 5.0;
            let end = plan.iter().rev().find(|q| q.covered).map_or(0.0, |q| q.s) + 2.0;
            let Some(q) = crate::finish::at(plan, s) else { return };
            let spin = bot.t * 2.6;
            let side_now = spin.sin();
            p.tool = Tool::Spray;
            p.input.wheel = 1.0;
            p.input.primary = s > from;
            let head = f32::atan2(-q.d.x, -q.d.z);
            p.yaw = wrap(head + side_now * 1.25);
            p.pitch = 0.35 + (spin * 0.5).sin() * 0.75;
            // 頭の向きに関係なく、道の真ん中をまっすぐ進む
            let slow = if from - s > 1.0 { 1.0 } else if s - from > 1.0 { 0.2 } else { 0.4 };
            let want = q.d * slow - q.right() * (off * 0.3).clamp(-0.5, 0.5);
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
            let lane = f.used()[bot.k.min(f.used().len() - 1)];
            // 行って、帰って、また行く
            let back = bot.k == 1;
            let end = f.len();
            match p.push {
                None => match f.marker {
                    Some((q, _)) if p.near_cart.is_none() => {
                        // 遠いあいだは、道に沿って歩く
                        let on = |v: Vec3| crate::finish::project(&f.road, v).map_or(0.0, |s| s.0);
                        let (a, b) = (on(p.pos), on(q));
                        let via = crate::finish::at(&f.road, a + (b - a).clamp(-7.0, 7.0)).filter(|_| (b - a).abs() > 8.0);
                        look_at(p, 0.0, via.map_or(q, |v| v.p) + Vec3::Y * 1.5);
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
            if p.push.is_none() && sim.world.tick.is_multiple_of(300) {
                info!("ラインマーカーへ 今{:.1} 台{:?} 手{:?} 乗る{:?} 詰まり{:.1}", p.pos, f.marker, p.near_cart, p.near, bot.jam.0);
            }
            next = m.did(Stage::Line) || bot.k > 3 || bot.stuck > if p.push.is_some() { 45.0 } else { 120.0 };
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
        Step::Ride => {
            // 対岸からの眺めを、途中で1枚
            if bot.k == 0 && m.kind.cliff() && m.bus > 60.0 && local.fly.is_some() && bot.t > 4.0 {
                bot.k = 1;
                commands.spawn(Screenshot::primary_window()).observe(save_to_disk("shots/work/bot_across.png"));
            }
            next = m.stage == Stage::Done && bot.t > 6.0 && local.fly.is_none() || bot.t > 150.0
        }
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

/// 崖の道の置き場から出るまでに目指す点。並んだ重機の前まで真っすぐ出てから、道の入口へ向かう。
fn way_out(sim: &Sim, k: usize, pos: Vec3, s: f32) -> Option<Vec3> {
    let place = &sim.feat.places[k];
    let (yard, start) = (feature_point(place.yard), feature_point(place.start));
    let gate = place.spur().map_or(start, |p| feature_point(p[0]));
    // 置き場が道の横にあると、道の上の距離だけでは出たかどうか分からない
    let d = (pos - yard).abs();
    let inside = d.x < place.yard_half[0] as f32 / 1024.0 + 1.0 && d.z < place.yard_half[1] as f32 / 1024.0 - 2.0;
    let far = place.kind == sim_core::worldgen::SiteKind::Bends && s < 12.0 && pos.with_y(0.0).distance(start.with_y(0.0)) > 9.0 && pos.x < start.x - 4.0;
    if !inside && !far && s > 1.0 || pos.with_y(0.0).distance(start.with_y(0.0)) < 6.0 {
        None
    } else if pos.z > yard.z - 7.5 && !(place.kind == sim_core::worldgen::SiteKind::Bends && pos.x > gate.x) {
        Some(pos - Vec3::Z * 6.0)
    } else {
        // 砂利の道に乗ってから、道に沿って起点へ
        let d = (start - gate).with_y(0.0);
        let t = ((pos - gate).with_y(0.0).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        let on = gate + d * t;
        Some(if on.with_y(0.0).distance(pos.with_y(0.0)) > 3.5 { on } else { gate + d * (t + 7.0 / d.length()).min(1.0) })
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
