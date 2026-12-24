//! 粉じん、小石、霧吹き。見た目だけのもの。地形には何も返さない。

use crate::ground::GroundMaterials;
use crate::machines::{Kind, Machines};
use crate::player::{Players, Site};
use crate::props::{Info, Models};
use crate::sim::{Sim, from_g};
use crate::site::Belt;
use crate::sky::MainCamera;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::*,
    shader::ShaderRef,
};
use sim_core::{SimEvent, geology::Rock};

type DustMat = ExtendedMaterial<StandardMaterial, DustExt>;
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct DustExt {
    #[texture(101, dimension = "3d")]
    #[sampler(102)]
    light: Handle<Image>,
    #[texture(103, sample_type = "float", filterable = false)]
    info: Handle<Image>,
}
impl MaterialExtension for DustExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/dust.wesl".into()
    }
}

pub struct FxPlugin;
impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<DustMat>::default()).add_systems(
            Update,
            (setup.run_if(resource_added::<Models>), (emit, belt_load, bits, puffs).chain().run_if(resource_exists::<Fx>)).chain(),
        );
    }
}

const BITS: usize = 1500;
const PUFFS: usize = 280;
const LOAD: usize = 110;

#[derive(Clone, Copy, Default)]
struct Bit {
    pos: Vec3,
    vel: Vec3,
    rot: Quat,
    spin: Vec3,
    size: f32,
    life: f32,
    rock: u8,
    still: bool,
}
#[derive(Clone, Copy)]
struct Puff {
    pos: Vec3,
    vel: Vec3,
    size: f32,
    grow: f32,
    age: f32,
    max: f32,
    alpha: f32,
    color: Vec3,
    seed: f32,
}

#[derive(Resource)]
pub struct Fx {
    bits: Vec<Bit>,
    entities: Vec<Entity>,
    next: usize,
    puffs: Vec<Puff>,
    mesh: Handle<Mesh>,
    rng: u32,
    owed: f32,
    load: Vec<Entity>,
    /// ベルトのずりの距離別メッシュ：(メッシュ, 使い始める距離m) の昇順（先頭は元の形 from=0）
    pile_lods: Vec<Vec<(Handle<Mesh>, f32)>>,
    mats: [Handle<crate::props::PropMat>; 5],
}

/// 岩の種類ごとの色。シェーダーの地層の色と合わせる。
const ROCK: [[f32; 3]; 5] = [[0.2, 0.192, 0.18], [0.235, 0.15, 0.09], [0.095, 0.092, 0.094], [0.2, 0.158, 0.125], [0.19, 0.135, 0.087]];

impl Fx {
    fn r(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / 16_777_216.0
    }
    fn ball(&mut self) -> Vec3 {
        Vec3::new(self.r() - 0.5, self.r() - 0.5, self.r() - 0.5) * 2.0
    }
    fn bit(&mut self, pos: Vec3, vel: Vec3, size: f32, rock: u8) {
        let k = self.next;
        self.next = (k + 1) % BITS;
        let rot = Quat::from_scaled_axis(self.ball() * 3.0);
        let spin = self.ball() * 9.0;
        let life = 3.5 + self.r() * 4.0;
        self.bits[k] = Bit { pos, vel, rot, spin, size, life, rock, still: false };
    }
    /// 短い時間だけ転がる、細かい粒。
    fn grain(&mut self, pos: Vec3, vel: Vec3, size: f32, rock: u8) {
        self.bit(pos, vel, size, rock);
        let k = (self.next + BITS - 1) % BITS;
        self.bits[k].life = 0.9 + self.r() * 1.3;
    }
    /// 落ちた石があげる土ぼこりと、かけら。
    pub fn dust(&mut self, pos: Vec3, vel: Vec3, size: f32) {
        self.puff(pos, vel, 0.5 * size, 2.2, 0.3, Vec3::new(0.42, 0.38, 0.33));
        let v = self.ball() * 1.6 + vel + Vec3::Y * 1.4;
        let size = 0.05 + self.r() * 0.06;
        self.bit(pos, v, size, 1);
    }
    /// 斜面をころがり落ちる小石。もろい所を知らせる。
    pub fn pebble(&mut self, pos: Vec3, out: Vec3, rock: u8) {
        let v = out * (0.5 + self.r() * 0.7) + self.ball() * 0.25;
        let size = 0.035 + self.r() * 0.05;
        self.bit(pos, v, size, rock);
    }
    fn puff(&mut self, pos: Vec3, vel: Vec3, size: f32, max: f32, alpha: f32, color: Vec3) {
        if self.puffs.len() < PUFFS {
            let (grow, seed) = (0.5 + self.r() * 0.6, (self.r() * 200.0).floor());
            self.puffs.push(Puff { pos, vel, size, grow, age: 0.0, max, alpha, color, seed });
        }
    }
}

