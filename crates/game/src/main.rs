//! 里道 -SATOMICHI- 日本の山にトンネルと道を通すゲーム。

mod audio;
mod bot;
mod cavelight;
mod demo;
mod foliage;
mod fx;
mod ground;
mod machines;
mod mesher;
mod mission;
mod player;
mod props;
mod save;
mod shots;
mod sim;
mod site;
mod sky;
mod textures;
mod ui;
mod voxels;
mod water;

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
            "--record" => a.record = value(i),
            _ => {}
        }
    }
    a
}

fn main() {
    let args = parse();
    let auto = args.shots.is_some() || args.bot.is_some();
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
    ));
    if let Some(only) = &args.shots {
        app.add_plugins(shots::ShotsPlugin(only.clone()));
    }
    if args.bot.is_some() {
        save::FOR_BOT.store(true, std::sync::atomic::Ordering::Relaxed);
        app.add_plugins(bot::BotPlugin);
    }
    app.insert_resource(args)
        .add_systems(Startup, begin)
        .add_systems(Update, ready.run_if(resource_exists::<Making>));
    app.run();
}

/// 山と素材を、画面を止めずに別のスレッドで用意する。
#[derive(Resource)]
struct Making(Task<(sim::Sim, [Vec<u8>; 2])>);

fn begin(mut commands: Commands, args: Res<Args>) {
    commands.spawn((
        sky::camera_bundle(),
        Transform::from_xyz(150.0, 80.0, 220.0).looking_at(Vec3::new(240.0, 60.0, 255.0), Vec3::Y),
    ));
    let a = args.clone();
    commands.insert_resource(Making(AsyncComputeTaskPool::get().spawn(async move {
        let t = std::time::Instant::now();
        let (world, feat) = worldgen::generate(Config::default());
        info!("地形 {:.1}秒", t.elapsed().as_secs_f32());
        let s = if a.shots.is_some() {
            demo::finished(world, feat, a.fresh)
        } else {
            let first = world.save();
            let mut s = sim::Sim::new(world, feat);
            s.fresh = Some(first);
            s
        };
        info!("準備 {:.1}秒 {}刻み", t.elapsed().as_secs_f32(), s.world.tick);
        (s, textures::load_or_bake())
    })));
}

fn ready(
    mut commands: Commands,
    args: Res<Args>,
    mut making: ResMut<Making>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<ground::GroundMat>>,
    mut ui: ResMut<ui::Ui>,
) {
    let Some((s, tex)) = block_on(poll_once(&mut making.0)) else { return };
    commands.remove_resource::<Making>();
    ground::setup(&mut commands, &s, tex, &mut images, &mut meshes, &mut mats);
    let (at, yaw) = save::spawn_point(&s);
    let mut players = vec![player::Player::new(0, at, yaw)];
    let mut fleet = machines::park(&s);
    let mut placed = Some(player::Placed::new(&s));
    if args.shots.is_some() {
        commands.insert_resource(demo::stage(&s, &mut fleet));
        commands.insert_resource(demo::belt(&s));
        commands.insert_resource(player::Local { auto: true, id: 99, ..default() });
        players = vec![demo::operator(&fleet)];
        ui.page = ui::Page::Play;
        ui.hidden = true;
        placed = None;
    } else if args.bot.is_some() {
        commands.insert_resource(player::Local { auto: true, id: 0, captured: true, ..default() });
        ui.page = ui::Page::Play;
    } else {
        ui.page = ui::first_page(&args);
    }
    if let Some(p) = placed {
        commands.insert_resource(p);
    }
    commands.insert_resource(player::Players(players));
    commands.insert_resource(fleet);
    commands.insert_resource(s);
}
