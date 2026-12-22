//! 川と田の水面。深さは地形の高さから画素ごとに求めるので、土を落とせば岸の形も変わる。

use crate::ground::GroundMaterials;
use crate::sim::Sim;
use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::*,
    shader::ShaderRef,
};
use sim_core::{METER, METER_G};

type WaterMat = ExtendedMaterial<StandardMaterial, WaterExt>;

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct WaterExt {
    #[texture(101, sample_type = "float", filterable = false)]
    heights: Handle<Image>,
}
impl MaterialExtension for WaterExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }
}

pub struct WaterPlugin;
impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<WaterMat>::default())
            .add_systems(Update, setup.run_if(resource_added::<GroundMaterials>));
    }
}

fn setup(
    mut commands: Commands,
    sim: Res<Sim>,
    g: Res<GroundMaterials>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<WaterMat>>,
) {
    let mat = mats.add(WaterMat {
        base: StandardMaterial {
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.06,
            reflectance: 0.35,
            ..default()
        },
        extension: WaterExt { heights: g.heights.clone() },
    });
    let m = |v: i64| v as f32 / METER_G as f32;
    let (mut pos, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    // UV：x = 流れに沿った距離、y = 流れの速さ（田は 0）。頂点色に流れの向きを入れる
    let mut flow = Vec::new();
    let r = &sim.feat.river;
    let p: Vec<Vec3> = r.iter().map(|q| Vec3::new(m(q[0]), q[2] as f32 / METER as f32, m(q[1]))).collect();
    let w = m(sim.feat.river_half) + 5.0;
    let mut s = 0.0;
    for k in 0..p.len() {
        let d = (p[(k + 1).min(p.len() - 1)] - p[k.saturating_sub(1)]).with_y(0.0).normalize_or_zero();
        let side = Vec3::new(-d.z, 0.0, d.x) * w;
        if k > 0 {
            s += p[k].distance(p[k - 1]);
        }
        for q in [p[k] - side, p[k] + side] {
            pos.push(q.to_array());
            uv.push([s, 1.0]);
            flow.push([d.x * 0.5 + 0.5, d.z * 0.5 + 0.5, 0.0, 1.0]);
        }
        if k > 0 {
            let i = (k as u32) * 2;
            idx.extend([i - 2, i - 1, i, i - 1, i + 1, i]);
        }
    }
    for q in &sim.feat.paddies {
        let i = pos.len() as u32;
        let (x, z, y) = (m(q.at[0]), m(q.at[1]), q.level as f32 / METER as f32 - 0.06);
        for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            pos.push([x + a * m(q.half[0]), y, z + b * m(q.half[1])]);
            uv.push([0.0, 0.0]);
            flow.push([0.5, 0.5, 0.0, 1.0]);
        }
        idx.extend([i, i + 2, i + 1, i + 1, i + 2, i + 3]);
    }
    let n = pos.len();
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, flow)
        .with_inserted_indices(Indices::U32(idx));
    commands.spawn((
        Name::new("水面"),
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(mat),
        Transform::default(),
        NotShadowCaster,
        NotShadowReceiver,
    ));
}
