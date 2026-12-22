//! 掘った空間の表示。変わったブロックだけを、数フレームに分けて作り直す。

use crate::ground::{GroundMaterials, HoleMask};
use crate::mesher::{Field, VoxelMesh};
use crate::sim::Sim;
use crate::works::{Sta, inside};
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    tasks::ComputeTaskPool,
};
use sim_core::voxel::Key;
use sim_core::{BLOCK, CELL, World};
use std::collections::{BTreeMap, BTreeSet};

/// 1フレームに作り直すブロックの上限。
const PER_FRAME: usize = 10;

pub struct VoxelPlugin;
impl Plugin for VoxelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VoxelView>().add_systems(
            PostUpdate,
            update_voxels.run_if(resource_exists::<Sim>).before(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
        );
    }
}

#[derive(Resource, Default)]
pub struct VoxelView {
    entities: BTreeMap<Key, Entity>,
    pending: BTreeSet<Key>,
    /// ブロック → そのブロックが地表に開けた穴の列
    holes_by_block: BTreeMap<Key, BTreeSet<[i16; 2]>>,
    pub holes: BTreeSet<[i16; 2]>,
    /// 覆工で囲んだ区間。内側へ出っぱった岩は、覆工の裏に隠れるものとして描かない
    lined: std::sync::Arc<Vec<Sta>>,
}

impl VoxelView {
    pub fn line_with(&mut self, l: std::sync::Arc<Vec<Sta>>) {
        let near = |l: &[Sta], k: &Key| l.iter().any(|s| touches(s, *k));
        let list: Vec<Key> = self.entities.keys().copied().filter(|k| near(&l, k) || near(&self.lined, k)).collect();
        self.pending.extend(list);
        self.lined = l;
    }
    pub fn is_idle(&self) -> bool {
        self.pending.is_empty()
    }
}

/// 覆工のこの点が、ブロックに届くか。
fn touches(s: &Sta, k: Key) -> bool {
    let c = Vec3::new(k[0] as f32, k[1] as f32, k[2] as f32) * 8.0 + 4.0;
    ((s.p + Vec3::Y * 2.7) - c).abs().max_element() < 4.0 + 4.5
}

/// このブロックのせいで、地表をボクセルで描く必要がある列（8m四方）。
fn block_holes(w: &World, k: Key) -> BTreeSet<[i16; 2]> {
    let mut out = BTreeSet::new();
    let Some(b) = w.voxels.blocks.get(&k) else { return out };
    let base = k.map(|v| v as i32 * BLOCK);
    for z in 0..BLOCK {
        for x in 0..BLOCK {
            let (wx, wz) = (base[0] + x, base[2] + z);
            let mut low = i32::MAX;
            for dz in -1..=1 {
                for dx in -1..=1 {
                    low = low.min(w.terrain.height_clamped(wx + dx, wz + dz));
                }
            }
            // 空間が地表から2.5マス以内にあれば、その列は地表もボクセルで描く
            let from = (low - CELL * 5 / 2).div_euclid(CELL) + 1 - base[1];
            if (from.max(0)..BLOCK).any(|y| b.c[((y * BLOCK + z) * BLOCK + x) as usize] < 48) {
                for dz in [-2, 2] {
                    for dx in [-2, 2] {
                        out.insert([(wx + dx).div_euclid(BLOCK) as i16, (wz + dz).div_euclid(BLOCK) as i16]);
                    }
                }
            }
        }
    }
    out
}

/// 地表をボクセルで描く列の一覧。
#[cfg(test)]
pub fn find_holes(w: &World) -> BTreeSet<[i16; 2]> {
    w.voxels.blocks.keys().flat_map(|k| block_holes(w, *k)).collect()
}

/// 列の地表が通るブロックの高さの範囲。
fn column_blocks(w: &World, [bx, bz]: [i16; 2]) -> std::ops::RangeInclusive<i16> {
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for z in -1..=BLOCK + 1 {
        for x in -1..=BLOCK + 1 {
            let h = w.terrain.height_clamped(bx as i32 * BLOCK + x, bz as i32 * BLOCK + z);
            lo = lo.min(h);
            hi = hi.max(h);
        }
    }
    (lo / CELL - 1).div_euclid(BLOCK) as i16..=(hi / CELL + 1).div_euclid(BLOCK) as i16
}

fn to_mesh(m: VoxelMesh) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, m.normal)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, m.color)
        .with_inserted_indices(Indices::U32(m.index))
}