fn setup(
    mut commands: Commands,
    models: Res<Models>,
    info: Res<Info>,
    ground: Res<GroundMaterials>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<DustMat>>,
    mut props: ResMut<Assets<crate::props::PropMat>>,
) {
    // 砕けた岩：大きいかけら1つに、細かい石と土のかたまりを寄せたもの
    let shapes: Vec<_> = (0..4).map(|k| crate::stones::rock(k + 40, 3, 0.12)).collect();
    let small: Vec<_> = (0..4).map(|k| crate::stones::rock(k + 60, 1, 0.12)).collect();
    let chunks: Vec<_> = shapes.iter().map(|r| { let mut h = crate::stones::Heap::default(); h.add(r, Transform::from_scale(Vec3::splat(1.1)), f32::MIN); meshes.add(h.mesh()) }).collect();
    let pile_lods: Vec<Vec<(Handle<Mesh>, f32)>> = (0..4).map(|k: i32| {
        let mut h = crate::stones::Heap::default();
        let u = |i: i32, c: i32| crate::foliage::rnd(k * 97 + i, c, 611);
        // 細かいずりの盛り上がり。その上に石が埋まっている
        for i in 0..3 {
            let t = Transform::from_xyz((i as f32 - 1.0) * 0.95, -0.06, (u(i, 21) - 0.5) * 0.3).with_rotation(Quat::from_rotation_y(u(i, 22) * 6.3)).with_scale(Vec3::new(1.15, 0.42 + 0.2 * u(i, 23), 1.0));
            h.add(&shapes[(k as usize + i as usize) % 4], t, f32::MIN);
        }
        for i in 0..84 {
            let size = if i == 0 { 0.4 + 0.25 * u(0, 1) } else { 0.07 + 0.3 * u(i, 1) * u(i, 2) };
            let at = Vec3::new((u(i, 3) - 0.5) * 2.6, size * 0.35 + if i == 0 { 0.16 } else { 0.34 * (1.0 - (u(i, 5) * 2.0 - 1.0).powi(2)) }, (u(i, 5) - 0.5) * 2.2);
            let t = Transform::from_translation(at).with_rotation(Quat::from_euler(EulerRot::YXZ, u(i, 6) * 6.3, u(i, 7) * 6.3, u(i, 8) * 6.3)).with_scale(Vec3::splat(size));
            h.add(if i < 6 { &shapes[(u(i, 9) * 3.99) as usize] } else { &small[(u(i, 9) * 3.99) as usize] }, t, f32::MIN);
        }
        let base = h.mesh();
        let light = crate::lod::lighter(&base);
        let mut list = vec![(meshes.add(base), 0.0)];
        // ずりの塊は最大 0.27 倍の縮尺で置く。安全のため 0.35 倍の距離から軽い形へ切り替える（誤差 0.4 画素未満）
        for (m, from) in light {
            list.push((meshes.add(m), from * 0.35));
        }
        list
    }).collect();
    let rock = ROCK.map(|c| models.made(Color::linear_rgb(c[0], c[1], c[2]), 0.0, 0.92, "rock", &mut props));
    let one = |c: &mut Commands, m: &Handle<Mesh>| {
        c.spawn((Mesh3d(m.clone()), MeshMaterial3d(rock[0].clone()), Transform::from_scale(Vec3::ZERO), Visibility::Hidden)).id()
    };
    let entities = (0..BITS).map(|k| one(&mut commands, &chunks[k % 4])).collect();
    let load = (0..LOAD).map(|k| one(&mut commands, &pile_lods[k % 4][0].0)).collect();
    let mesh = meshes.add(empty());
    commands.spawn((
        Name::new("粉じん"),
        Mesh3d(mesh.clone()),
        MeshMaterial3d(mats.add(DustMat {
            base: StandardMaterial { alpha_mode: AlphaMode::Blend, cull_mode: None, ..default() },
            extension: DustExt { light: ground.light.clone(), info: info.0.clone() },
        })),
        NoFrustumCulling,
        NotShadowCaster,
    ));
    commands.insert_resource(Fx {
        bits: vec![Bit::default(); BITS],
        entities,
        next: 0,
        puffs: Vec::new(),
        mesh,
        rng: 0x9e37_79b9,
        owed: 0.0,
        load,
        pile_lods,
        mats: rock,
    });
}

