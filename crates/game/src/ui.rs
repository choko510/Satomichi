//! 画面の文字とメニュー。墨色の下地に生成りの文字、差し色は重機と同じ朱色。

use crate::Args;
use crate::audio::Sound;
use crate::finish::{Cart, Phase};
use crate::machines::{Kind, Machines};
use crate::mission::{Mission, Stage, markers};
use crate::player::{Local, Notice, Players, Tool};
use crate::save::{Everything, dir, slot};
use crate::sim::Sim;
use crate::sky::{MainCamera, Sky};
use crate::upscaler::Way;
use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui::Pressed,
    ui_widgets::{Activate, Button},
    window::{MonitorSelection, PrimaryWindow, WindowMode},
};
use serde::{Deserialize, Serialize};
use sim_core::{CollapseMode, world::BUCKET_CAP};

pub const INK: Color = Color::srgba(0.055, 0.06, 0.058, 0.78);
pub const PAPER: Color = Color::srgb(0.93, 0.915, 0.875);
pub const DIM: Color = Color::srgba(0.93, 0.915, 0.875, 0.62);
pub const SHU: Color = Color::srgb(0.90, 0.34, 0.17);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Loading,
    Title,
    Play,
    Pause,
    Settings,
    Help,
    About,
}

#[derive(Resource)]
pub struct Ui {
    pub page: Page,
    back: Page,
    shown: Option<Page>,
    pub hidden: bool,
    /// 保存や読み込みができなかった理由。メニューに出す
    trouble: Option<String>,
}

impl Ui {
    /// 題字の後ろの景色を映しているか。題字から開いた設定なども含む
    pub fn over_title(&self) -> bool {
        match self.page {
            Page::Title | Page::Loading => true,
            Page::Settings | Page::Help | Page::About => self.back == Page::Title,
            Page::Play | Page::Pause => false,
        }
    }
}

#[derive(Resource, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub volume: f32,
    pub sensitivity: f32,
    pub fov: f32,
    pub collapse: CollapseMode,
    pub fullscreen: bool,
    pub hints: bool,
    pub quality: u8,
    /// 拡大のしかた（upscaler::Way の番号）。初めて遊ぶ人は DLSS にしておき、使えない環境では `Way::usable` が FSR、標準の順に替える。
    /// この項目がない古い設定ファイルは、これまでどおり標準
    #[serde(default)]
    pub way: u8,
    /// DLSS のモデル（upscaler::MODELS の番号）
    pub model: u8,
    /// 描く画素を減らして、速さを優先する
    pub fast: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self { volume: 0.7, sensitivity: 1.0, fov: 66.0, collapse: CollapseMode::Standard, fullscreen: true, hints: true, quality: 1, way: Way::Dlss as u8, model: 2, fast: false }
    }
}
impl Settings {
    pub fn load() -> Self {
        std::fs::read_to_string(dir().join("settings.ron")).ok().and_then(|s| ron::from_str::<Self>(&s).ok()).unwrap_or_default().tidy()
    }
    /// 設定ファイルは手で書き換えられるので、範囲の外の値を直してから使う。
    fn tidy(mut self) -> Self {
        let d = Self::default();
        let fix = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        self.volume = fix(self.volume, 0.0, 1.0, d.volume);
        self.sensitivity = fix(self.sensitivity, 0.2, 3.0, d.sensitivity);
        self.fov = fix(self.fov, 50.0, 98.0, d.fov);
        self.quality = self.quality.min(2);
        self.way = Way::of(self.way) as u8;
        self.model = self.model.min(2);
        self
    }
    fn save(&self) {
        let _ = std::fs::create_dir_all(dir());
        if let Ok(s) = ron::to_string(self) {
            let _ = std::fs::write(dir().join("settings.ron"), s);
        }
    }
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Act {
    Continue,
    Start,
    Resume,
    Save,
    Load,
    Restart,
    Recall,
    Go(Page),
    Back,
    Title,
    Quit,
    Set(Item, i32),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Item {
    Volume,
    Sensitivity,
    Fov,
    Collapse,
    Full,
    Hints,
    Quality,
    Way,
    Model,
    Fast,
    Hour,
    Mist,
}

#[derive(Component)]
struct Menu;
#[derive(Component)]
struct Hud;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Label {
    StageNo,
    StageTitle,
    StageDetail,
    /// 作業の一覧の1行
    Task(u8),
    Hints,
    Name,
    Gauge,
    Prompt,
    Toast,
    Distance,
}
#[derive(Component)]
struct Bar;
#[derive(Component)]
struct BarFill;
#[derive(Component)]
struct TaskList;
const MAX_TASKS: usize = 14;
#[derive(Component)]
struct Marker;
/// 上から見たときの、場所の旗
#[derive(Component)]
struct PlaceFlag(usize);
#[derive(Component)]
struct Dot;
#[derive(Component)]
struct MachinePanel;
#[derive(Component)]
struct PromptBox;
#[derive(Component)]
struct ToastBox;
#[derive(Component)]
struct HintsBox;

#[derive(Resource)]
pub struct Fonts {
    pub body: Handle<Font>,
    pub bold: Handle<Font>,
}

pub struct UiPlugin;
impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Ui { page: Page::Loading, back: Page::Title, shown: None, hidden: false, trouble: None })
            .insert_resource(Settings::load())
            .add_systems(Startup, |mut c: Commands, a: Res<AssetServer>| {
                c.insert_resource(Fonts {
                    body: a.load("fonts/ZenKakuGothicNew-Medium.ttf"),
                    bold: a.load("fonts/ZenKakuGothicNew-Bold.ttf"),
                });
            })
            .add_systems(Update, (scale, keys, pages, apply_settings, looks).chain())
            .add_systems(
                RunFixedMainLoop,
                title_view.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop).run_if(|ui: Res<Ui>| ui.over_title()),
            )
            .add_systems(Update, (hud, marker, flags, toast).run_if(resource_exists::<Sim>).after(pages))
            .add_observer(pressed);
    }
}

fn scale(windows: Query<&Window, With<PrimaryWindow>>, mut s: ResMut<UiScale>) {
    let Some(w) = windows.iter().next() else { return };
    let v = (w.height() / 1080.0).clamp(0.5, 3.0);
    if (s.0 - v).abs() > 0.001 {
        s.0 = v;
    }
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut ui: ResMut<Ui>,
    mut set: ResMut<Settings>,
    mut all: Option<Everything>,
    mut say: MessageWriter<Notice>,
    local: Res<Local>,
) {
    if local.auto {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        ui.page = match ui.page {
            Page::Play => Page::Pause,
            Page::Pause => Page::Play,
            Page::Settings | Page::Help | Page::About => ui.back,
            p => p,
        };
    }
    // ほかの窓に移ったら、止めて待つ
    if ui.page == Page::Play && windows.iter().any(|w| !w.focused) {
        ui.page = Page::Pause;
    }
    if keys.just_pressed(KeyCode::F11) {
        set.fullscreen = !set.fullscreen;
        set.save();
    }
    if ui.page == Page::Play {
        if keys.just_pressed(KeyCode::KeyH) {
            set.hints = !set.hints;
            set.save();
        }
        if keys.just_pressed(KeyCode::F10) {
            ui.hidden = !ui.hidden;
        }
        if keys.just_pressed(KeyCode::F5)
            && let Some(a) = &mut all
        {
            say.write(Notice(match a.save() {
                Ok(()) => "保存しました".into(),
                Err(e) => format!("保存できません：{e}"),
            }));
        }
    }
}

