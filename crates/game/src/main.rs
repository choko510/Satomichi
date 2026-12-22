//! 里道 -SATOMICHI- 日本の山にトンネルと道を通すゲーム。

mod audio;
mod bench;
mod bot;
mod cavelight;
mod cliff;
mod demo;
mod finish;
mod foliage;
mod fx;
mod ground;
mod machines;
mod mesher;
mod mission;
mod player;
mod props;
mod replay;
mod save;
mod screen;
mod shots;
mod sim;
mod site;
mod sky;
mod textures;
mod tracks;
#[cfg(test)]
mod tests;
mod ui;
mod voxels;
mod warm;
mod water;
mod works;
mod yard;

use bevy::{
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
    window::PresentMode,
};
use sim_core::{Config, worldgen};

#[derive(Resource, Clone, Default)]
pub struct Args {
    /// 決まった視点を撮影する
    pub shots: Option<Option<String>>,
    /// 見本の工事を作り直す
    pub fresh: bool,
    /// 題字を飛ばして始める
    pub play: bool,
    /// 保存したところから始める
    pub load: bool,
    /// 自動で遊ぶ（確かめ、計測、記録の見本）。どこまで遊ぶか
    pub bot: Option<String>,
    /// 自動で遊ぶときの、時間の進む速さ
    pub speed: f32,
    /// 終わったら命令の記録を書き出す
    pub record: Option<String>,
    /// 記録を再生する
    pub replay: Option<String>,
    /// 処理時間を測る。視点の名前で絞れる
    pub bench: Option<Option<String>>,
    /// 画質（0〜2）。設定より優先する
    pub quality: Option<u8>,
    /// 撮影や計測で、この保存ファイルの世界を使う
    world: Option<String>,
}
impl Args {
    /// 人が遊ばない起動か
    fn auto(&self) -> bool {
        self.staged() || self.bot.is_some() || self.replay.is_some()
    }
    /// 撮影と計測で使う、見本の工事現場
    fn staged(&self) -> bool {
        self.shots.is_some() || self.bench.is_some()
    }
}

fn parse() -> Args {
    let mut a = Args::default();
    let v: Vec<String> = std::env::args().skip(1).collect();
    let value = |i: usize| v.get(i + 1).filter(|s| !s.starts_with("--")).cloned();
    for (i, s) in v.iter().enumerate() {
        match s.as_str() {
            "--shots" => a.shots = Some(value(i)),
            "--fresh" => a.fresh = true,
            "--play" => a.play = true,
            "--load" => a.load = true,
            "--bot" => a.bot = Some(value(i).unwrap_or_else(|| "all".into())),
            "--speed" => a.speed = value(i).and_then(|s| s.parse().ok()).unwrap_or(1.0),
            "--quality" => a.quality = value(i).and_then(|s| s.parse().ok()),
            "--record" => a.record = value(i),
            "--world" => a.world = value(i),
            "--replay" => a.replay = value(i),
            "--bench" => a.bench = Some(value(i)),
            _ => {}
        }
    }
    a
}

fn main() {
    let args = parse();
    let auto = args.auto();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin { file_path: textures::asset_dir().to_string_lossy().into_owned(), ..default() })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "里道 SATOMICHI".into(),
                    resolution: if auto {
                        bevy::window::WindowResolution::new(2560, 1440).with_scale_factor_override(1.0)
                    } else {
                        bevy::window::WindowResolution::new(1600, 900)
                    },
                    present_mode: if auto { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync },
                    ..default()
                }),
                ..default()
            }),
    );
    if auto {
        // 標準では、窓が裏に回ると1秒60回に抑えられ、計測がいつも 16.7ms になってしまう
        app.insert_resource(bevy::winit::WinitSettings::continuous());
    }
    app.add_plugins((
        ground::GroundPlugin,
        voxels::VoxelPlugin,
        sky::SkyPlugin,
        foliage::FoliagePlugin,
        cavelight::CaveLightPlugin,
        water::WaterPlugin,
        props::PropsPlugin,
        machines::MachinesPlugin,
        player::PlayerPlugin,
        site::SitePlugin,
        fx::FxPlugin,
        mission::MissionPlugin,
        audio::SoundPlugin,
        ui::UiPlugin,
        screen::ScreenPlugin,
    ))
    .add_plugins((warm::WarmPlugin, works::WorksPlugin, cliff::CliffPlugin, yard::YardPlugin, tracks::TracksPlugin));
    if let Some(only) = &args.shots {
        app.add_plugins(shots::ShotsPlugin(only.clone()));
    }
    if args.bot.is_some() {
        save::FOR_BOT.store(true, std::sync::atomic::Ordering::Relaxed);
        app.add_plugins(bot::BotPlugin);
    }
    if let Some(only) = &args.bench {
        app.add_plugins(bench::BenchPlugin(only.clone()));
    }
    if args.replay.is_some() {
        app.add_plugins(replay::ReplayPlugin);
    }
    app.insert_resource(args)
        .add_systems(Startup, begin)
        .add_systems(Update, (ready.run_if(resource_exists::<Making>), open_save.run_if(resource_added::<sim::Sim>)).chain());
    app.run();
}

