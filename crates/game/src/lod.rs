//! 離れて見るときの、軽い形。
//!
//! 家や重機は、瓦の縁や鋲まで形にしてある。遠くではそれが1画素より小さくなり、手間だけがかかる。
//! 読み込んだ形から三角形を間引き、ずれが画面で半画素に届かない距離でだけ入れ替えるので、見た目は変わらない。

use bevy::{camera::visibility::VisibilityRange, mesh::VertexAttributeValues, prelude::*};
use meshopt::{SimplifyOptions, VertexDataAdapter, simplify_with_attributes_and_locks};
use std::ops::Range;

/// 許すずれ（m）。段が進むほど軽い。
const SLIP: [f32; 4] = [0.006, 0.02, 0.06, 0.18];
/// ずれ 1m が、画面でちょうど半画素になる距離（m）。1440p、縦の画角62度のとき
const HALF_PIXEL: f32 = 2400.0;

/// 軽い形。`from` より遠くで使う（m）。
#[derive(Clone)]
pub struct Light {
    pub mesh: Handle<Mesh>,
    pub from: f32,
}

/// 間引いた形を、近くで使うものから順に作る。値は（形、使い始める距離）。
pub fn lighter(mesh: &Mesh) -> Vec<(Mesh, f32)> {
    let (Some(pos), Some(nor), Some(idx)) =
        (mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|v| v.as_float3()), mesh.attribute(Mesh::ATTRIBUTE_NORMAL).and_then(|v| v.as_float3()), mesh.indices())
    else {
        return vec![];
    };
    let idx: Vec<u32> = idx.iter().map(|i| i as u32).collect();
    let mut left = idx.len();
    if left < 300 {
        return vec![];
    }
    let color: Vec<[f32; 4]> = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(v)) => v.clone(),
        Some(VertexAttributeValues::Unorm16x4(v)) => v.iter().map(|c| c.map(|k| k as f32 / 65535.0)).collect(),
        Some(VertexAttributeValues::Unorm8x4(v)) => v.iter().map(|c| c.map(|k| k as f32 / 255.0)).collect(),
        _ => vec![[1.0; 4]; pos.len()],
    };
    let extra: Vec<f32> = nor.iter().zip(&color).flat_map(|(n, c)| [n[0], n[1], n[2], c[0], c[1], c[2], c[3]]).collect();
    let bytes: Vec<u8> = pos.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    let Ok(points) = VertexDataAdapter::new(&bytes, 12, 0) else { return vec![] };
    // 距離は部品の原点から測るので、いちばん手前に来る端の分を足す
    let reach = pos.iter().map(|p| Vec3::from(*p).length()).fold(0.0, f32::max);
    // 角の面取りなどの継ぎ目もまたいで間引く。面の向きの違いは下の重みで見張る
    let how = SimplifyOptions::ErrorAbsolute | SimplifyOptions::Prune | SimplifyOptions::Permissive;
    let mut out = Vec::new();
    for slip in SLIP {
        // 面の向きや色が大きく変わる所も、同じだけのずれとみなして残す
        let weight = [slip; 7];
        let i = simplify_with_attributes_and_locks(&idx, &points, &extra, &weight, 28, &vec![false; pos.len()], 0, slip, how, None);
        if i.is_empty() {
            break;
        }
        // 手間がほとんど変わらない段は飛ばす
        if i.len() * 10 < left * 7 {
            left = i.len();
            out.push((pick(mesh, &i), slip * HALF_PIXEL + reach));
        }
    }
    out
}