fn pressed(
    ev: On<Activate>,
    acts: Query<&Act>,
    mut ui: ResMut<Ui>,
    mut set: ResMut<Settings>,
    mut all: Everything,
    local: Res<Local>,
    sound: Res<Sound>,
    mut say: MessageWriter<Notice>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(act) = acts.get(ev.entity) else { return };
    sound.click();
    let was = ui.trouble.take();
    // 保存できなかったら、一度は止まって知らせる。もう一度選べば、保存せずに進む
    let keep = |ui: &mut Ui, all: &Everything| match all.save() {
        Err(e) if was.as_deref().is_none_or(|s| !s.starts_with("保存")) => {
            ui.trouble = Some(format!("保存できませんでした：{e}\nもう一度選ぶと、保存せずに進みます"));
            ui.shown = None;
            false
        }
        _ => true,
    };
    match *act {
        Act::Resume => ui.page = Page::Play,
        Act::Start => {
            all.restart();
            ui.page = Page::Play;
        }
        Act::Restart => {
            all.restart();
            ui.page = Page::Play;
            say.write(Notice("最初からやり直します".into()));
        }
        Act::Continue | Act::Load => match all.load() {
            Ok(()) => ui.page = Page::Play,
            Err(e) => {
                ui.trouble = Some(format!("読み込めませんでした：{e}"));
                ui.shown = None;
            }
        },
        Act::Save => {
            say.write(Notice(match all.save() {
                Ok(()) => "保存しました".into(),
                Err(e) => format!("保存できません：{e}"),
            }));
            ui.page = Page::Play;
        }
        Act::Recall => {
            // 埋まったり落ちたりした重機を、置き場へ戻す
            let park = crate::machines::park(&all.sim, all.mission.now);
            // 自分が乗っているものも戻す。ほかの人が運転しているものは、そのまま
            for (m, p) in all.machines.0.iter_mut().zip(park.0) {
                if m.driver.is_none_or(|d| d == local.id) {
                    m.place(p.pose.pos, p.pose.yaw);
                }
            }
            say.write(Notice("重機を置き場へ戻しました".into()));
            ui.page = Page::Play;
        }
        Act::Go(p) => {
            ui.back = ui.page;
            ui.page = p;
        }
        Act::Back => ui.page = ui.back,
        Act::Title => {
            if keep(&mut ui, &all) {
                ui.page = Page::Title;
            }
        }
        Act::Quit => {
            if ui.page != Page::Pause || keep(&mut ui, &all) {
                exit.write(AppExit::Success);
            }
        }
        Act::Set(item, d) => {
            let step = |v: f32, s: f32, lo: f32, hi: f32| ((v + s * d as f32).clamp(lo, hi) * 100.0).round() / 100.0;
            match item {
                Item::Volume => set.volume = step(set.volume, 0.1, 0.0, 1.0),
                Item::Sensitivity => set.sensitivity = step(set.sensitivity, 0.1, 0.2, 3.0),
                Item::Fov => set.fov = step(set.fov, 4.0, 50.0, 98.0),
                Item::Collapse => {
                    let l = [CollapseMode::Sandbox, CollapseMode::Standard, CollapseMode::Craftsman];
                    let k = l.iter().position(|c| *c == set.collapse).unwrap_or(1) as i32;
                    set.collapse = l[(k + d).clamp(0, 2) as usize];
                }
                Item::Full => set.fullscreen = d > 0,
                Item::Hints => set.hints = d > 0,
                Item::Quality => set.quality = (set.quality as i32 + d).clamp(0, 2) as u8,
                Item::Way => set.way = Way::of(set.way).step(d) as u8,
                Item::Model => set.model = (set.model as i32 + d).clamp(0, 2) as u8,
                Item::Fast => set.fast = d > 0,
                Item::Hour => {
                    all.sky.speed = 0.0;
                    all.sky.hour = (all.sky.hour + d as f32 * 0.5).rem_euclid(24.0);
                }
                Item::Mist => all.sky.mist = step(all.sky.mist, 0.1, 0.0, 1.0),
            }
            set.save();
            ui.shown = None;
        }
    }
}

pub fn text(f: &Handle<Font>, size: f32, color: Color, s: impl Into<String>) -> impl Bundle {
    (Text::new(s), TextFont { font: f.clone().into(), font_size: FontSize::Px(size), ..default() }, TextColor(color))
}

