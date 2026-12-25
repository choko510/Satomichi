//! 工事の前と後の写真。着工の前と開通の後に、同じ場所から撮り、並べて見せる。

use crate::mission::{Job, Mission, Stage};
use crate::player::{Fly, Local as Me, Notice, Players};
use crate::sim::Sim;
use crate::ui::{Fonts, INK, PAPER, Page, SHU, Ui, text};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use sim_core::worldgen::SiteKind;
use std::path::PathBuf;

/// 写真を撮る所と、狙い。工事で形の変わらない所を選ぶ。
pub fn spot(sim: &Sim, j: &Job) -> (Vec3, Vec3) {
    let p = &j.cliff.plan;
    match j.kind {
        SiteKind::Old => {
            let m = j.old.line[j.old.mouths[0]];
            let s = crate::finish::project(p, m).map_or(60.0, |v| v.0);
            let q = crate::finish::at(p, s - 19.0).unwrap_or(p[0]);
            (q.p - q.right() * 0.8 + Vec3::Y * 2.4, m + Vec3::Y * 2.6)
        }
        SiteKind::Bends => {
            let mid = p.iter().map(|q| q.p).sum::<Vec3>() / p.len() as f32;
            (mid + Vec3::new(-10.0, 52.0, 74.0), mid + Vec3::new(2.0, 0.0, -2.0))
        }
        _ => crate::cliff::across(sim, p),
    }
}

/// 撮った写真のファイル。保存データの隣に置く。
fn file(place: usize, after: bool) -> PathBuf {
    crate::save::slot().with_extension("").join(format!("{}_{}.jpg", place + 1, if after { "after" } else { "before" }))
}

/// 撮影の進み。視点を移し、画面が落ち着いてから撮って、もとへ戻る。
struct Taking {
    place: usize,
    after: bool,
    t: f32,
    shot: bool,
    /// もとの視点（上から見ていたとき）
    from: Option<Fly>,
    /// もとの時刻と、光が変わる間の目隠し
    hour: f32,
    cover: Option<Entity>,
}
#[derive(Resource, Default)]
struct Camera {
    now: Option<Taking>,
    /// 開通してから、並べて見せるまでの待ち
    wait: f32,
    show: Option<usize>,
}
#[derive(Component)]
struct Board(f32);

pub struct PhotoPlugin;
impl Plugin for PhotoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Camera>().add_systems(Update, (take, board, close).chain().run_if(resource_exists::<Sim>).run_if(resource_exists::<Fonts>));
    }
}

const SETTLE: f32 = 1.6;

#[allow(clippy::too_many_arguments)]
fn take(mut commands: Commands, mut cam: ResMut<Camera>, args: Res<crate::Args>, sim: Res<Sim>, mut mission: ResMut<Mission>, mut local: ResMut<Me>, mut ui: ResMut<Ui>, players: Res<Players>, machines: Res<crate::machines::Machines>, voxels: Res<crate::voxels::VoxelView>, warm: Res<crate::warm::Warm>, time: Res<Time<Real>>, mut sky: ResMut<crate::sky::Sky>, mut say: MessageWriter<Notice>) {
    if args.shots.is_some() || args.bench.is_some() || args.replay.is_some() {
        return;
    }
    let dt = time.delta_secs().min(0.1);
    if let Some(t) = &mut cam.now {
        t.t += dt;
        if ui.page != Page::Play || mission.now != t.place || local.fly.is_none() {
            // 途中でメニューを開いたり、Tab で戻ったりしたら、撮らずに終わる
            ui.hidden = false;
            sky.hour = t.hour;
            if let Some(e) = t.cover {
                commands.entity(e).despawn();
            }
            cam.now = None;
            return;
        }
        // 撮る少し前に目隠しを外す
        if !t.shot && t.t > SETTLE - 0.12 && let Some(e) = t.cover.take() {
            commands.entity(e).despawn();
        }
        if !t.shot && t.t > SETTLE && (voxels.is_idle() || t.t > SETTLE * 3.0) {
            let path = file(t.place, t.after);
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
            let j = &mut mission.jobs[t.place];
            j.photo[usize::from(t.after)] = true;
            if !t.after {
                j.light = Some(sky.hour);
            }
            (t.shot, t.t) = (true, 0.0);
        } else if t.shot && t.t > 0.5 {
            let (place, after, from) = (t.place, t.after, t.from);
            sky.hour = t.hour;
            cam.now = None;
            ui.hidden = false;
            local.blend = local.fly.map(|f| (f.view(), 0.0));
            local.fly = from;
            if after {
                cam.show = Some(place);
            } else {
                say.write(Notice("着工前の写真を撮りました。開通したら、並べて見比べられます".into()));
            }
        }
        return;
    }
    let k = mission.now;
    let j = &mission.jobs[k];
    let free = ui.page == Page::Play && !ui.hidden && warm.ready && local.blend.is_none() && !local.build && j.kind != SiteKind::Tunnel && !j.cliff.plan.is_empty();
    let after = j.did(Stage::Bus);
    cam.wait = if free && local.fly.is_none() && j.photo != [true; 2] { cam.wait + dt } else { 0.0 };
    // 着いて一息おいてから。開通の後は、最初の車を見送ってから
    let ready = if after { j.photo == [true, false] && cam.wait > 3.5 } else { !j.photo[0] && !j.did(Stage::Cut) && j.cliff.from.is_some_and(|f| j.cliff.cut < f + 0.04) && cam.wait > 1.2 };
    if !ready || players.0.iter().any(|p| p.id == local.id && (p.push.is_some() || p.input.primary)) {
        return;
    }
    let Some(me) = players.0.iter().find(|p| p.id == local.id) else { return };
    let (at, to) = spot(&sim, j);
    let hour = sky.hour;
    // 開通後は、着工前と同じ時刻の光で撮る。光が変わる間は幕を下ろし、開いた一瞬に撮る
    let cover = after.then(|| {
        sky.hour = j.light.unwrap_or(hour);
        commands.spawn((Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() }, BackgroundColor(Color::BLACK), GlobalZIndex(19))).id()
    });
    local.blend = (!after).then(|| (me.view(&sim, &machines, 1.0), 0.0));
    cam.now = Some(Taking { place: k, after, t: 0.0, shot: false, from: local.fly, hour, cover });
    local.fly = Some(Fly::toward(at, to));
    ui.hidden = true;
}