pub fn update_voxels(
    mut commands: Commands,
    mut sim: ResMut<Sim>,
    mut view: ResMut<VoxelView>,
    mut mask: ResMut<HoleMask>,
    mats: Option<Res<GroundMaterials>>,
    mut meshes: ResMut<Assets<Mesh>>,
    cameras: Query<&GlobalTransform, With<crate::sky::MainCamera>>,
    mut epoch: Local<u32>,
) {
    let Some(mats) = mats else { return };
    let view = &mut *view;
    // 世界が入れ替わったら、前の世界の面と穴を残さない。その回だけは一度に作り、穴が見えるのを防ぐ
    let fresh = *epoch != sim.epoch;
    if fresh {
        *epoch = sim.epoch;
        let lined = view.lined.clone();
        for e in std::mem::take(view).entities.into_values() {
            commands.entity(e).despawn();
        }
        view.lined = lined;
        mask.0.clear();
    }
    let dirty_tiles = std::mem::take(&mut sim.dirty_tiles_for_voxels);
    let dirty = std::mem::take(&mut sim.world.voxels.dirty);
    let w = &sim.world;
    if !dirty.is_empty() || !dirty_tiles.is_empty() {
        let mut check: BTreeSet<Key> = dirty.iter().copied().filter(|k| w.voxels.blocks.contains_key(k)).collect();
        for t in &dirty_tiles {
            for (k, _) in w.voxels.blocks.iter().filter(|(k, _)| (k[0] - t[0]).abs() <= 1 && (k[2] - t[1]).abs() <= 1) {
                check.insert(*k);
            }
        }
        let mut changed = false;
        for k in check {
            let h = block_holes(w, k);
            if view.holes_by_block.get(&k).is_none_or(|o| *o != h) {
                view.holes_by_block.insert(k, h);
                changed = true;
            }
        }
        if changed {
            let holes: BTreeSet<_> = view.holes_by_block.values().flatten().copied().collect();
            // 一度ボクセルで描いた列は戻さない。描き方の切り替えが目立つため
            let new: Vec<_> = holes.difference(&view.holes).copied().collect();
            for c in &new {
                view.pending.extend(column_blocks(w, *c).map(|y| [c[0], y, c[1]]));
                // 描き方が変わるので、同じ列の坑内も作り直す
                view.pending.extend(w.voxels.blocks.keys().filter(|k| k[0] == c[0] && k[2] == c[1]));
            }
            view.holes.extend(&new);
            mask.0.extend(new);
        }
        view.pending.extend(dirty);
        for t in &dirty_tiles {
            for c in view.holes.iter().filter(|c| (c[0] - t[0]).abs() <= 1 && (c[1] - t[1]).abs() <= 1) {
                view.pending.extend(column_blocks(w, *c).map(|y| [c[0], y, c[1]]));
            }
        }
    }
    if view.pending.is_empty() {
        return;
    }
    // カメラに近いブロックから作る
    let eye = cameras.iter().next().map_or(Vec3::ZERO, |t| t.translation());
    let mut list: Vec<Key> = view.pending.iter().copied().collect();
    list.sort_by_key(|k| {
        (Vec3::new(k[0] as f32 * 8.0 + 4.0, k[1] as f32 * 8.0 + 4.0, k[2] as f32 * 8.0 + 4.0).distance_squared(eye)
            * 4.0) as i64
    });
    list.truncate(if fresh { 600 } else { PER_FRAME });
    let holes = &view.holes;
    let lined = &view.lined;
    let built = ComputeTaskPool::get().scope(|s| {
        for k in &list {
            s.spawn(async move {
                let mut m = Field::read(w, *k, holes.contains(&[k[0], k[2]])).map(|f| f.mesh());
                let near: Vec<Sta> = lined.iter().copied().filter(|s| touches(s, *k)).collect();
                if let Some(m) = m.as_mut().filter(|_| !near.is_empty()) {
                    let hide: Vec<bool> = m.pos.iter().map(|p| inside(&near, Vec3::from_array(*p))).collect();
                    m.index = m.index.as_chunks::<3>().0.iter().filter(|t| !t.iter().any(|i| hide[*i as usize])).flatten().copied().collect();
                }
                (*k, m)
            });
        }
    });
    for (k, m) in built {
        view.pending.remove(&k);
        let m = m.filter(|m| !m.index.is_empty());
        match (m, view.entities.get(&k)) {
            (Some(m), old) => {
                let min = Vec3::new(k[0] as f32, k[1] as f32, k[2] as f32) * 8.0;
                let mesh = meshes.add(to_mesh(m));
                match old {
                    Some(e) => {
                        commands.entity(*e).insert(Mesh3d(mesh));
                    }
                    None => {
                        let e = commands
                            .spawn((
                                Name::new(format!("坑内 {k:?}")),
                                Mesh3d(mesh),
                                MeshMaterial3d(mats.voxel.clone()),
                                Transform::default(),
                                Aabb::from_min_max(min, min + 8.0),
                                bevy::camera::visibility::NoAutoAabb,
                            ))
                            .id();
                        view.entities.insert(k, e);
                    }
                }
            }
            (None, Some(e)) => {
                commands.entity(*e).despawn();
                view.entities.remove(&k);
            }
            (None, None) => {}
        }
    }
}