fn pages(
    mut commands: Commands,
    mut ui: ResMut<Ui>,
    fonts: Res<Fonts>,
    set: Res<Settings>,
    sky: Res<Sky>,
    mission: Res<Mission>,
    old: Query<Entity, With<Menu>>,
    huds: Query<Entity, With<Hud>>,
    mut local: ResMut<Local>,
    mut sim: Option<ResMut<Sim>>,
) {
    let playing = ui.page == Page::Play;
    if !local.auto {
        if local.captured != playing {
            local.captured = playing;
        }
        // 題字の画面では止めない。山の土は動いていてよい
        let stop = !matches!(ui.page, Page::Play | Page::Title);
        if let Some(s) = &mut sim
            && s.paused != stop
        {
            s.paused = stop;
        }
    }
    if ui.shown == Some(ui.page) {
        return;
    }
    ui.shown = Some(ui.page);
    for e in &old {
        commands.entity(e).despawn();
    }
    if playing != !huds.is_empty() {
        for e in &huds {
            commands.entity(e).despawn();
        }
        if playing {
            spawn_hud(&mut commands, &fonts);
        }
    }
    if playing {
        return;
    }
    let (b, h) = (fonts.body.clone(), fonts.bold.clone());
    let shade = |a: f32| BackgroundGradient::from(LinearGradient::to_right(vec![
        ColorStop::percent(Color::srgba(0.03, 0.035, 0.035, a), 0.0),
        ColorStop::percent(Color::srgba(0.03, 0.035, 0.035, a * 0.75), 34.0),
        ColorStop::percent(Color::srgba(0.03, 0.035, 0.035, 0.0), 78.0),
    ]));
    let root = commands
        .spawn((
            Menu,
            Node {
                width: percent(100),
                height: percent(100),
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                padding: UiRect::left(px(150)),
                row_gap: px(6),
                ..default()
            },
            shade(if ui.page == Page::Loading { 1.0 } else { 0.82 }),
            GlobalZIndex(10),
        ))
        .id();
    if ui.page == Page::Loading {
        commands.entity(root).insert(BackgroundColor(Color::srgb(0.03, 0.035, 0.035)));
    }
    commands.entity(root).with_children(|p| {
        let head = |p: &mut ChildSpawnerCommands, s: &str| {
            p.spawn((text(&h, 40.0, PAPER, s), Node { margin: UiRect::bottom(px(22)), ..default() }));
        };
        let button = |p: &mut ChildSpawnerCommands, s: &str, act: Act| {
            p.spawn((
                Button,
                Hovered::default(),
                act,
                Node {
                    width: px(330),
                    padding: UiRect::axes(px(20), px(11)),
                    border: UiRect::left(px(4)),
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(Color::NONE),
                BackgroundColor(Color::NONE),
                children![text(&b, 24.0, PAPER, s)],
            ));
        };
        if let Some(s) = &ui.trouble {
            // どんな背景でも読めるよう、暗い地に明るい字で
            p.spawn((
                Node { margin: UiRect::bottom(px(18)), padding: UiRect::axes(px(16), px(12)), border: UiRect::left(px(4)), ..default() },
                BorderColor::all(SHU),
                BackgroundColor(INK),
                children![text(&b, 20.0, PAPER, s.clone())],
            ));
        }
        match ui.page {
            Page::Loading => {
                p.spawn(text(&h, 84.0, PAPER, "里道"));
                p.spawn(text(&b, 22.0, DIM, "山を作っています"));
                nvidia(p, &b);
            }
            Page::Title => {
                p.spawn(text(&h, 128.0, PAPER, "里道"));
                p.spawn((text(&b, 24.0, DIM, "山を貫き、里へ道を通す"), Node { margin: UiRect::bottom(px(46)), ..default() }));
                if slot().exists() {
                    button(p, "つづきから", Act::Continue);
                }
                button(p, "新しく始める", Act::Start);
                button(p, "設定", Act::Go(Page::Settings));
                button(p, "操作のしかた", Act::Go(Page::Help));
                button(p, "この作品について", Act::Go(Page::About));
                button(p, "終わる", Act::Quit);
                nvidia(p, &b);
            }
            Page::Pause => {
                head(p, "一休み");
                button(p, "続ける", Act::Resume);
                button(p, "保存する", Act::Save);
                if slot().exists() {
                    button(p, "前の保存に戻る", Act::Load);
                }
                button(p, "重機を置き場へ戻す", Act::Recall);
                button(p, "設定", Act::Go(Page::Settings));
                button(p, "操作のしかた", Act::Go(Page::Help));
                button(p, "最初からやり直す", Act::Restart);
                button(p, "保存して題字へ", Act::Title);
                button(p, "保存して終わる", Act::Quit);
                let min = mission.ticks / 3600;
                p.spawn((text(&b, 17.0, DIM, format!("この道にかけた時間　{min}分")), Node { margin: UiRect::top(px(26)), ..default() }));
            }
            Page::Settings => {
                head(p, "設定");
                let h2 = |v: f32| format!("{}時{:02}分", v as u32, (v.fract() * 60.0) as u32);
                let rows = [
                    ("音量", format!("{:.0}", set.volume * 100.0), Item::Volume),
                    ("視点の速さ", format!("{:.1}", set.sensitivity), Item::Sensitivity),
                    ("視野の広さ", format!("{:.0}度", set.fov), Item::Fov),
                    ("画質", ["軽い", "標準", "高い"][set.quality as usize].into(), Item::Quality),
                    ("拡大", Way::of(set.way).usable().name().into(), Item::Way),
                    ("DLSSのモデル", crate::upscaler::MODELS[set.model as usize].0.into(), Item::Model),
                    ("描く細かさ", if set.fast { "速さ優先" } else { "画質優先" }.into(), Item::Fast),
                    ("全画面", if set.fullscreen { "入" } else { "切" }.into(), Item::Full),
                    ("操作の案内", if set.hints { "入" } else { "切" }.into(), Item::Hints),
                    (
                        "崩落",
                        match set.collapse {
                            CollapseMode::Sandbox => "なし",
                            CollapseMode::Standard => "標準",
                            CollapseMode::Craftsman => "職人（厳しい）",
                        }
                        .into(),
                        Item::Collapse,
                    ),
                    ("時刻", h2(sky.hour), Item::Hour),
                    ("霧", format!("{:.0}", sky.mist * 100.0), Item::Mist),
                ];
                for (name, value, item) in rows.into_iter().filter(|r| r.2 != Item::Model || Way::of(set.way).usable() == Way::Dlss) {
                    p.spawn(Node { align_items: AlignItems::Center, column_gap: px(8), ..default() }).with_children(|r| {
                        r.spawn((text(&b, 22.0, DIM, name), Node { width: px(210), ..default() }));
                        let small = |r: &mut ChildSpawnerCommands, s: &str, d: i32| {
                            r.spawn((
                                Button,
                                Hovered::default(),
                                Act::Set(item, d),
                                Node {
                                    width: px(46),
                                    height: px(42),
                                    border: UiRect::left(px(4)),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    ..default()
                                },
                                BorderColor::all(Color::NONE),
                                BackgroundColor(Color::NONE),
                                children![text(&h, 26.0, PAPER, s)],
                            ));
                        };
                        small(r, "−", -1);
                        r.spawn((
                            text(&b, 22.0, PAPER, value),
                            Node { width: px(190), ..default() },
                            TextLayout::justify(Justify::Center),
                        ));
                        small(r, "＋", 1);
                    });
                }
                p.spawn(Node { height: px(20), ..default() });
                button(p, "戻る", Act::Back);
            }
            Page::Help => {
                head(p, "操作のしかた");
                for (k, v) in [
                    ("W A S D", "歩く、重機を走らせる"),
                    ("マウス", "見る、工具を向ける"),
                    ("左ボタン", "掘る、刃を下ろす、舗装する、網を垂らす、支柱を打つ"),
                    ("右ボタン", "掘削機は吹き付け、ショベルは土をあける、高所作業車は見ている方へ腕を回す"),
                    ("ホイール", "掘る大きさ、床の勾配、刃の高さ、かごの高さ"),
                    ("Shift / Space", "速く動く。ブルドーザーはホイールで勾配 / 軽トラのブレーキ"),
                    ("E", "重機に乗る、降りる。型枠台車やラインマーカーを押す、放す"),
                    ("B", "ベルトの出口を、盛土と捨て場で切り替える"),
                    ("V", "運転席と外からの視点を切り替える"),
                    ("Tab", "上から見る。W A S D と Space、Ctrl で飛ぶ。旗を真ん中に合わせて左、または 1 〜 3 で、その場所へ移る"),
                    ("上から見て F", "小物を置く。絵から選んで左。線に並べる（C）、道に沿わせる（G）、向きや間隔（Q E）、片づける（X）、取り消す（Z）。右を押したまま見まわす"),
                    ("L", "灯り"),
                    ("R", "ブルドーザーは自動ならしの入と切、高所作業車は金網と吹き付けの切り替え"),
                    ("1 〜 6", "手持ちの道具。削岩機、吹き付け、作業灯、ベルトの出口、現場の小物、照明と支柱（トンネルでは照明、崖ではガードレールの支柱）"),
                    ("G", "掘削機に乗っているとき、トンネルの形の光の線を出す、消す"),
                    ("小物を持っているとき", "左 置く・つかむ　右 やめる　ホイール 種類　R 向き　X 片づける"),
                    ("F5 / H / F10 / F11", "保存 / 案内 / 画面の文字 / 全画面"),
                ] {
                    p.spawn(Node { align_items: AlignItems::Center, ..default() }).with_children(|r| {
                        r.spawn((text(&h, 21.0, PAPER, k), Node { width: px(250), ..default() }));
                        r.spawn(text(&b, 21.0, DIM, v));
                    });
                }
                p.spawn(Node { height: px(20), ..default() });
                button(p, "戻る", Act::Back);
            }
            Page::About => {
                head(p, "この作品について");
                let mut rows = vec![
                    ("ゲームエンジン", "Bevy 0.20（MIT / Apache-2.0）"),
                    ("画面の拡大", "AMD FidelityFX Super Resolution 3.1 の公開ソース（MIT）を Rust へ移した sp-fidelity"),
                    ("岩と地面の素材", "Poly Haven（CC0）"),
                    ("書体", "Zen Kaku Gothic New（SIL Open Font License 1.1）"),
                ];
                if cfg!(feature = "dlss") {
                    rows.insert(2, ("DLSS", "NVIDIA DLSS SDK 310.9.16。© NVIDIA Corporation. All rights reserved."));
                }
                for (k, v) in rows {
                    p.spawn(Node { align_items: AlignItems::Center, ..default() }).with_children(|r| {
                        r.spawn((text(&h, 21.0, PAPER, k), Node { width: px(210), ..default() }));
                        r.spawn(text(&b, 21.0, DIM, v));
                    });
                }
                p.spawn((
                    text(&b, 17.0, DIM, "出てくる重機、看板、会社は、すべて架空のものです。使っている部品の規約は THIRD_PARTY.txt と assets/LICENSES.md にあります。"),
                    Node { margin: UiRect::top(px(24)), ..default() },
                ));
                if cfg!(feature = "dlss") {
                    p.spawn(text(&b, 15.0, DIM, "NVIDIA, the NVIDIA logo and NVIDIA RTX are trademarks and/or registered trademarks of NVIDIA Corporation in the U.S. and other countries."));
                }
                p.spawn(Node { height: px(20), ..default() });
                button(p, "戻る", Act::Back);
            }
            Page::Play => {}
        }
    });
}

/// DLSS を入れた版では、起動の画面と題字に NVIDIA の表記を載せる（NVIDIA RTX SDKs の規約、別紙の7.1）。
fn nvidia(p: &mut ChildSpawnerCommands, font: &Handle<Font>) {
    if cfg!(feature = "dlss") {
        p.spawn((
            Node { position_type: PositionType::Absolute, right: px(48), bottom: px(36), align_items: AlignItems::FlexStart, ..default() },
            // 書体に ™ の字がないので、小さい TM で組む
            children![text(font, 17.0, PAPER, "NVIDIA RTX"), text(font, 9.0, PAPER, "TM"), text(font, 17.0, DIM, "　Powered by NVIDIA DLSS")],
        ));
    }
}

fn looks(mut q: Query<(&Hovered, Has<Pressed>, &mut BackgroundColor, &mut BorderColor), With<Act>>) {
    for (h, p, mut b, mut e) in &mut q {
        let (bg, edge) = if p {
            (SHU.with_alpha(0.55), SHU)
        } else if h.get() {
            (Color::srgba(0.93, 0.915, 0.875, 0.10), SHU)
        } else {
            (Color::NONE, Color::NONE)
        };
        b.set_if_neq(BackgroundColor(bg));
        let want = BorderColor { left: edge, ..BorderColor::all(Color::NONE) };
        e.set_if_neq(want);
    }
}

fn apply_settings(
    set: Res<Settings>,
    mut local: ResMut<Local>,
    mut sound: ResMut<Sound>,
    mut sim: Option<ResMut<Sim>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut last: bevy::prelude::Local<Option<bool>>,
) {
    if let Some(s) = &mut sim
        && s.record.is_none()
        && s.replay.is_none()
        && s.world.cfg.collapse != set.collapse
        && !local.auto
    {
        s.world.cfg.collapse = set.collapse;
    }
    if !set.is_changed() || local.auto {
        return;
    }
    local.sensitivity = set.sensitivity;
    local.fov = set.fov;
    sound.volume = set.volume;
    if *last != Some(set.fullscreen) {
        *last = Some(set.fullscreen);
        for mut w in &mut windows {
            w.mode = if set.fullscreen { WindowMode::BorderlessFullscreen(MonitorSelection::Current) } else { WindowMode::Windowed };
        }
    }
}

/// 題字の後ろで、谷をゆっくり見渡す。
fn title_view(sim: Option<Res<Sim>>, time: Res<Time>, local: Res<Local>, mut cams: Query<&mut Transform, With<MainCamera>>) {
    let Some(sim) = sim.filter(|_| !local.auto) else { return };
    let t = time.elapsed_secs() * 0.012;
    // 田んぼの上から、里と山をながめる。開けた場所なので、木の中に入り込まない
    let eye = Vec3::new(322.0 + t.sin() * 9.0, 0.0, 830.0);
    let eye = eye.with_y(sim.surface(eye.x, eye.z) + 15.0);
    for mut c in &mut cams {
        *c = Transform::from_translation(eye).looking_at(Vec3::new(362.0 + t.sin() * 14.0, eye.y - 5.0, 800.0 + t.cos() * 8.0), Vec3::Y);
    }
}

fn spawn_hud(commands: &mut Commands, f: &Fonts) {
    let (b, h) = (&f.body, &f.bold);
    let panel = |n: Node| (n, BackgroundColor(INK));
    commands
        .spawn((
            Hud,
            Node { width: percent(100), height: percent(100), position_type: PositionType::Absolute, ..default() },
        ))
        .with_children(|p| {
            // 依頼
            p.spawn(panel(Node {
                position_type: PositionType::Absolute,
                left: px(32),
                top: px(30),
                width: px(430),
                padding: UiRect::axes(px(20), px(15)),
                border: UiRect::left(px(4)),
                flex_direction: FlexDirection::Column,
                row_gap: px(3),
                ..default()
            }))
            .insert(BorderColor { left: SHU, ..BorderColor::all(Color::NONE) })
            .with_children(|q| {
                q.spawn((Label::StageNo, text(b, 15.0, DIM, "")));
                q.spawn((Label::StageTitle, text(h, 27.0, PAPER, "")));
                q.spawn((Label::StageDetail, text(b, 17.0, DIM, "")));
                q.spawn((
                    Bar,
                    Node { width: percent(100), height: px(4), margin: UiRect::top(px(9)), ..default() },
                    BackgroundColor(Color::srgba(0.93, 0.915, 0.875, 0.18)),
                    children![(BarFill, Node { width: percent(0), height: percent(100), ..default() }, BackgroundColor(SHU))],
                ));
                // 作業の一覧
                q.spawn((TaskList, Node { flex_direction: FlexDirection::Column, row_gap: px(1), margin: UiRect::top(px(10)), ..default() })).with_children(|r| {
                    for k in 0..MAX_TASKS {
                        r.spawn((Label::Task(k as u8), text(b, 15.0, DIM, "")));
                    }
                });
            });
            // 重機や道具
            p.spawn(panel(Node {
                position_type: PositionType::Absolute,
                left: px(32),
                bottom: px(30),
                min_width: px(250),
                padding: UiRect::axes(px(20), px(13)),
                flex_direction: FlexDirection::Column,
                row_gap: px(2),
                ..default()
            }))
            .insert(MachinePanel)
            .with_children(|q| {
                q.spawn((Label::Name, text(h, 24.0, PAPER, "")));
                q.spawn((Label::Gauge, text(b, 18.0, DIM, "")));
            });
            // 操作の案内
            p.spawn(panel(Node {
                position_type: PositionType::Absolute,
                right: px(32),
                bottom: px(30),
                padding: UiRect::axes(px(18), px(12)),
                ..default()
            }))
            .insert(HintsBox)
            .with_children(|q| {
                q.spawn((Label::Hints, text(b, 17.0, DIM, "")));
            });
            // 真ん中の点
            p.spawn((
                Dot,
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(50),
                    top: percent(50),
                    width: px(5),
                    height: px(5),
                    margin: UiRect { left: px(-2.5), top: px(-2.5), ..default() },
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 0.98, 0.94, 0.75)),
            ));
            let center = |bottom: f32| Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                bottom: percent(bottom),
                justify_content: JustifyContent::Center,
                ..default()
            };
            p.spawn((PromptBox, center(33.0))).with_children(|q| {
                q.spawn(panel(Node { padding: UiRect::axes(px(20), px(9)), ..default() })).with_children(|r| {
                    r.spawn((Label::Prompt, text(b, 21.0, PAPER, "")));
                });
            });
            p.spawn((ToastBox, center(19.0))).with_children(|q| {
                q.spawn(panel(Node { padding: UiRect::axes(px(26), px(12)), ..default() })).with_children(|r| {
                    r.spawn((Label::Toast, text(h, 23.0, PAPER, "")));
                });
            });
            for i in 0..5 {
                p.spawn((
                    PlaceFlag(i),
                    Node { position_type: PositionType::Absolute, width: px(260), padding: UiRect::axes(px(12), px(7)), justify_content: JustifyContent::Center, ..default() },
                    BackgroundColor(INK),
                    Visibility::Hidden,
                ))
                .with_children(|q| {
                    q.spawn((text(h, 17.0, PAPER, ""), TextLayout::justify(Justify::Center)));
                });
            }
            p.spawn((
                Marker,
                Node {
                    position_type: PositionType::Absolute,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    width: px(120),
                    row_gap: px(6),
                    ..default()
                },
            ))
            .with_children(|q| {
                q.spawn((
                    Node { width: px(12), height: px(12), border: UiRect::all(px(2)), ..default() },
                    UiTransform::from_rotation(Rot2::degrees(45.0)),
                    BackgroundColor(SHU),
                    BorderColor::all(PAPER),
                ));
                q.spawn((Label::Distance, text(h, 17.0, PAPER, ""), TextShadow::default()));
            });
        });
}