/// ファイルを読んで、画面に出す大きさにする。
fn read(place: usize, after: bool, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    let i = image::open(file(place, after)).ok()?.resize(1280, 720, image::imageops::FilterType::Triangle);
    Some(images.add(Image::from_dynamic(i, true, RenderAssetUsages::RENDER_WORLD)))
}

/// 2枚の写真を並べた台紙。
fn board(mut commands: Commands, mut cam: ResMut<Camera>, mut ui: ResMut<Ui>, sim: Res<Sim>, fonts: Res<Fonts>, mut images: ResMut<Assets<Image>>) {
    let Some(k) = cam.show.take() else { return };
    let (Some(a), Some(b)) = (read(k, false, &mut images), read(k, true, &mut images)) else { return };
    let name = sim.feat.places[k].name;
    ui.hidden = true;
    commands
        .spawn((
            Board(0.0),
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, justify_content: JustifyContent::Center, row_gap: px(26), ..default() },
            BackgroundColor(Color::srgba(0.02, 0.022, 0.02, 0.82)),
            GlobalZIndex(20),
        ))
        .with_children(|p| {
            p.spawn(text(&fonts.bold, 38.0, PAPER, name));
            p.spawn(Node { column_gap: px(34), justify_content: JustifyContent::Center, width: percent(94), ..default() }).with_children(|r| {
                for (i, (label, tint)) in [(a, ("着工前", INK)), (b, ("開通", SHU))] {
                    // 白い縁のある印画紙
                    r.spawn((Node { flex_direction: FlexDirection::Column, width: percent(48), padding: UiRect { left: px(14), right: px(14), top: px(14), bottom: px(12) }, row_gap: px(10), ..default() }, BackgroundColor(PAPER))).with_children(|q| {
                        q.spawn((ImageNode::new(i), Node { width: percent(100), aspect_ratio: Some(16.0 / 9.0), ..default() }));
                        q.spawn((text(&fonts.bold, 24.0, tint.with_alpha(1.0), label), TextLayout::justify(Justify::Center)));
                    });
                }
            });
            p.spawn(text(&fonts.body, 19.0, PAPER.with_alpha(0.75), "左クリックか E で閉じる"));
        });
}

fn close(mut commands: Commands, mut boards: Query<(Entity, &mut Board)>, args: Res<crate::Args>, mut ui: ResMut<Ui>, mouse: Res<ButtonInput<MouseButton>>, keys: Res<ButtonInput<KeyCode>>, time: Res<Time<Real>>) {
    for (e, mut b) in &mut boards {
        b.0 += time.delta_secs();
        let asked = b.0 > 0.6 && (mouse.just_pressed(MouseButton::Left) || keys.any_just_pressed([KeyCode::KeyE, KeyCode::Escape, KeyCode::Tab]));
        if asked || ui.page != Page::Play || args.bot.is_some() && b.0 > 3.0 {
            commands.entity(e).despawn();
            ui.hidden = false;
        }
    }
}