fn empty() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; 3])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]))
}

/// 作業しているところから、粉じんと小石を出す。
fn emit(
    mut fx: ResMut<Fx>,
    sim: Res<Sim>,
    machines: Res<Machines>,
    players: Res<Players>,
    belt: Res<Belt>,
    time: Res<Time>,
    mut events: MessageReader<Site>,
    mut cues: MessageReader<crate::finish::Cue>,
    mut gale: Local<Option<(Vec3, Vec3, f32)>>,
) {
    let fx = &mut *fx;
    let dt = time.delta_secs().min(0.05);
    fx.owed += dt * 60.0;
    let steps = fx.owed as u32;
    fx.owed -= steps as f32;
    let color = |k: usize| Vec3::from(ROCK[k]).lerp(Vec3::splat(0.42), 0.35);
    let soil_at = |p: Vec3| {
        let t = &sim.world.terrain;
        let at = |v: f32| ((v * 4.0).round().max(0.0) as usize).min(t.size - 1);
        sim_core::soil::kind_of(t.meta[at(p.z) * t.size + at(p.x)])
    };
    let kind_at = |p: Vec3| sim.world.rock_at(crate::sim::to_g(p)) as u8;
    for _ in 0..steps {
        for m in &machines.0 {
            let Some(c) = m.contact else {
                // 走っているときの、足元の土ぼこり
                if m.speed.abs() > 1.5 && fx.r() < 0.12 {
                    let side = if fx.r() < 0.5 { -1.0 } else { 1.0 };
                    let p = m.pose.at().transform_point(Vec3::new(side, 0.2, m.speed.signum() * 1.6));
                    fx.puff(p, Vec3::Y * 0.3, 0.35, 2.5, 0.10, Vec3::new(0.4, 0.33, 0.25));
                }
                continue;
            };
            let (n_bit, n_puff, spread, throw) = match m.kind {
                Kind::Digger => (1.1, 0.34, 0.7, 2.4),
                Kind::Shovel => (0.7, 0.10, 0.5, 1.0),
                Kind::Dozer => (0.6, 0.12, 1.6, 1.0),
                Kind::Paver => (0.0, 0.2, 1.8, 0.2),
                Kind::Truck => (0.0, 0.16, 0.7, 0.8),
                Kind::Lift | Kind::Roller => (0.0, 0.0, 0.0, 0.0),
            };
            let back = (m.pose.pos + Vec3::Y * 1.5 - c).normalize_or_zero();
            let rock = kind_at(c - back * 0.4);
            let amount = 0.4 + m.load;
            if fx.r() < n_bit * amount {
                let p = c + fx.ball() * spread;
                let v = back * throw * (0.4 + fx.r()) + fx.ball() * throw * 0.7;
                let size = 0.03 + fx.r() * fx.r() * 0.16;
                fx.bit(p, v, size, if m.kind == Kind::Digger { rock } else { 4 });
            }
            // 押される土の前の斜面を、粒がころがり落ちる
            if matches!(m.kind, Kind::Dozer | Kind::Shovel) {
                let f = m.forward();
                let (wide, count) = if m.kind == Kind::Dozer { (1.95, 8.0) } else { (0.5, 5.0) };
                let mut n = count * amount;
                while n > fx.r() {
                    n -= 1.0;
                    let at = c + f.cross(Vec3::Y) * (fx.r() * 2.0 - 1.0) * wide + f * fx.r() * 1.3;
                    let y = sim.ground(at + Vec3::Y * 1.2);
                    let kind = match soil_at(at) {
                        3 => (fx.r() * 3.0) as u8 % 3,
                        4 => 0,
                        _ => 4,
                    };
                    let v = f * (m.speed.max(0.0) + 0.3 + fx.r() * 0.9) + fx.ball() * 0.5 + Vec3::Y * (0.3 + fx.r() * 0.7);
                    let size = 0.03 + fx.r() * fx.r() * 0.12;
                    fx.grain(at.with_y(y + 0.05), v, size, kind);
                }
            }
            if fx.r() < n_puff * amount {
                let p = c + fx.ball() * spread * 0.8;
                let v = back * 0.8 + fx.ball() * 0.5 + Vec3::Y * 0.2;
                let (tint, a) = if m.kind == Kind::Paver { (Vec3::splat(0.75), 0.05) } else { (color(rock as usize), 0.26) };
                let (size, life) = (0.55 + fx.r() * 0.4, 3.2 + fx.r() * 2.0);
                fx.puff(p, v, size, life, a, tint);
            }
        }
        for p in &players.0 {
            if let Some(c) = p.drilling {
                let back = -p.input.look;
                let rock = kind_at(c + p.input.look * 0.3);
                if fx.r() < 0.5 {
                    let v = back * (0.6 + fx.r() * 1.6) + fx.ball() * 1.2;
                    let size = 0.02 + fx.r() * 0.07;
                    fx.bit(c, v, size, rock);
                }
                if fx.r() < 0.2 {
                    let v = back * 0.5 + fx.ball() * 0.4;
                    fx.puff(c, v, 0.3, 2.2, 0.15, color(rock as usize));
                }
            }
        }
        // 吹き付けの霧
        let nozzles = machines
            .0
            .iter()
            .filter_map(|m| m.spraying.map(|to| (m.cutter(), to)))
            .chain(players.0.iter().filter_map(|p| p.spraying.map(|to| (p.input.eye - Vec3::Y * 0.3 + p.input.look * 0.6, to))))
            .collect::<Vec<_>>();
        for (from, to) in nozzles {
            let d = (to - from).normalize_or_zero();
            for _ in 0..2 {
                let v = d * 9.0 + fx.ball() * 0.8;
                let life = from.distance(to) / 9.0;
                fx.puff(from, v, 0.1, life.max(0.15), 0.3, Vec3::splat(0.62));
            }
            let v = -d * 0.8 + fx.ball() * 0.7;
            fx.puff(to, v, 0.45, 1.4, 0.12, Vec3::splat(0.6));
        }
        // コンベアの出口から落ちる土
        if sim.world.conveyor.flowing > 0
            && let Some(end) = belt.end()
        {
            let dir = belt.end_dir();
            for _ in 0..6 {
                let p = end + fx.ball() * Vec3::new(0.3, 0.12, 0.3) + dir * 0.2;
                let v = dir * 1.7 + fx.ball() * 0.3;
                let size = 0.03 + fx.r() * fx.r() * 0.2;
                let rock = (fx.r() * 4.0) as u8 % 4;
                fx.bit(p, v, size, rock);
            }
            if fx.r() < 0.12 {
                let ground = sim.ground(end + dir * 0.8);
                let p = Vec3::new(end.x, ground + 0.4, end.z) + dir * 0.8 + fx.ball() * 0.6;
                fx.puff(p, Vec3::Y * 0.3, 0.8, 3.0, 0.09, Vec3::new(0.42, 0.37, 0.3));
            }
        }
    }
    for Site(e) in events.read() {
        match *e {
            SimEvent::Warn { at } => {
                let c = from_g(at);
                let rock = kind_at(c + Vec3::Y * 0.5);
                for _ in 0..10 {
                    let p = c + fx.ball() * Vec3::new(1.2, 0.05, 1.2) - Vec3::Y * 0.15;
                    let size = 0.03 + fx.r() * 0.09;
                    fx.bit(p, Vec3::ZERO, size, rock);
                }
                for _ in 0..4 {
                    let p = c + fx.ball() * 0.9 - Vec3::Y * 0.3;
                    fx.puff(p, Vec3::NEG_Y * 0.7, 0.35, 2.4, 0.16, color(rock as usize));
                }
            }
            SimEvent::Collapse { at, volume } => {
                let c = from_g(at);
                let n = (volume as f32 / 1.6e6 * 14.0).clamp(20.0, 160.0) as u32;
                let rock = Rock::Fault as u8;
                for _ in 0..n {
                    let p = c + fx.ball() * Vec3::new(1.8, 0.6, 1.8);
                    let v = fx.ball() * 1.5;
                    let size = 0.08 + fx.r() * fx.r() * 0.45;
                    fx.bit(p, v, size, rock);
                }
                for _ in 0..24 {
                    let p = c + fx.ball() * 2.0 - Vec3::Y * 1.5;
                    let v = fx.ball() * Vec3::new(2.6, 0.7, 2.6);
                    fx.puff(p, v, 1.3, 6.5, 0.4, color(3));
                }
            }
            SimEvent::Opened { .. } => {}
        }
    }
    for crate::finish::Cue(s, at) in cues.read() {
        use crate::finish::Sfx;
        match s {
            Sfx::Breach(out) => {
                // 最後の壁が崩れ、岩のかけらが外へも中へも飛ぶ
                let d = out.dir();
                let rock = kind_at(*at);
                for k in 0..260 {
                    let p = *at + fx.ball() * Vec3::new(1.9, 1.9, 1.9) + Vec3::Y * 1.9;
                    let v = d * (fx.r() * 5.0 - 1.2) + fx.ball() * 1.6 + Vec3::Y * fx.r() * 1.2;
                    let size = 0.05 + fx.r() * fx.r() * if k < 40 { 0.62 } else { 0.26 };
                    fx.bit(p, v, size, rock);
                }
                for _ in 0..46 {
                    let p = *at + fx.ball() * 2.2 + Vec3::Y * 1.8;
                    let v = d * (0.6 + fx.r() * 3.2) + fx.ball() * 1.2;
                    let (size, life) = (1.0 + fx.r(), 5.0 + fx.r() * 4.0);
                    fx.puff(p, v, size, life, 0.42, color(rock as usize));
                }
                *gale = Some((*at, d, 9.0));
            }
            Sfx::Pop => {
                // 型枠の縁から、細かい粉がふっと落ちる
                for _ in 0..16 {
                    let a = fx.r() * std::f32::consts::PI;
                    let p = *at + Vec3::new(a.cos() * 2.6, a.sin() * 2.6 - 0.6, 0.0) + fx.ball() * 1.6;
                    fx.puff(p, Vec3::NEG_Y * 0.4, 0.3, 2.0, 0.10, Vec3::splat(0.62));
                }
            }
            Sfx::Drive => {
                for _ in 0..7 {
                    let v = fx.ball() * 0.7 + Vec3::Y * 0.4;
                    fx.puff(*at, v, 0.22, 1.3, 0.14, Vec3::new(0.45, 0.4, 0.33));
                }
            }
            _ => {}
        }
    }
    // 抜けた穴へ、坑内の粉じんが風に吸い出される
    if let Some((at, d, left)) = &mut *gale {
        *left -= dt;
        let k = (*left / 9.0).max(0.0);
        for _ in 0..steps {
            if fx.r() < 0.55 * k {
                let back = fx.r() * 16.0;
                let p = *at - *d * back + Vec3::Y * (0.6 + fx.r() * 3.8) + d.cross(Vec3::Y) * (fx.r() - 0.5) * 5.0;
                let v = *d * (3.5 + fx.r() * 3.0) * (0.4 + 0.6 * k);
                let (size, life) = (0.5 + fx.r() * 0.7, 2.6 + fx.r() * 2.0);
                fx.puff(p, v, size, life, 0.16, Vec3::new(0.5, 0.47, 0.42));
            }
        }
        if *left <= 0.0 {
            *gale = None;
        }
    }
}