/// 今、向かうべきところ。
fn target(sim: &Sim, m: &Mission, eye: Vec3, busy: bool) -> Option<(Vec3, &'static str)> {
    let (a, b) = markers(sim, m);
    let f = &m.fin;
    if let Some(t) = m.old.target(m.stage, eye).filter(|_| m.kind == sim_core::worldgen::SiteKind::Old).or_else(|| crate::cliff::target(&m.cliff, f, m.stage, eye)) {
        return Some(t);
    }
    let near = |list: &mut dyn Iterator<Item = Vec3>| list.min_by(|a, b| a.distance_squared(eye).total_cmp(&b.distance_squared(eye)));
    match m.stage {
        Stage::Portal => Some((a + Vec3::Y * 2.5, "坑口")),
        Stage::Through => Some((b + Vec3::Y * 2.5, "向こう側")),
        Stage::Shape => m.gap(Stage::Shape).map(|g| (g + Vec3::Y * 1.0, "ここから先へ進めない")),
        Stage::Pave => m.gap(Stage::Pave).map(|g| (g + Vec3::Y * 1.0, "舗装の先端")),
        Stage::Spray => near(&mut f.coat.spots.iter().copied()).map(|p| (p, "塗り残し")),
        Stage::Form if !busy => crate::finish::at(&f.road, f.form.s - crate::finish::HANDLE).map(|q| (q.p + Vec3::Y * 1.3, "型枠台車")),
        Stage::Lamp => {
            let b = f.blocks();
            let list = f.slots(&b);
            near(&mut list.iter().enumerate().filter(|(i, _)| !f.lamps.contains(&(*i as u32))).filter_map(|(_, s)| f.slot_at(*s)).map(|s| s.0)).map(|p| (p, "照明の印"))
        }
        Stage::Line if !busy => f.marker.map(|p| (p.0 + Vec3::Y * 1.2, "ラインマーカー")),
        Stage::Line => {
            let n = f.ticks();
            let mut list = f.used().iter().copied().flat_map(|l| (0..n).step_by(8).filter(move |i| !f.lines[l].get(*i)).map(move |i| (l, i as f32 * crate::finish::TICK))).filter_map(|(l, s)| crate::finish::at(&f.road, s).map(|q| q.p + q.right() * f.lane(l, s)));
            near(&mut list).filter(|p| p.distance(eye) > 5.0).map(|p| (p + Vec3::Y * 0.3, "まだ線のない所"))
        }
        _ => None,
    }
}

