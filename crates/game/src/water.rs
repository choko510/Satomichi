//! 川と田の水面。深さは地形の高さから画素ごとに求めるので、土を落とせば岸の形も変わる。

use crate::ground::GroundMaterials;
use crate::sim::Sim;
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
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
            // 不透明な物をすべて描いたあとの絵を読めるようにする。透け方と映り方はシェーダーで決める
            specular_transmission: 1.0,
            perceptual_roughness: 0.06,
            reflectance: 0.35,
            ..default()
        },
        extension: WaterExt { heights: g.heights.clone() },
    });
    let m = |v: i64| v as f32 / METER_G as f32;
    let (mut pos, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    // UV：流れに沿った距離と、中心からの横の距離（m）。頂点色：流れの向きと速さ（田は 0）
    const COLS: u32 = 8;
    let mut flow = Vec::new();
    // 川と、そこへ合わさる支流
    for (r, half) in [(&sim.feat.river, sim.feat.river_half), (&sim.feat.stream, sim.feat.stream_half)] {
        if r.len() < 2 {
            continue;
        }
        let p: Vec<Vec3> = r.iter().map(|q| Vec3::new(m(q[0]), q[2] as f32 / METER as f32, m(q[1]))).collect();
        // 点の間（約6m）を4つに分け、曲がりをなめらかにする
        let p: Vec<Vec3> = (0..(p.len() - 1) * 4 + 1)
            .map(|i| {
                let (k, t) = (i / 4, (i % 4) as f32 / 4.0);
                let g = |k: isize| p[k.clamp(0, p.len() as isize - 1) as usize];
                let k = k as isize;
                let (a, b, c, d) = (g(k - 1), g(k), g(k + 1), g(k + 2));
                0.5 * (b * 2.0 + (c - a) * t + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t * t + (b * 3.0 - a - c * 3.0 + d) * t * t * t)
            })
            .collect();
        let w = m(half) + 5.0;
        let mut s = 0.0;
        let first = pos.len() as u32;
        for k in 0..p.len() {
            let d = (p[(k + 1).min(p.len() - 1)] - p[k.saturating_sub(1)]).with_y(0.0).normalize_or_zero();
            let side = Vec3::new(-d.z, 0.0, d.x);
            if k > 0 {
                s += p[k].distance(p[k - 1]);
            }
            for c in 0..=COLS {
                let l = (c as f32 / COLS as f32 * 2.0 - 1.0) * w;
                pos.push((p[k] + side * l).to_array());
                uv.push([s, l]);
                flow.push([d.x * 0.5 + 0.5, d.z * 0.5 + 0.5, 1.0, 1.0]);
            }
            if k > 0 {
                for c in 0..COLS {
                    let i = first + (k as u32) * (COLS + 1) + c;
                    let o = i - COLS - 1;
                    idx.extend([o, o + 1, i, o + 1, i + 1, i]);
                }
            }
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
    ));
}
