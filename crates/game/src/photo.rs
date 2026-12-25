//! 工事の前と後の写真。着工の前と開通の後に、同じ場所から撮り、並べて見せる。

use crate::mission::Job;
use crate::sim::Sim;
use bevy::prelude::*;
use sim_core::worldgen::SiteKind;

/// 写真を撮る所と、狙い。工事で形の変わらない所を選ぶ。
pub fn spot(sim: &Sim, j: &Job) -> (Vec3, Vec3) {
    let p = &j.cliff.plan;
    let on = |q: Vec3, up: f32| q.with_y(sim.base_height(q.x, q.z) + up);
    match j.kind {
        SiteKind::Old => {
            let m = j.old.line[j.old.mouths[0]];
            let s = crate::finish::project(p, m).map_or(60.0, |v| v.0);
            let q = crate::finish::at(p, s - 17.0).unwrap_or(p[0]);
            (on(q.p - q.right() * 1.0, 0.0).with_y(q.p.y + 2.3), m + Vec3::Y * 2.3)
        }
        SiteKind::Bends => {
            let mid = p.iter().map(|q| q.p).sum::<Vec3>() / p.len() as f32;
            let at = mid + Vec3::new(-14.0, 0.0, 78.0);
            (on(at, 0.0).with_y(mid.y + 34.0), mid + Vec3::new(4.0, 2.0, -4.0))
        }
        _ => crate::cliff::across(sim, p),
    }
}