fn marker(
    ui: Res<Ui>,
    sim: Res<Sim>,
    m: Res<Mission>,
    cams: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    (players, local): (Res<Players>, Res<Local>),
    mut marks: Query<(&mut Node, &mut Visibility), With<Marker>>,
    mut labels: Query<(&Label, &mut Text)>,
) {
    let Some((cam, t)) = cams.iter().next() else { return };
    let eye = t.translation();
    // 3D は小さい画像に描いているので、画面の座標へ直す
    let k = match (windows.iter().next(), cam.logical_viewport_size()) {
        (Some(w), Some(v)) if v.x > 0.0 => w.width() / v.x,
        _ => 1.0,
    };
    let busy = players.0.iter().any(|p| p.id == local.id && p.push.is_some());
    let goal = target(&sim, &m, eye, busy).filter(|_| ui.page == Page::Play && !ui.hidden);
    for (mut n, mut v) in &mut marks {
        let at = goal.and_then(|(g, _)| cam.world_to_viewport(t, g).ok()).map(|p| p * k / scale.0);
        match at {
            Some(p) => {
                move_to(&mut n, p - Vec2::new(60.0, 9.0));
                v.set_if_neq(Visibility::Inherited);
            }
            None => {
                v.set_if_neq(Visibility::Hidden);
            }
        }
    }
    if let Some((g, name)) = goal {
        for (l, mut s) in &mut labels {
            if *l == Label::Distance {
                let new = format!("{name} {:.0}m", g.distance(eye));
                if s.0 != new {
                    s.0 = new;
                }
            }
        }
    }
}