/// 使う頂点だけを抜き出す。
fn pick(mesh: &Mesh, idx: &[u32]) -> Mesh {
    let mut place = vec![u32::MAX; mesh.count_vertices()];
    let mut used = Vec::new();
    let idx = idx
        .iter()
        .map(|i| {
            let p = &mut place[*i as usize];
            if *p == u32::MAX {
                *p = used.len() as u32;
                used.push(*i as usize);
            }
            *p
        })
        .collect();
    let mut out = Mesh::new(mesh.primitive_topology(), bevy::asset::RenderAssetUsages::RENDER_WORLD);
    // 焼いた絵は継ぎ目をまたいで間引くとずれるので、離れて見る形では頂点の色を使う
    for (a, v) in mesh.attributes().filter(|(a, _)| a.id != Mesh::ATTRIBUTE_UV_1.id) {
        macro_rules! keep {
            ($($kind:ident),*) => {
                match v {
                    $(VertexAttributeValues::$kind(v) => VertexAttributeValues::$kind(used.iter().map(|i| v[*i]).collect()),)*
                    v => panic!("模型の形式が違います: {}", v.enum_variant_name()),
                }
            };
        }
        out.insert_attribute(*a, keep!(Float32x2, Float32x3, Float32x4, Unorm8x4, Unorm16x4, Unorm16x2, Unorm8x2, Snorm8x4, Snorm16x4));
    }
    out.with_inserted_indices(bevy::mesh::Indices::U32(idx))
}

/// もとの形を見せる範囲と、軽い形から、それぞれをどこで見せるかを決める。先頭がもとの形。`None` は、いつも見せる。
pub fn spans(whole: Option<(Range<f32>, Range<f32>)>, light: &[Light]) -> Vec<(Option<Handle<Mesh>>, Option<VisibilityRange>)> {
    let (first, last) = whole.unwrap_or((0.0..0.0, 1e6..1e6));
    // 段の境目。範囲の外の境目は使わない
    let swap = |from: f32| from..from * 1.12 + 2.0;
    let mut out: Vec<(Option<Handle<Mesh>>, Range<f32>)> = vec![(None, first.clone())];
    for l in light {
        let s = swap(l.from);
        if s.end <= first.start {
            // 現れる前に、もう軽い形でよい
            out[0].0 = Some(l.mesh.clone());
        } else if s.start >= first.end && s.end <= last.start {
            out.push((Some(l.mesh.clone()), s));
        }
    }
    let ends: Vec<Range<f32>> = out.iter().skip(1).map(|o| o.1.clone()).chain([last]).collect();
    out.into_iter()
        .zip(ends)
        .map(|((m, a), b)| (m, (a.end > 0.0 || b.start < 1e6).then_some(VisibilityRange { start_margin: a, end_margin: b, use_aabb: false })))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// どの距離でも、少なくとも1つの形が見える。境目では、前の形が消えるのと同じ範囲で次の形が現れる。
    #[test]
    fn steps_have_no_gap() {
        let light: Vec<Light> = [18.0, 52.0, 150.0, 440.0].map(|from| Light { mesh: Handle::default(), from }).to_vec();
        let far = 1e6..1e6;
        for whole in [None, Some((0.0..0.0, 34.0..42.0)), Some((0.0..0.0, 62.0..76.0)), Some((62.0..76.0, far.clone()))] {
            let (first, last) = whole.clone().unwrap_or((0.0..0.0, far.clone()));
            let s: Vec<VisibilityRange> = spans(whole, &light).into_iter().map(|s| s.1.expect("範囲")).collect();
            assert_eq!(s[0].start_margin, first);
            assert_eq!(s.last().unwrap().end_margin, last);
            for w in s.windows(2) {
                assert_eq!(w[0].end_margin, w[1].start_margin);
                assert!(w[0].start_margin.end <= w[0].end_margin.start);
            }
        }
        assert!(spans(None, &[])[0].1.is_none(), "軽い形がなければ、いつも見せる");
    }

    /// 間引いた形は、もとの形から許したずれより大きくは外れない。
    #[test]
    fn lighter_stays_close() {
        let ball = Sphere::new(1.0).mesh().ico(40).unwrap();
        let steps = lighter(&ball);
        assert!(steps.len() >= 2);
        let mut last = ball.indices().unwrap().len();
        for (m, from) in &steps {
            let n = m.indices().unwrap().len();
            assert!(n < last);
            last = n;
            let slip = (from - 1.0) / HALF_PIXEL;
            let p = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            let i: Vec<usize> = m.indices().unwrap().iter().collect();
            for t in i.chunks(3) {
                let mid = (Vec3::from(p[t[0]]) + Vec3::from(p[t[1]]) + Vec3::from(p[t[2]])) / 3.0;
                assert!((1.0 - mid.length()).abs() < slip * 2.0 + 0.002, "{} > {slip}", 1.0 - mid.length());
            }
        }
    }
}
