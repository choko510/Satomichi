//! 里道 -SATOMICHI- 日本の山にトンネルと道を通すゲーム。
#![cfg_attr(not(debug_assertions), windows_subsystem = "console")]

mod demo;
mod ground;
mod mesher;
mod shots;
mod sim;
mod sky;
mod textures;
mod voxels;

use bevy::{prelude::*, window::PresentMode};
use sim_core::{Config, worldgen};

#[derive(Resource, Clone, Default)]
pub struct Args {
    pub shots: Option<Option<String>>,
}

fn parse() -> Args {
    let mut a = Args::default();
    let v: Vec<String> = std::env::args().skip(1).collect();
    let value = |i: usize| v.get(i + 1).filter(|s| !s.starts_with("--")).cloned();
    for (i, s) in v.iter().enumerate() {
        if s == "--shots" {
            a.shots = Some(value(i));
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
    app.add_plugins((ground::GroundPlugin, voxels::VoxelPlugin, sky::SkyPlugin));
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
    let mut s = sim::Sim::new(world, feat);
    info!("地形 {:.1}秒", t.elapsed().as_secs_f32());
    if args.shots.is_some() {
        demo::dig_tunnel(&mut s, 0.72, true);
        demo::settle(&mut s, 1200);
        let c = sim::feature_point(s.feat.start) + Vec3::X * 10.0;
        let line: Vec<_> = (-12..13)
            .map(|k| {
                format!(
                    "{:.2}/{:.2}",
                    s.surface(c.x + k as f32, c.z),
                    s.world.terrain.soil[s.world.terrain.idx(((c.x + k as f32) * 4.0) as i32, (c.z * 4.0) as i32)]
                        as f32
                        / 1e5
                )
            })
            .collect();
        info!("山の断面 {} active {} queue {}", line.join(" "), s.world.terrain.active_count(), s.world.conveyor.queue);
        info!("見本の工事 {:.1}秒 {}刻み", t.elapsed().as_secs_f32(), s.world.tick);
    }
    ground::setup(&mut commands, &s, textures::load_or_bake(), &mut images, &mut meshes, &mut mats);
    commands.spawn((
        sky::camera_bundle(),
        Transform::from_xyz(150.0, 80.0, 220.0).looking_at(Vec3::new(240.0, 60.0, 255.0), Vec3::Y),
    ));
    commands.insert_resource(s);
}
