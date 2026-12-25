//! 里道 -SATOMICHI- 日本の山にトンネルと道を通すゲーム。

mod audio;
mod bank;
mod bench;
mod bot;
mod canal;
mod cavelight;
mod cliff;
mod demo;
mod finish;
mod foliage;
mod fx;
mod ground;
mod lod;
mod old;
mod photo;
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
mod upscaler;
#[cfg(feature = "dlss")]
mod dlss;
mod voxels;
mod warm;
mod trouble;
mod rig;
mod stones;
mod water;
mod works;
mod yard;
mod build;

use bevy::{prelude::*, window::PresentMode};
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
    /// 拡大のしかた（upscaler::Way の番号）。設定より優先する
    pub way: Option<u8>,
    /// DLSS のモデル（`upscaler::MODELS` の番号）と、速さ優先か。設定より優先する
    pub model: Option<u8>,
    pub fast: Option<bool>,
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
            "--way" => a.way = value(i).and_then(|s| s.parse().ok()),
            "--model" => a.model = value(i).and_then(|s| s.parse().ok()),
            "--fast" => a.fast = Some(true),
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
    warm::START.get_or_init(std::time::Instant::now);
    let args = parse();
    let auto = args.auto();
    trouble::watch(!auto);
    if textures::find_assets().is_none() {
        trouble::tell("assets フォルダが見つかりません。\n\ngame.exe だけでは動きません。もらったフォルダを丸ごと置いて、その中の game.exe を開いてください。", !auto);
        std::process::exit(1);
    }
    // 描画の準備に1秒ほどかかるので、その間に山と素材を用意しておく
    let making = Making(Some(std::thread::spawn({
        let a = args.clone();
        move || make(&a)
    })));
    let mut app = App::new();
    #[cfg(feature = "dlss")]
    app.add_plugins(dlss::InitPlugin);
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
        (water::WaterPlugin, canal::CanalPlugin, stones::StonesPlugin, bank::BankPlugin, rig::RigPlugin),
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
    .add_plugins((warm::WarmPlugin, works::WorksPlugin, cliff::CliffPlugin, old::OldPlugin, photo::PhotoPlugin, yard::YardPlugin, build::BuildPlugin, tracks::TracksPlugin));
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
        .insert_resource(making)
        .add_systems(Startup, begin)
        .add_systems(Update, (ready.run_if(resource_exists::<Making>), open_save.run_if(resource_added::<sim::Sim>)).chain());
    app.run();
}

/// 別のスレッドで用意している、山と素材。
#[derive(Resource)]
struct Making(Option<std::thread::JoinHandle<Made>>);
struct Made {
    sim: sim::Sim,
    look: ground::Prepared,
    ground: [Vec<u8>; 2],
    leaf: [Vec<u8>; 2],
    scan: [Vec<u8>; 2],
    atlases: Vec<Option<Image>>,
    /// かかった時間の記録
    note: String,
}

fn make(a: &Args) -> Made {
    let t = std::time::Instant::now();
    std::thread::scope(|s| {
        let ground = s.spawn(textures::load_or_bake);
        let leaf = s.spawn(textures::load_foliage);
        let scan = s.spawn(textures::load_scans);
        let atlases = s.spawn(props::read_atlases);
        let (world, feat, how) = land();
        let mut note = format!("{how} {:.2}秒", t.elapsed().as_secs_f32());
        let sim = if a.staged() && a.world.is_none() {
            demo::finished(world, feat, a.fresh)
        } else {
            let first = world.save();
            let mut s = sim::Sim::new(world, feat);
            s.fresh = Some(first);
            // 最初の1刻みから残す。後から始めると、置いた直後のベルトの出口などの命令が抜けて、再生が食い違う
            if a.record.is_some() {
                s.record = Some(sim::Replay { config: s.world.cfg, ..default() });
            }
            s
        };
        let look = ground::Prepared::new(&sim);
        note += &format!("、準備 {:.2}秒 {}刻み", t.elapsed().as_secs_f32(), sim.world.tick);
        let done = |h: std::thread::ScopedJoinHandle<[Vec<u8>; 2]>| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
        let (ground, leaf, scan) = (done(ground), done(leaf), done(scan));
        let atlases = atlases.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
        note += &format!("、素材 {:.2}秒", t.elapsed().as_secs_f32());
        Made { sim, look, ground, leaf, scan, atlases, note }
    })
}

/// 工事を始める前の世界。作るのに数秒かかるので、初回にとっておき、次からはそれを読む。
fn land() -> (sim_core::World, worldgen::Features, &'static str) {
    let path = textures::asset_dir().join("baked/world.bin");
    let (world, feat, fresh) = worldgen::recall(Config::default(), std::fs::read(&path).ok());
    let how = if fresh.is_some() { "地形を作った" } else { "地形を読んだ" };
    if let Some(b) = fresh {
        std::thread::spawn(move || {
            // 書いている途中で止まっても壊れたものが残らないよう、別の名前で書いてから置き換える
            let tmp = path.with_extension(format!("tmp{}", std::process::id()));
            let r = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&tmp, b)).and_then(|_| std::fs::rename(&tmp, &path));
            if let Err(e) = r {
                warn!("地形をとっておけません：{e}");
                let _ = std::fs::remove_file(&tmp);
            }
        });
    }
    (world, feat, how)
}

fn begin(mut commands: Commands) {
    commands.spawn((
        sky::camera_bundle(),
        Transform::from_xyz(150.0, 80.0, 732.0).looking_at(Vec3::new(240.0, 60.0, 767.0), Vec3::Y),
    ));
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
    let Some(h) = making.0.take_if(|h| h.is_finished()) else { return };
    let Made { sim: s, look, ground: tex, leaf, scan, atlases, note } = h.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
    info!("{note}");
    commands.remove_resource::<Making>();
    commands.insert_resource(foliage::LeafTextures(leaf));
    commands.insert_resource(bank::ScanTextures(scan));
    commands.insert_resource(props::Atlases(atlases));
    ground::setup(&mut commands, &s, look, tex, &mut images, &mut meshes, &mut mats);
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
