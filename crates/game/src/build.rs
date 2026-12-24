//! 上から見て小物を置くときの画面。絵の一覧から選び、並べ方を切り替える。
//! 置く動きそのものは yard.rs が 60Hz の刻みで行う。ここは、選んだことを渡すだけ。

use crate::audio::Sound;
use crate::player::{Local, Players};
use crate::ui::{DIM, Fonts, INK, PAPER, Page, SHU, Ui, text};
use crate::yard::{CHOICES, KINDS, Yard, label};
use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};

/// 絵の1つ分（画素）と、並び。tools/blender/icons.py と合わせる
const CELL: f32 = 128.0;
const COLS: usize = 8;

#[derive(Component)]
struct Panel;
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Do {
    Pick(usize),
    /// 1つずつか、線に並べるか
    Line(bool),
    Along,
    Gap(i32),
    Turn,
    Undo,
}
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Say {
    Name,
    State,
    Gap,
}

pub struct BuildPlugin;
impl Plugin for BuildPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (open, (over, show).run_if(any_with_component::<Panel>)).chain()).add_observer(pressed);
    }
}

fn open(mut commands: Commands, local: Res<Local>, ui: Res<Ui>, fonts: Option<Res<Fonts>>, assets: Res<AssetServer>, old: Query<Entity, With<Panel>>) {
    let want = local.build && local.fly.is_some() && ui.page == Page::Play && !ui.hidden;
    if want != old.is_empty() {
        return;
    }
    if !want {
        for e in &old {
            commands.entity(e).despawn();
        }
        return;
    }
    let Some(f) = fonts else { return };
    let sheet = assets.load("ui/props.png");
    let word = |r: &mut ChildSpawnerCommands, d: Do, w: f32, s: &str| {
        r.spawn((
            Button,
            Hovered::default(),
            d,
            Node { min_width: px(w), padding: UiRect::axes(px(10), px(4)), border: UiRect::bottom(px(3)), justify_content: JustifyContent::Center, ..default() },
            BorderColor::all(Color::NONE),
            BackgroundColor(Color::NONE),
            children![text(&f.body, 17.0, PAPER, s)],
        ));
    };
    commands
        .spawn((
            Panel,
            Node { position_type: PositionType::Absolute, width: percent(100), bottom: px(24), justify_content: JustifyContent::Center, ..default() },
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn((Hovered::default(), Tray, Node { flex_direction: FlexDirection::Column, padding: UiRect::axes(px(18), px(10)), row_gap: px(6), ..default() }, BackgroundColor(INK.with_alpha(0.95)))).with_children(|q| {
                q.spawn(Node { align_items: AlignItems::Baseline, column_gap: px(4), ..default() }).with_children(|r| {
                    r.spawn((Say::Name, text(&f.bold, 22.0, PAPER, ""), Node { margin: UiRect::right(px(14)), ..default() }));
                    r.spawn((Say::State, text(&f.body, 17.0, DIM, "")));
                    r.spawn(Node { flex_grow: 1.0, ..default() });
                    word(r, Do::Line(false), 0.0, "1つずつ");
                    word(r, Do::Line(true), 0.0, "線に並べる");
                    word(r, Do::Along, 0.0, "道に沿わせる");
                    r.spawn(Node { width: px(8), ..default() });
                    word(r, Do::Gap(-1), 34.0, "−");
                    r.spawn((Say::Gap, text(&f.body, 17.0, PAPER, ""), Node { width: px(112), ..default() }, TextLayout::justify(Justify::Center)));
                    word(r, Do::Gap(1), 34.0, "＋");
                    r.spawn(Node { width: px(8), ..default() });
                    word(r, Do::Turn, 0.0, "90度回す");
                    word(r, Do::Undo, 0.0, "取り消す");
                });
                q.spawn(Node { flex_wrap: FlexWrap::Wrap, width: px(16.0 * 72.0 + 6.0), row_gap: px(2), ..default() }).with_children(|r| {
                    for k in 0..CHOICES {
                        let at = Vec2::new((k % COLS) as f32, (k / COLS) as f32) * CELL;
                        r.spawn((
                            Button,
                            Hovered::default(),
                            Do::Pick(k),
                            Node { width: px(68), height: px(66), margin: UiRect::horizontal(px(2)), padding: UiRect::axes(px(4), px(2)), flex_shrink: 0.0, border: UiRect::bottom(px(3)), ..default() },
                            BorderColor::all(Color::NONE),
                            BackgroundColor(Color::NONE),
                            children![(
                                ImageNode { image: sheet.clone(), rect: Some(Rect::from_corners(at, at + CELL)), ..default() },
                                Node { width: percent(100), height: percent(100), ..default() },
                                Pickable::IGNORE,
                            )],
                        ));
                    }
                });
                q.spawn(text(&f.body, 16.0, DIM, "左 置く・つかむ　右 やめる　右を押したまま 見まわす　Q E 向き、間隔　R 90度　C 並べ方　G 道沿い　X 片づける　Z 取り消す　F 終わる"));
            });
        });
}