/// 同じ所なら触らない。触ると、画面全体の並びを計算し直すことになる
fn move_to(n: &mut Mut<Node>, p: Vec2) {
    let (x, y) = (px(p.x), px(p.y));
    if n.left != x || n.top != y {
        (n.left, n.top) = (x, y);
    }
}

/// 札の真ん中を置いてよい高さの範囲。左側では、上の仕事の表と、下の「上から見る」の枠を避ける。
fn room(x: f32, height: f32) -> std::ops::Range<f32> {
    if x < 600.0 { 400.0..height - 150.0 } else { 60.0..height - 110.0 }
}

/// ほかの札と重ならない高さ。下、上の順に、近いところから探す。
fn apart(p: Vec2, others: impl Iterator<Item = Vec2>, room: std::ops::Range<f32>) -> Vec2 {
    let near: Vec<Vec2> = others.filter(|o| (o.x - p.x).abs() < 268.0).collect();
    (0..40)
        .map(|k| p.y + if k % 2 == 1 { 1.0 } else { -1.0 } * ((k + 1) / 2) as f32 * 16.0)
        .find(|y| (*y == p.y || room.contains(y)) && near.iter().all(|o| (o.y - y).abs() >= 62.0))
        .map_or(p, |y| p.with_y(y))
}

/// 上から見ているときに、道を作る場所の旗を出す。真ん中にいちばん近いものを選べる。
#[allow(clippy::type_complexity)]
fn flags(
    ui: Res<Ui>,
    sim: Res<Sim>,
    m: Res<Mission>,
    mut local: ResMut<Local>,
    cams: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut marks: Query<(&PlaceFlag, &mut Node, &mut Visibility, &mut BackgroundColor, &Children)>,
    mut texts: Query<&mut Text>,
) {
    let Some((cam, t)) = cams.iter().next() else { return };
    let (k, size) = match (windows.iter().next(), cam.logical_viewport_size()) {
        (Some(w), Some(v)) if v.x > 0.0 => (w.width() / v.x, Vec2::new(w.width(), w.height())),
        _ => (1.0, Vec2::ONE),
    };
    // 最初の車を見送るあいだは、旗を出さない
    let on = local.fly.is_some() && !local.build && !(m.stage == Stage::Bus && m.bus > 0.0) && local.blend.is_none() && ui.page == Page::Play && !ui.hidden;
    let mid = size / 2.0 / scale.0;
    let at = |i: usize| {
        let p = &m.jobs[i].cliff.plan;
        let q = p.get(p.len() / 2)?.p;
        let up = sim.surface(q.x, q.z).max(q.y) + 16.0;
        // 画面の外にあるものは、ふちに寄せて出す
        let v = cam.world_to_viewport(t, q.with_y(up)).ok()? * k / scale.0;
        let v = v.clamp(Vec2::new(150.0, 60.0), size / scale.0 - Vec2::new(150.0, 120.0));
        // 左上の仕事の表には重ねない
        let v = if v.y < 470.0 { v.with_x(v.x.max(610.0)) } else { v };
        let free = room(v.x, size.y / scale.0);
        Some(v.with_y(v.y.clamp(free.start, free.end)))
    };
    let pick = (0..m.jobs.len()).filter(|_| on).filter_map(|i| Some((at(i)?.distance(mid), i))).filter(|(d, _)| *d < 190.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|p| p.1);
    if local.pick != pick {
        local.pick = pick;
    }
    // ふちに寄せた札どうしが重ならないよう、番号の順に、近くの空いた高さへずらす
    let mut spots: Vec<Option<Vec2>> = Vec::new();
    for i in 0..m.jobs.len() {
        let p = if on { at(i) } else { None };
        spots.push(p.map(|p| apart(p, spots.iter().flatten().copied(), room(p.x, size.y / scale.0))));
    }
    for (f, mut n, mut v, mut c, kids) in &mut marks {
        let p = spots.get(f.0).copied().flatten();
        v.set_if_neq(if p.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        let Some(p) = p else { continue };
        move_to(&mut n, p - Vec2::new(130.0, 26.0));
        c.set_if_neq(BackgroundColor(if pick == Some(f.0) { SHU } else { INK }));
        let job = &m.jobs[f.0];
        let list = job.list();
        let done = list.iter().filter(|s| job.did(**s)).count();
        let new = format!("{}　{}\n{}", f.0 + 1, sim.feat.places[f.0].name, if done == list.len() { "開通".into() } else if f.0 == m.now { format!("いま　{done} / {} できた", list.len()) } else { format!("{done} / {} できた", list.len()) });
        for k in kids {
            if let Ok(mut s) = texts.get_mut(*k)
                && s.0 != new
            {
                s.0 = new.clone();
            }
        }
    }
}

type Boxes<'w, 's, T, X> = Query<'w, 's, &'static mut Visibility, (With<T>, X)>;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn hud(
    ui: Res<Ui>,
    set: Res<Settings>,
    sim: Res<Sim>,
    m: Res<Mission>,
    machines: Res<Machines>,
    players: Res<Players>,
    local: Res<Local>,
    (placed, yard): (Res<crate::player::Placed>, Option<Res<crate::yard::Yard>>),
    mut labels: Query<(&Label, &mut Text, &mut TextColor, &mut Node), Without<BarFill>>,
    mut fill: Query<&mut Node, With<BarFill>>,
    mut huds: Boxes<Hud, Without<PromptBox>>,
    mut prompts: Boxes<PromptBox, (Without<Hud>, Without<HintsBox>, Without<Dot>)>,
    mut hints: Boxes<HintsBox, (Without<Hud>, Without<PromptBox>, Without<Dot>)>,
    mut dots: Boxes<Dot, (Without<Hud>, Without<PromptBox>, Without<HintsBox>, Without<MachinePanel>)>,
    mut panels: Boxes<MachinePanel, (Without<Hud>, Without<PromptBox>, Without<HintsBox>)>,
) {
    let show = |b: bool| if b { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut huds {
        v.set_if_neq(show(!ui.hidden));
    }
    let Some(p) = players.0.iter().find(|p| p.id == local.id) else { return };
    let on = p.on.and_then(|i| machines.0.get(i).map(|m| (i, m)));
    let jobs = &m;
    let (name, gauge, keys) = match on {
        Some((_, m)) => {
            let slope = |g: f32| format!("{}{:.0}%", if g >= 0.004 { "上り " } else if g <= -0.004 { "下り " } else { "" }, g.abs() * 100.0);
            let gauge = match m.kind {
                Kind::Digger => {
                    let q = sim.world.conveyor.queue as f32 / 1.6e6;
                    let belt = format!("ベルトの出口　{}　{q:.0} m³", crate::player::Placed::NAMES[placed.outlet]);
                    format!("床の勾配　{}\n{belt}", slope(m.grade))
                }
                Kind::Shovel => {
                    let have = sim.world.buckets.get(&(p.on.unwrap_or(0) as u8)).copied().unwrap_or(0);
                    format!("バケット　{:.0}%", have as f32 / BUCKET_CAP as f32 * 100.0)
                }
                Kind::Dozer => format!(
                    "刃の高さ　{:+.2} m\n勾配　{}{}",
                    m.cut_y - m.pose.pos.y,
                    slope(m.grade),
                    if m.auto_level { "　自動" } else { "" }
                ),
                Kind::Paver => format!("勾配　{}\n舗装の幅　{:.1} m", slope(m.grade), crate::machines::PAVE_HALF * 2.0),
                Kind::Lift => format!("道具　{}\n目の高さ　{:.1} m", if m.auto_level { "吹き付け" } else { "金網" }, m.basket(&m.pose, &m.j).y - m.pose.pos.y),
                Kind::Roller => format!("締めた路面　{:.0}%", jobs.cliff.rolled_part(&jobs.fin) * 100.0),
                Kind::Truck => format!("{:.0} km/h", m.speed.abs() * 3.6),
            };
            let keys = match m.kind {
                Kind::Digger => "左 掘る　右 吹き付け　ホイール 勾配　B 出口　G 光の線　L 灯り　V 視点　Tab 上から　E 降りる",
                Kind::Shovel => "左 すくう　右 あける　V 視点　Tab 上から　E 降りる",
                Kind::Dozer => "左 刃を下ろす　ホイール 高さ　Shift+ホイール 勾配　R 自動　E 降りる",
                Kind::Paver => "左を押したまま前へ 舗装　V 視点　E 降りる",
                Kind::Lift => "左 作業　ホイール 高さ　右 見ている方へ回す　R 金網と吹き付け　WASD 走る　E 降りる",
                Kind::Roller => "W S 前と後ろ　A D 曲がる　V 視点　E 降りる",
                Kind::Truck => "W S 走る　A D ハンドル　Shift 速く　Space ブレーキ　L 灯り　V 視点　E 降りる",
            };
            (m.kind.name().to_string(), gauge, keys)
        }
        None => {
            let g = match p.tool {
                Tool::Drill | Tool::Spray => format!("大きさ　{:.1} m", p.radius * 2.0),
                Tool::Lamp => "指したところに置く、片づける".into(),
                Tool::Prop => {
                    let h = &p.hand;
                    let of = |k: Option<u32>| k.and_then(|k| yard.as_ref()?.things.get(&k)).map(|t| t.kind().label);
                    let line = match (of(h.held), of(h.point)) {
                        (Some(n), _) => format!("{n}を運んでいる"),
                        (_, Some(n)) => format!("{n}（置いてある）"),
                        _ => format!("{}　{} / {}", crate::yard::label(h.pick), h.pick + 1, crate::yard::KINDS.len()),
                    };
                    h.snag.map_or(line.clone(), |s| format!("{line}\n{s}"))
                }
                Tool::Fit => {
                    let mut s = Vec::new();
                    if m.kind.bore() {
                        s.push(format!("照明　{} / {}", m.fin.lamps.len(), m.fin.slots(&m.fin.blocks()).len()));
                    }
                    if m.kind.cliff() {
                        s.push(format!("支柱　{} / {}", m.cliff.rails(), m.cliff.slots(&m.fin).len()));
                    }
                    s.join("\n")
                }
                Tool::Outlet => format!("掘った土の落とし先　{}", crate::player::Placed::NAMES[placed.outlet]),
            };
            let k = match p.tool {
                Tool::Drill => "左 掘る　ホイール 大きさ　1〜6 道具　L 灯り　E 乗る　Tab 上から見る　H 案内を消す",
                Tool::Spray => "左 吹き付ける　ホイール 大きさ　1〜6 道具　L 灯り",
                Tool::Lamp => "左 置く　1〜6 道具　L 灯り",
                Tool::Prop if p.hand.held.is_some() => "左 置く　R 向き　X 片づける　右 やめる",
                Tool::Prop if p.hand.point.is_some() => "左 つかむ　X 片づける　ホイール 種類　1〜6 道具",
                Tool::Prop => "左 置く　ホイール 種類　R 向き　1〜6 道具",
                Tool::Fit => if m.kind.cliff() { "左を押したまま、赤い印を指す（照明、支柱）　1〜6 道具　L 灯り" } else { "左を押したまま、天井の赤い印を指す　1〜6 道具　L 灯り" },
                Tool::Outlet => "左 出口を決める　B 盛土と捨て場の切り替え　1〜6 道具　L 灯り",
            };
            (p.tool.name().to_string(), g, k)
        }
    };
    // 手で押すもの
    let f = &m.fin;
    let (name, gauge, keys) = match p.push {
        Some(Cart::Form) => {
            let n = format!("{} / {} 区間", f.blocks, f.blocks().len());
            let (s, k) = match f.form.phase {
                Phase::Roll if f.blocks >= f.blocks().len() => ("この先は、舗装してから".into(), "S 下がる　E 放す"),
                Phase::Roll => ("奥へ押す".into(), "W 押す　Shift 速く　E 放す"),
                Phase::Set => ("型枠を張り出している".into(), "E 放す"),
                Phase::Pour => (format!("流し込み　{:.0}%", f.form.t * 100.0), "左を押し続けて、天井まで流し込む"),
                Phase::Cure => ("固まるのを待つ".into(), "E 放す"),
                Phase::Ready => ("固まった".into(), "左 型枠を外す"),
            };
            ("型枠台車".to_string(), format!("{s}\n{n}"), k)
        }
        Some(Cart::Marker) => (
            "ラインマーカー".to_string(),
            format!("{}\n引いた線　{:.0}%", f.painting.map_or("目安の赤い線に寄せる", |p| ["左の線", "真ん中の線", "右の線"][p.0]), f.painted() * 100.0),
            "W 押す　左を押したまま 線を引く　Shift 速く　E 放す",
        ),
        None => (name, gauge, keys),
    };
    let fly = local.fly.is_some();
    let (name, gauge, keys) = if fly {
        ("上から見る".into(), "旗を真ん中に合わせて選ぶと、その場所へ移る".into(), "左 真ん中の旗へ移る　1〜5 場所　W A S D 移動　Space 上　Ctrl 下　ホイール 近づく　F 小物を置く　Tab 戻る")
    } else {
        (name, gauge, keys)
    };
    let prompt = match (p.near.filter(|_| !fly), on) {
        (Some(i), None) => format!("E　{}に乗る", machines.0[i].kind.name()),
        (None, None) if !fly && p.near_cart.is_some() => match p.near_cart {
            Some(Cart::Form) => "E　型枠台車を押す".into(),
            _ => "E　ラインマーカーを押す".into(),
        },
        _ if fly => local.pick.map_or(String::new(), |k| format!("左クリック　{}へ移る", sim.feat.places[k].name)),
        (None, on) if m.kind.cliff() => crate::cliff::hint(&m.cliff, p, on.is_some_and(|(_, m)| m.kind == Kind::Lift && !m.auto_level)).unwrap_or("").into(),
        _ => String::new(),
    };
    for mut v in &mut prompts {
        v.set_if_neq(show(!prompt.is_empty()));
    }
    // 小物を上から置くあいだは、下に絵の一覧が出る
    for mut v in &mut panels {
        v.set_if_neq(show(!local.build));
    }
    for mut v in &mut hints {
        v.set_if_neq(show(set.hints && !local.build));
    }
    for mut v in &mut dots {
        v.set_if_neq(show(!local.build && (fly || on.is_none() || on.is_some_and(|(_, m)| matches!(m.kind, Kind::Digger | Kind::Shovel | Kind::Lift)))));
    }
    // 進み具合
    let (a, b) = markers(&sim, &m);
    let part = match m.stage {
        Stage::Portal => 0.0,
        Stage::Through if m.kind != sim_core::worldgen::SiteKind::Old => {
            let digger = machines.0.iter().find(|m| m.kind == Kind::Digger);
            digger.map_or(0.0, |d| {
                let tip = d.pose.pos + d.forward() * 5.0;
                ((tip - a).dot(b - a) / (b - a).length_squared().max(1.0)).clamp(0.0, 1.0)
            })
        }
        Stage::Done => 1.0,
        s => m.part(s),
    };
    for mut n in &mut fill {
        let w = percent(part * 100.0);
        if n.width != w {
            n.width = w;
        }
    }
    let list = m.list();
    for (l, mut t, mut c, mut n) in &mut labels {
        let new = match l {
            Label::StageNo => format!("{}　{} / {} できた", sim.feat.places[m.now].name, list.iter().filter(|s| m.did(**s)).count(), list.len()),
            Label::StageTitle => m.stage.title(m.kind).into(),
            Label::StageDetail => m.stage.detail(m.kind).into(),
            Label::Task(k) => {
                let row = list.get(*k as usize).filter(|_| set.hints);
                let want = if row.is_some() { Display::Flex } else { Display::None };
                if n.display != want {
                    n.display = want;
                }
                let Some(s) = row.copied() else { continue };
                let (mark, tail, tint) = if m.did(s) {
                    ("済", String::new(), Color::srgba(0.93, 0.915, 0.875, 0.42))
                } else if let Some(why) = m.needs(s) {
                    ("－", format!("　{why}"), Color::srgba(0.93, 0.915, 0.875, 0.3))
                } else {
                    let p = m.part(s);
                    ("・", if p > 0.0 { format!("　{:.0}%", p * 100.0) } else { String::new() }, if s == m.stage { SHU } else { PAPER })
                };
                if c.0 != tint {
                    c.0 = tint;
                }
                format!("{mark}　{}{tail}", s.short(m.kind))
            }
            Label::Hints => keys.into(),
            Label::Name => name.clone(),
            Label::Gauge => gauge.clone(),
            Label::Prompt => prompt.clone(),
            Label::Toast | Label::Distance => continue,
        };
        if t.0 != new {
            t.0 = new;
        }
    }
}

fn toast(
    time: Res<Time<Real>>,
    mut notes: MessageReader<Notice>,
    mut labels: Query<(&Label, &mut Text)>,
    mut boxes: Query<&mut Visibility, With<ToastBox>>,
    mut now: bevy::prelude::Local<(String, f32)>,
) {
    for Notice(s) in notes.read() {
        *now = (s.clone(), 3.2);
    }
    now.1 -= time.delta_secs();
    for mut v in &mut boxes {
        v.set_if_neq(if now.1 > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (l, mut t) in &mut labels {
        if *l == Label::Toast && t.0 != now.0 {
            t.0 = now.0.clone();
        }
    }
}

/// 起動したときの最初の画面を決める。
pub fn first_page(args: &Args) -> Page {
    if args.play || args.load { Page::Play } else { Page::Title }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 初めて遊ぶ人は、使える中でいちばんきれいな拡大になる。すでにある設定は変えない
    #[test]
    fn first_run_picks_the_best_upscaler() {
        assert!(Way::of(Settings::default().tidy().way) == Way::Dlss);
        // テストでは DLSS を開かないので、FSR に替わる
        assert!(Way::of(Settings::default().way).usable() == Way::Fsr);
        for k in 0..3 {
            let s: Settings = ron::from_str(&format!("(quality:2,way:{k})")).unwrap();
            assert_eq!((s.tidy().way, k), (k, k));
        }
        let old: Settings = ron::from_str("(quality:2)").unwrap();
        assert!(Way::of(old.way) == Way::Plain);
    }

    #[test]
    fn labels_do_not_overlap() {
        for start in [60.0, 300.0, 610.0] {
            let mut done: Vec<Vec2> = vec![];
            for _ in 0..3 {
                let p = apart(Vec2::new(150.0, start), done.iter().copied(), 60.0..611.0);
                assert!((60.0..=611.0).contains(&p.y) && done.iter().all(|o| (o.y - p.y).abs() >= 62.0), "{p} {done:?}");
                done.push(p);
            }
        }
    }

    #[test]
    fn labels_avoid_the_panels() {
        // 左の表は高さ 356 まで、左下の枠は下から 108 の高さから始まる。札の高さは 52
        for start in [420.0, 700.0, 930.0] {
            let mut done: Vec<Vec2> = vec![];
            for _ in 0..3 {
                let p = apart(Vec2::new(150.0, start), done.iter().copied(), room(150.0, 1080.0));
                assert!(p.y - 26.0 > 356.0 && p.y + 26.0 < 1080.0 - 108.0, "{p}");
                done.push(p);
            }
        }
    }
}
