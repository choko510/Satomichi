//! 里道 -SATOMICHI- 日本の山にトンネルと道を通すゲーム。
#![cfg_attr(not(debug_assertions), windows_subsystem = "console")]

mod cavelight;
mod demo;
mod foliage;
mod fx;
mod ground;
mod machines;
mod mesher;
mod player;
mod props;
mod shots;
mod sim;
mod site;
mod sky;
mod textures;
mod voxels;
mod water;

use bevy::{prelude::*, window::PresentMode};
use sim_core::{Config, worldgen};

#[derive(Resource, Clone, Default)]
pub struct Args {
    pub shots: Option<Option<String>>,
    pub fresh: bool,
}

fn parse() -> Args {
    let mut a = Args::default();
    let v: Vec<String> = std::env::args().skip(1).collect();
    let value = |i: usize| v.get(i + 1).filter(|s| !s.starts_with("--")).cloned();
    for (i, s) in v.iter().enumerate() {
        match s.as_str() {
            "--shots" => a.shots = Some(value(i)),
            "--fresh" => a.fresh = true,
            _ => {}
        }
    }
    a
}

fn main() {
    let args = parse();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin { file_path: textures::asset_dir().to_string_lossy().into_owned(), ..default() })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "里道 SATOMICHI".into(),
                    resolution: bevy::window::WindowResolution::new(2560, 1440).with_scale_factor_override(1.0),
                    present_mode: if args.shots.is_some() { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync },
                    ..default()
                }),
                ..default()
            }),
    );
    app.add_plugins((ground::GroundPlugin, voxels::VoxelPlugin, sky::SkyPlugin, foliage::FoliagePlugin, cavelight::CaveLightPlugin, water::WaterPlugin, props::PropsPlugin, machines::MachinesPlugin, player::PlayerPlugin, site::SitePlugin, fx::FxPlugin));
    if let Some(only) = &args.shots {
        app.add_plugins(shots::ShotsPlugin(only.clone()));
    }
    app.insert_resource(args).add_systems(Startup, load);
    app.run();
}

fn load(
    mut commands: Commands,
    args: Res<Args>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<ground::GroundMat>>,
) {
    let t = std::time::Instant::now();
    let (world, feat) = worldgen::generate(Config::default());
    info!("地形 {:.1}秒", t.elapsed().as_secs_f32());
    let s = if args.shots.is_some() { demo::finished(world, feat, args.fresh) } else { sim::Sim::new(world, feat) };
    info!("準備 {:.1}秒 {}刻み", t.elapsed().as_secs_f32(), s.world.tick);
    ground::setup(&mut commands, &s, textures::load_or_bake(), &mut images, &mut meshes, &mut mats);
    commands.spawn((
        sky::camera_bundle(),
        Transform::from_xyz(150.0, 80.0, 220.0).looking_at(Vec3::new(240.0, 60.0, 255.0), Vec3::Y),
    ));
    let at = sim::feature_point(s.feat.yard) + Vec3::new(-13.0, 0.0, 4.0);
    let at = at.with_y(s.surface(at.x, at.z));
    commands.insert_resource(player::Players(vec![player::Player::new(0, at, -std::f32::consts::FRAC_PI_2)]));
    let mut fleet = machines::park(&s);
    if args.shots.is_some() {
        let placed = demo::stage(&s, &mut fleet);
        commands.insert_resource(placed);
        commands.insert_resource(demo::belt(&s));
        commands.insert_resource(player::Local { auto: true, id: 99, ..default() });
        commands.insert_resource(player::Players(vec![demo::operator(&fleet)]));
    }
    commands.insert_resource(fleet);
    commands.insert_resource(s);
}