#[derive(Component)]
struct Tray;

/// 一覧の上にいる間は、押しても地面には置かない。
fn over(mut local: ResMut<Local>, trays: Query<&Hovered, With<Tray>>) {
    let on = trays.iter().any(|h| h.get());
    if local.over != on {
        local.over = on;
    }
}

fn pressed(ev: On<Activate>, acts: Query<&Do>, local: Res<Local>, mut players: ResMut<Players>, sound: Option<Res<Sound>>) {
    let Ok(act) = acts.get(ev.entity) else { return };
    if let Some(s) = sound {
        s.click();
    }
    let Some(p) = players.0.iter_mut().find(|p| p.id == local.id) else { return };
    let h = &mut p.hand;
    match *act {
        Do::Pick(k) => (h.pick, h.held, h.from) = (k, None, None),
        Do::Line(on) => (h.line, h.from) = (on, None),
        Do::Along => h.along = !h.along,
        Do::Gap(d) => {
            if let (gap, true) = h.spacing() {
                h.gap = ((gap * 2.0).round() / 2.0 + d as f32 * 0.5).clamp(1.0, 12.0);
            }
        }
        Do::Turn => p.input.flip = true,
        Do::Undo => p.input.undo = true,
    }
}

fn show(local: Res<Local>, players: Res<Players>, yard: Option<Res<Yard>>, mut acts: Query<(&Do, &Hovered, &mut BackgroundColor, &mut BorderColor)>, mut says: Query<(&Say, &mut Text)>) {
    let Some(p) = players.0.iter().find(|p| p.id == local.id) else { return };
    let h = &p.hand;
    let row = h.line || h.pair().is_some();
    let mut tip = None;
    for (d, over, mut back, mut edge) in &mut acts {
        let on = match *d {
            Do::Pick(k) => k == h.pick,
            Do::Line(l) => l == row,
            Do::Along => h.along,
            _ => false,
        };
        if over.get()
            && let Do::Pick(k) = d
        {
            tip = Some(label(*k));
        }
        back.set_if_neq(BackgroundColor(PAPER.with_alpha(match (over.get(), on) {
            (true, _) => 0.2,
            (_, true) => 0.13,
            _ => 0.0,
        })));
        edge.set_if_neq(BorderColor { bottom: if on { SHU } else { Color::NONE }, ..BorderColor::all(Color::NONE) });
    }
    let of = |k: Option<u32>| k.and_then(|k| yard.as_ref()?.things.get(&k)).map(|t| t.kind().label);
    for (s, mut t) in &mut says {
        let new = match s {
            Say::Name => tip.unwrap_or(label(h.pick)).into(),
            Say::State => match (h.snag, of(h.held), of(h.point)) {
                (Some(s), ..) => s.into(),
                (_, Some(n), _) => format!("{n}を運んでいる"),
                (_, _, Some(n)) => format!("{n}：左でつかむ、X で片づける"),
                _ if h.from.is_some() && h.plan.is_empty() => "左で、線の終わりを決める".into(),
                _ if h.from.is_some() => format!("{}個を並べる。左で決める、右でやめる", h.plan.len()),
                _ if h.snapped => "となりの端につながる".into(),
                _ if row => "左で、線の始まりを決める".into(),
                _ => format!("置いた数　{} / {}", yard.as_ref().map_or(0, |y| y.things.len()), crate::yard::MAX),
            },
            Say::Gap => match h.spacing() {
                _ if !row => String::new(),
                (gap, true) => format!("間隔　{gap:.1} m"),
                _ if KINDS.get(h.pick).is_some_and(|k| k.joint) || h.pair().is_some() => "端をつなげる".into(),
                _ => String::new(),
            },
        };
        if t.0 != new {
            t.0 = new;
        }
    }
}