/// 山と素材を、画面を止めずに別のスレッドで用意する。
#[derive(Resource)]
#[allow(clippy::type_complexity)]
struct Making(Task<(sim::Sim, [Vec<u8>; 2], [Vec<u8>; 2])>);

fn begin(mut commands: Commands, args: Res<Args>) {
    commands.spawn((
        sky::camera_bundle(),
        Transform::from_xyz(150.0, 80.0, 732.0).looking_at(Vec3::new(240.0, 60.0, 767.0), Vec3::Y),
    ));
    let a = args.clone();
    commands.insert_resource(Making(AsyncComputeTaskPool::get().spawn(async move {
        let t = std::time::Instant::now();
        let (world, feat) = worldgen::generate(Config::default());
        info!("地形 {:.1}秒", t.elapsed().as_secs_f32());
        let s = if a.staged() && a.world.is_none() {
            demo::finished(world, feat, a.fresh)
        } else {
            let first = world.save();
            let mut s = sim::Sim::new(world, feat);
            s.fresh = Some(first);
            s
        };
        info!("準備 {:.1}秒 {}刻み", t.elapsed().as_secs_f32(), s.world.tick);
        (s, textures::load_or_bake(), textures::load_foliage())
    })));
}

/// `--load`：前の保存から始める。
fn open_save(args: Res<Args>, mut all: save::Everything, mut say: MessageWriter<player::Notice>) {
    let r = match &args.world {
        Some(p) => all.load_from(std::path::Path::new(p)),
        None if args.load => all.load(),
        None => Ok(()),
    };
    if let Err(e) = r {
        warn!("読み込めません：{e}");
        say.write(player::Notice(format!("読み込めません：{e}")));
    }
}

fn ready(
    mut commands: Commands,
    args: Res<Args>,
    mut making: ResMut<Making>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<ground::GroundMat>>,
    mut ui: ResMut<ui::Ui>,
    mut local: ResMut<player::Local>,
    mut warm: ResMut<warm::Warm>,
) {
    let Some((s, tex, leaf)) = block_on(poll_once(&mut making.0)) else { return };
    commands.remove_resource::<Making>();
    commands.insert_resource(foliage::LeafTextures(leaf));
    ground::setup(&mut commands, &s, tex, &mut images, &mut meshes, &mut mats);
    let (at, yaw) = save::spawn_point(&s, 0);
    let mut players = vec![player::Player::new(0, at, yaw)];
    let mut fleet = machines::park(&s, 0);
    commands.insert_resource(mission::Mission::new(&s));
    commands.insert_resource(yard::Yard::new(&s));
    let mut placed = Some(player::Placed::new(&s, 0));
    if args.staged() && args.world.is_some() {
        // 保存した世界をそのまま眺める
        *local = player::Local { auto: true, id: 99, ..default() };
        ui.page = ui::Page::Play;
        ui.hidden = true;
    } else if args.staged() {
        commands.insert_resource(demo::stage(&s, &mut fleet));
        commands.insert_resource(demo::belt(&s));
        *local = player::Local { auto: true, id: 99, ..default() };
        players = vec![demo::operator(&fleet)];
        ui.page = ui::Page::Play;
        ui.hidden = true;
        placed = None;
    } else if args.replay.is_some() {
        *local = player::Local { auto: true, id: 99, ..default() };
        ui.page = ui::Page::Play;
        placed = None;
    } else if args.bot.is_some() {
        *local = player::Local { auto: true, id: 0, captured: true, ..default() };
        ui.page = ui::Page::Play;
    } else {
        warm.next = Some(ui::first_page(&args));
    }
    if let Some(p) = placed {
        commands.insert_resource(p);
    }
    commands.insert_resource(player::Players(players));
    commands.insert_resource(fleet);
    commands.insert_resource(s);
}
