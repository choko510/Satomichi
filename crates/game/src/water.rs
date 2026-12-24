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
    // 川は約50mごと、田は64m四方ごとに分ける。1枚にまとめると、水が1つも映らないときでも、水を描く準備（画面の写し）が毎回走る
    const BAND: usize = 32;
    let mut sheets: Vec<Sheet> = Vec::new();
    // UV：流れに沿った距離と、中心からの横の距離（m）。頂点色：流れの向きと速さ（田は 0）
    const COLS: u32 = 40;
    // 川と、そこへ合わさる支流
    let river: Vec<Vec3> = sim.feat.river.iter().map(|q| crate::sim::feature_point(*q)).collect();
    for (branch, (r, half)) in [(&sim.feat.river, sim.feat.river_half), (&sim.feat.stream, sim.feat.stream_half)].into_iter().enumerate() {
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
        // 支流は、川の水ぎわまで下って川の水面につながる
        let to_river = |q: Vec3| river.windows(2).map(|s| {
            let (a, d) = (s[0].xz(), s[1].xz() - s[0].xz());
            let t = ((q.xz() - a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
            (q.xz().distance(a + d * t) - m(sim.feat.river_half), s[0].y + (s[1].y - s[0].y) * t)
        }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((f32::MAX, 0.0));
        let p: Vec<Vec3> = if branch == 0 { p } else {
            p.into_iter().filter_map(|q| {
                let (d, y) = to_river(q);
                let g = METER_G as f32;
                let lv = sim_core::worldgen::mouth_level((q.y * METER as f32) as i64, (y * METER as f32) as i64, (d * g) as i64) as f32 / METER as f32;
                // 川の中では川の水面のすぐ下へもぐらせ、重なりを見せない
                (d > -1.5).then(|| q.with_y(lv - 0.04 * (1.0 - d * 0.5).clamp(0.0, 1.0)))
            }).collect()
        };
        let w = m(half) + 5.0;
        let mut s = 0.0;
        let mut sheet = Sheet::default();
        for k in 0..p.len() {
            let d = (p[(k + 1).min(p.len() - 1)] - p[k.saturating_sub(1)]).with_y(0.0).normalize_or_zero();
            let side = Vec3::new(-d.z, 0.0, d.x);
            if k > 0 {
                s += p[k].distance(p[k - 1]);
            }
            // 真ん中から外へたどり、地面が水面より高くなったら、そこが岸。その先に低い土地があっても、水は届かない
            let mut y = [p[k].y; COLS as usize + 1];
            for dir in [1i32, -1] {
                let mut shore = false;
                for n in 1..=COLS as i32 / 2 {
                    let c = COLS as i32 / 2 + n * dir;
                    let q = p[k] + side * (n * dir) as f32 / (COLS / 2) as f32 * w;
                    let ground = sim.base_height(q.x, q.z);
                    if shore {
                        y[c as usize] = p[k].y.min(ground) - 1.5;
                    }
                    let far = (q - p[k]).length();
                    // 支流は溝の中だけ。まわりの平らな草地が水面と同じ高さでも、浅くあふれさせない
                    shore |= ground > p[k].y + 0.12 && far > m(half) * 0.8 || branch == 1 && far > m(half) && ground > p[k].y - 0.3;
                }
            }
            let row: Vec<_> = (0..=COLS)
                .map(|c| {
                    let l = (c as f32 / COLS as f32 * 2.0 - 1.0) * w;
                    ((p[k] + side * l).with_y(y[c as usize]).to_array(), [s, l], [d.x * 0.5 + 0.5, d.z * 0.5 + 0.5, 1.0, 1.0])
                })
                .collect();
            sheet.add(&row);
            if k > 0 {
                let i = sheet.pos.len() as u32 - COLS - 1;
                for i in i..i + COLS {
                    let o = i - COLS - 1;
                    sheet.idx.extend([o, o + 1, i, o + 1, i + 1, i]);
                }
                // 継ぎ目の列は、両方のメッシュが同じ点を持つ
                if k % BAND == 0 {
                    sheets.push(std::mem::take(&mut sheet));
                    sheet.add(&row);
                }
            }
        }
        sheets.push(sheet);
    }
    sheets.extend(sim.feat.canals.iter().map(canal));
    let mut fields: std::collections::BTreeMap<(i32, i32), Sheet> = Default::default();
    for q in &sim.feat.paddies {
        let (x, z, y) = (m(q.at[0]), m(q.at[1]), q.level as f32 / METER as f32 - 0.06);
        let sheet = fields.entry(((x / 64.0) as i32, (z / 64.0) as i32)).or_default();
        let i = sheet.pos.len() as u32;
        sheet.add(&[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(a, b)| ([x + a * m(q.half[0]), y, z + b * m(q.half[1])], [0.0, 0.0], [0.5, 0.5, 0.0, 1.0])));
        sheet.idx.extend([i, i + 2, i + 1, i + 1, i + 2, i + 3]);
    }
    for s in sheets.into_iter().chain(fields.into_values()).filter(|s| !s.idx.is_empty()) {
        commands.spawn((Name::new("水面"), Mesh3d(meshes.add(s.mesh())), MeshMaterial3d(mat.clone()), Transform::default(), NotShadowCaster));
    }
}

/// 堰の板の上で、水面がどれだけ下がるか（m）。`canal.rs` の堰の高さと合わせる
pub const LIP: f32 = 0.035;

/// 用水路の水面。段では、堰の板をこえて落ちる水の幕を作り、落ちた先に白い泡を立てる。
/// 川と違い、荒れ方は地形からではなく頂点色で渡す（A = 荒れ方の半分、B = 0.6 が水面、0.9 が落ちる幕）。
fn canal(c: &sim_core::worldgen::Canal) -> Sheet {
    const COLS: usize = 8;
    let half = sim_core::worldgen::Canal::HALF as f32 / METER_G as f32;
    let p: Vec<Vec3> = c.points.iter().map(|q| crate::sim::feature_point(*q)).collect();
    let mut s = vec![0.0];
    for w in p.windows(2) {
        s.push(s[s.len() - 1] + w[0].xz().distance(w[1].xz()));
    }
    let drops: Vec<usize> = (0..p.len() - 1).filter(|k| p[*k].y - p[k + 1].y > 0.05).collect();
    let dir = |k: usize| (p[(k + 1).min(p.len() - 1)] - p[k.saturating_sub(1)]).with_y(0.0).normalize_or_zero();
    let mut sheet = Sheet::default();
    // 1列分の点。`rough` は、中心からの横の距離（m）での荒れ方（0〜1）
    let row = |sheet: &mut Sheet, at: Vec3, d: Vec3, s: f32, n: Vec3, b: f32, joined: bool, rough: &dyn Fn(f32) -> f32| {
        let side = Vec3::new(-d.z, 0.0, d.x);
        // 溝の壁へ少しもぐらせる
        let cells: Vec<_> = (0..=COLS)
            .map(|c| {
                let l = (c as f32 / COLS as f32 * 2.0 - 1.0) * (half + 0.01);
                ((at + side * l).to_array(), [s, l], [d.x * 0.5 + 0.5, d.z * 0.5 + 0.5, b, rough(l).clamp(0.0, 1.0) * 0.5])
            })
            .collect();
        sheet.add(&cells);
        let i = sheet.pos.len() - COLS - 1;
        sheet.nor[i..].fill(n.to_array());
        if joined {
            for i in i as u32..(i + COLS) as u32 {
                let o = i - COLS as u32 - 1;
                sheet.idx.extend([o, o + 1, i, o + 1, i + 1, i]);
            }
        }
    };
    let mut joined = false;
    for k in 0..p.len() {
        let d = dir(k);
        // 前の段からの距離と、次の段までの距離
        let since = drops.iter().rev().find(|j| **j < k).map_or(f32::MAX, |j| s[k] - s[*j]);
        let left = drops.iter().find(|j| **j >= k).map_or(f32::MAX, |j| s[*j] - s[k]);
        // 落ち口の手前で、水面は引かれて下がる
        let sag = LIP * (1.0 - left / 0.75).clamp(0.0, 1.0).powi(2);
        let start = s[k];
        let rough = move |l: f32| {
            let fall = (-(since - 0.2).max(0.0) / 0.42).exp();
            // 暗渠から出た水は、まん中が盛り上がり、下るにつれて静まる
            let mouth = 0.5 * (-start / 0.9).exp() * (-(l / (0.3 + start * 0.12)).powi(2)).exp();
            fall.max(mouth)
        };
        let at = p[k] - Vec3::Y * sag;
        if k == 0 {
            // 暗渠の奥から続ける
            row(&mut sheet, at - d * 0.5, d, -0.5, Vec3::Y, 0.6, false, &rough);
            joined = true;
        }
        row(&mut sheet, at, d, s[k], Vec3::Y, 0.6, joined, &rough);
        joined = true;
        if k + 1 == p.len() {
            row(&mut sheet, at + d * 0.5, d, s[k] + 0.5, Vec3::Y, 0.6, true, &rough);
        }
        if drops.contains(&k) {
            // 板の厚みの分だけ平らに進み、放物線を描いて落ちる
            let low = p[k + 1].y;
            let lip = at + d * 0.035;
            let tall = lip.y - low + 0.03;
            const STEPS: usize = 9;
            for j in 0..=STEPS {
                let u = j as f32 / STEPS as f32;
                let q = lip + d * (0.13 * u) - Vec3::Y * (tall * u * u);
                let n = (d * (2.0 * tall * u) + Vec3::Y * 0.13).normalize();
                row(&mut sheet, q, d, s[k] + 0.035 + tall * u, n, 0.9, true, &|_| u);
            }
            // 段の下の水面は、板の足もとから新しく始める
            row(&mut sheet, at.with_y(low) + d * 0.02, d, s[k] + 0.02, Vec3::Y, 0.6, false, &|_| 0.75);
        }
    }
    sheet
}

/// 水面のひと区画。
#[derive(Default)]
struct Sheet {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    flow: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
impl Sheet {
    fn add(&mut self, row: &[([f32; 3], [f32; 2], [f32; 4])]) {
        for (p, u, f) in row {
            self.pos.push(*p);
            self.nor.push([0.0, 1.0, 0.0]);
            self.uv.push(*u);
            self.flow.push(*f);
        }
    }
    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.flow)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}