/// ベルトの上を流れる土。カメラの近くだけに並べる。
fn belt_load(
    mut fx: ResMut<Fx>,
    belt: Res<Belt>,
    cams: Query<&Transform, (With<MainCamera>, Without<Mesh3d>)>,
    mut at: Query<(&mut Transform, &mut Visibility, &mut MeshMaterial3d<crate::props::PropMat>, &mut Mesh3d)>,
) {
    let fx = &mut *fx;
    let Some(eye) = cams.iter().next().map(|c| c.translation) else { return };
    let gap = 0.3;
    let near = belt.nearest(eye);
    let from = ((near - LOAD as f32 * gap / 2.0) / gap).floor() * gap;
    for (k, e) in fx.load.iter().enumerate() {
        let Ok((mut t, mut v, mut mat, mut mesh)) = at.get_mut(*e) else { continue };
        let s = from + k as f32 * gap + belt.travel() % gap;
        let id = ((s - belt.travel()) / gap).round() as i32;
        let h = (id.wrapping_mul(0x2545_F491) ^ 0x5bd1_e995) as u32;
        let u = |n: u32| (h.rotate_left(n) & 255) as f32 / 255.0;
        let on = belt.moving() > 0.02 && u(3) < 0.9;
        match belt.along(s).filter(|_| on) {
            Some((p, side)) => {
                *t = Transform::from_translation(p + side * (u(5) - 0.5) * 0.2 + Vec3::Y * 0.01)
                    .with_rotation(Quat::from_rotation_y(u(7) * std::f32::consts::TAU))
                    .with_scale(Vec3::splat((0.2 + u(9) * 0.07) * belt.moving()));
                let d = p.distance(eye);
                let lods = &fx.pile_lods[k % fx.pile_lods.len()];
                let want = &lods.iter().rev().find(|(_, min_d)| d >= *min_d).unwrap_or(&lods[0]).0;
                if mesh.0 != *want {
                    mesh.0 = want.clone();
                }
                let m = &fx.mats[h as usize % 4];
                if mat.0 != *m {
                    mat.0 = m.clone();
                }
                v.set_if_neq(Visibility::Inherited);
            }
            None => {
                v.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

fn bits(
    mut fx: ResMut<Fx>,
    sim: Res<Sim>,
    time: Res<Time>,
    mut at: Query<(&mut Transform, &mut Visibility, &mut MeshMaterial3d<crate::props::PropMat>)>,
) {
    let fx = &mut *fx;
    let dt = time.delta_secs().min(0.05);
    for (b, e) in fx.bits.iter_mut().zip(&fx.entities) {
        if b.life <= 0.0 {
            continue;
        }
        b.life -= dt;
        if !b.still {
            b.vel.y -= 9.8 * dt;
            b.pos += b.vel * dt;
            b.rot = Quat::from_scaled_axis(b.spin * dt) * b.rot;
            let g = sim.ground(b.pos + Vec3::Y * 0.4) + b.size * 0.3;
            if b.pos.y < g {
                b.pos.y = g;
                // 斜面では、低いほうへころがる
                let h = |x: f32, z: f32| sim.ground(b.pos + Vec3::new(x, 0.4, z));
                let down = Vec3::new(h(-0.25, 0.0) - h(0.25, 0.0), 0.0, h(0.0, -0.25) - h(0.0, 0.25)) * 2.0;
                b.still = b.vel.length() < 0.8 && down.length() < 0.6;
                b.vel = b.vel * Vec3::new(0.6, -0.22, 0.6) + down.clamp_length_max(1.0) * 0.5;
                b.spin *= 0.4;
            }
        }
        let Ok((mut t, mut v, mut m)) = at.get_mut(*e) else { continue };
        if b.life <= 0.0 {
            v.set_if_neq(Visibility::Hidden);
            continue;
        }
        *t = Transform { translation: b.pos, rotation: b.rot, scale: Vec3::splat(b.size * (b.life * 2.0).min(1.0)) };
        v.set_if_neq(Visibility::Inherited);
        let want = &fx.mats[b.rock as usize];
        if m.0 != *want {
            m.0 = want.clone();
        }
    }
}

fn puffs(
    mut fx: ResMut<Fx>,
    time: Res<Time>,
    cams: Query<&Transform, With<MainCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut shown: Local<bool>,
) {
    let fx = &mut *fx;
    let dt = time.delta_secs().min(0.05);
    for p in &mut fx.puffs {
        p.age += dt;
        p.pos += p.vel * dt;
        p.vel *= (-dt * if p.size < 0.2 { 0.2 } else { 1.1 }).exp();
        p.size += p.grow * dt * if p.max < 1.0 { 0.8 } else { 1.0 };
    }
    fx.puffs.retain(|p| p.age < p.max);
    let Some(cam) = cams.iter().next() else { return };
    if fx.puffs.is_empty() && !*shown {
        return;
    }
    *shown = !fx.puffs.is_empty();
    // 奥から順に重ねる
    fx.puffs.sort_by(|a, b| b.pos.distance_squared(cam.translation).total_cmp(&a.pos.distance_squared(cam.translation)));
    let (mut pos, mut nor, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    for p in &fx.puffs {
        let i = pos.len() as u32;
        let t = p.age / p.max;
        let a = p.alpha * (t * 8.0).min(1.0) * (1.0 - t) * (1.0 - t * 0.3);
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            pos.push((p.pos + (cam.right() * x + cam.up() * y) * p.size).to_array());
            nor.push(cam.back().to_array());
            uv.push([p.seed * 4.0 + 2.0 + x, (p.seed * 0.37).floor() * 4.0 + 2.0 + y]);
            col.push([p.color.x, p.color.y, p.color.z, a]);
        }
        idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    if pos.is_empty() {
        let _ = meshes.insert(&fx.mesh, empty());
        return;
    }
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx));
    let _ = meshes.insert(&fx.mesh, mesh);
}
