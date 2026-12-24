//! 音はすべてその場で合成する。録音素材を使わないので、規約の心配がない。
//!
//! 1本の音の流れの中で、エンジン、掘削、水、風、虫、足音、崩落、合図をまぜる。
//! ゲーム側は [`Desk`] のつまみを毎フレーム書くだけ。

use crate::cavelight::CaveLight;
use crate::finish::{Cart, Cue, Phase, Sfx};
use crate::machines::{Kind, Machines};
use crate::player::{Local, Players, Site};
use crate::sim::Sim;
use crate::sky::{MainCamera, Sky};
use bevy::{
    audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source, Volume},
    prelude::*,
};
use sim_core::SimEvent;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering::Relaxed},
};
use std::time::Duration;

const RATE: f32 = 44_100.0;

/// つまみの番号。
#[derive(Clone, Copy)]
#[repr(usize)]
enum K {
    Engine,
    Rpm,
    Load,
    Drum,
    Spray,
    Drill,
    Belt,
    Water,
    Wind,
    Cicada,
    Dusk,
    Cave,
    Master,
    Muffle,
    /// 台車の車輪、流し込み、塗料、突き抜ける風
    Roll,
    Pour,
    Level,
    Paint,
    Gust,
    Open,
    // ここから下は「回数」。増えるたびに1回鳴る
    Step,
    Crack,
    Fall,
    Chime,
    Win,
    Click,
    Horn,
    Clunk,
    Pop,
    Relay,
    Count,
}
#[derive(Clone)]
pub struct Desk(Arc<[AtomicU32; K::Count as usize]>);
impl Desk {
    fn set(&self, k: K, v: f32) {
        self.0[k as usize].store(v.to_bits(), Relaxed);
    }
    /// 1回鳴らす。
    fn hit(&self, k: K) {
        self.0[k as usize].fetch_add(1, Relaxed);
    }
}

#[derive(Asset, TypePath)]
struct Mix(Desk);
#[derive(Resource)]
pub struct Sound {
    desk: Desk,
    pub volume: f32,
}
impl Sound {
    pub fn click(&self) {
        self.desk.hit(K::Click);
    }
}

impl Decodable for Mix {
    type Decoder = Synth;
    fn decoder(&self) -> Synth {
        Synth::new(self.0.clone())
    }
}

/// 状態変数フィルター。
#[derive(Clone, Copy, Default)]
struct Svf(f32, f32);
impl Svf {
    /// (低音, 帯域, 高音)。f² + 2fq < 4 でないと発散するので、高いほうは余裕をもって止める
    fn run(&mut self, x: f32, hz: f32, q: f32) -> (f32, f32, f32) {
        let f = 2.0 * (std::f32::consts::PI * hz.min(7000.0) / RATE).sin();
        let hi = x - self.0 - q * self.1;
        self.1 += f * hi;
        self.0 += f * self.1;
        (self.0, self.1, hi)
    }
}

/// はじいた弦の音（箏に近い）。
/// 音を作る途中でメモリを確保すると、音が途切れることがあるので、入れ物の大きさは決めておく。
struct Pluck {
    buf: [f32; Pluck::MAX],
    n: usize,
    i: usize,
    left: u32,
}
impl Pluck {
    /// いちばん低い音（約110Hz）の、波1つ分
    const MAX: usize = 400;
    fn new(hz: f32, gain: f32, rng: &mut u32) -> Self {
        let n = ((RATE / hz) as usize).clamp(2, Self::MAX);
        let mut last = 0.0;
        let mut buf = [0.0; Self::MAX];
        for v in &mut buf[..n] {
            last = last * 0.4 + noise(rng) * 0.6;
            *v = last * gain;
        }
        Self { buf, n, i: 0, left: (RATE * 4.0) as u32 }
    }
    fn next(&mut self) -> f32 {
        let j = (self.i + 1) % self.n;
        let v = self.buf[self.i];
        self.buf[self.i] = (v * 0.52 + self.buf[j] * 0.48) * 0.9968;
        self.i = j;
        self.left = self.left.saturating_sub(1);
        v
    }
}

fn noise(r: &mut u32) -> f32 {
    *r ^= *r << 13;
    *r ^= *r >> 17;
    *r ^= *r << 5;
    (*r as i32) as f32 / 2_147_483_648.0
}

pub struct Synth {
    desk: Desk,
    /// なめらかに追わせた、つまみの値
    k: [f32; K::Count as usize],
    /// 最後に見た「回数」
    seen: [Option<u32>; K::Count as usize],
    n: u64,
    rng: u32,
    phase: f32,
    f: [Svf; 20],
    /// 減っていく音の強さ：足音、ひび、崩落、クリック、警笛、石、金具、型枠が外れる音、継電器
    env: [f32; 9],
    stone: f32,
    plucks: Vec<Pluck>,
    queue: Vec<(u64, f32, f32)>,
    comb: [(Vec<f32>, usize, f32); 4],
    right: f32,
    side: bool,
    held: f32,
    bird: f32,
    bird_wait: f32,
    higurashi: f32,
    /// 高さの変わる音の、波の位置（0〜1）：エンジンの高音、ひぐらし2匹
    turn: [f32; 3],
    /// 型枠が外れる音の、波の位置
    pop: f32,
}

impl Synth {
    /// 一度に鳴らす弦の数
    const STRINGS: usize = 24;
    fn new(desk: Desk) -> Self {
        Self {
            desk,
            k: [0.0; K::Count as usize],
            seen: [None; K::Count as usize],
            n: 0,
            rng: 0x1234_5677,
            phase: 0.0,
            f: [Svf::default(); 20],
            env: [0.0; 9],
            stone: 900.0,
            plucks: Vec::with_capacity(Self::STRINGS),
            queue: Vec::with_capacity(64),
            comb: [1687, 2053, 2617, 3121].map(|n| (vec![0.0; n], 0, 0.0)),
            right: 0.0,
            side: false,
            held: 0.0,
            bird: -1.0,
            bird_wait: 6.0,
            higurashi: 0.0,
            turn: [0.0; 3],
            pop: 0.0,
        }
    }
    fn control(&mut self) {
        for i in 0..K::Count as usize {
            let v = self.desk.0[i].load(Relaxed);
            if i < K::Step as usize {
                self.k[i] += (f32::from_bits(v) - self.k[i]) * 0.02;
            } else if self.seen[i].replace(v).is_some_and(|o| o != v) {
                self.fire(i);
            }
        }
        let n = self.n;
        self.plucks.retain(|p| p.left > 0);
        for (_, hz, g) in self.queue.extract_if(.., |q| q.0 <= n) {
            if self.plucks.len() < Self::STRINGS {
                self.plucks.push(Pluck::new(hz, g, &mut self.rng));
            }
        }
        let dt = 64.0 / RATE;
        if self.bird >= 0.0 {
            self.bird += dt;
            if self.bird > 1.75 {
                self.bird = -1.0;
                self.bird_wait = 9.0 + noise(&mut self.rng).abs() * 22.0;
            }
        } else {
            self.bird_wait -= dt;
            if self.bird_wait < 0.0 {
                self.bird = 0.0;
            }
        }
        self.higurashi = (self.higurashi + dt / 6.5).fract();
    }
    fn fire(&mut self, i: usize) {
        let later = |s: f32| self.n + (s * RATE) as u64;
        match i {
            i if i == K::Step as usize => self.env[0] = 1.0,
            i if i == K::Crack as usize => self.env[1] = 1.0,
            i if i == K::Fall as usize => self.env[2] = 1.0,
            i if i == K::Click as usize => self.env[3] = 1.0,
            i if i == K::Horn as usize => self.env[4] = 1.0,
            i if i == K::Clunk as usize => self.env[6] = 1.0,
            i if i == K::Pop as usize => {
                (self.env[7], self.pop) = (1.0, 0.0);
                self.env[6] = 0.5;
            }
            i if i == K::Relay as usize => self.env[8] = 1.0,
            // 前の合図が鳴り終わっていなければ、重ねない
            i if (i == K::Chime as usize || i == K::Win as usize) && self.queue.len() > 24 => {}
            i if i == K::Chime as usize => {
                let q = [(later(0.0), 587.3, 0.3), (later(0.13), 880.0, 0.3)];
                self.queue.extend(q);
            }
            i if i == K::Win as usize => {
                // 陽音階（レ、ミ、ソ、ラ、シ）をゆっくり上がって戻る
                let notes = [293.7, 392.0, 440.0, 587.3, 659.3, 880.0, 784.0, 587.3, 440.0, 493.9, 587.3, 293.7];
                let q = std::array::from_fn::<_, 12, _>(|k| (later(k as f32 * 0.34), notes[k], 0.42));
                let low = [(later(0.0), 146.8, 0.4), (later(2.72), 196.0, 0.4), (later(3.74), 146.8, 0.5)];
                self.queue.extend(q);
                self.queue.extend(low);
            }
            _ => {}
        }
    }
    fn frame(&mut self) -> (f32, f32) {
        if self.n.is_multiple_of(64) {
            self.control();
        }
        self.n += 1;
        // 時間をそのまま f32 で掛けると、数分で波の位置が粗くなって音が濁る。1周の中の位置だけを使う
        let time = self.n as f64 / RATE as f64;
        let at = |hz: f64| (time * hz).fract() as f32;
        let k = self.k;
        let v = |i: K| k[i as usize];
        let w = noise(&mut self.rng);
        let w2 = noise(&mut self.rng);
        let tau = std::f32::consts::TAU;
        let osc = |hz: f64| (tau * at(hz)).sin();
        let mut near = 0.0; // 坑内で響く、近くの音
        let mut far = 0.0;

        // ディーゼルエンジン。爆発のたびに小さく鳴る音を重ねる
        if v(K::Engine) > 0.002 {
            let hz = 24.0 + v(K::Rpm) * 34.0 - v(K::Load) * 5.0;
            self.phase = (self.phase + hz / RATE).fract();
            let p = self.phase;
            let puff = (-p * 7.0).exp();
            let body = (tau * p).sin() + 0.6 * (tau * p * 2.0).sin() + 0.35 * (tau * p * 3.0 + 0.4).sin() + 0.2 * (tau * p * 6.0).sin();
            let raw = body * 0.34 + (w * 0.8 + 0.3) * puff * (0.5 + v(K::Load));
            let (lo, ..) = self.f[0].run(raw.tanh(), 260.0 + 700.0 * v(K::Rpm) + 500.0 * v(K::Load), 0.9);
            self.turn[0] = (self.turn[0] + (610.0 + 900.0 * v(K::Rpm)) / RATE).fract();
            let whine = (tau * self.turn[0]).sin() * 0.012 * v(K::Rpm);
            near += (lo * 0.62 + whine) * v(K::Engine);
        }
        // ドラムが岩を削る音
        if v(K::Drum) > 0.002 {
            let load = v(K::Load);
            let teeth = 0.55 + 0.45 * osc(31.0) * osc(7.3);
            let (_, low, _) = self.f[1].run(w, 190.0 + 60.0 * osc(2.1), 0.5);
            let (_, mid, _) = self.f[2].run(w2, 950.0 + 250.0 * osc(5.7), 0.7);
            near += (low * 0.9 + mid * 0.4) * teeth * v(K::Drum) * (0.12 + load * 1.1);
        }
        if v(K::Drill) > 0.002 {
            let p = at(27.0);
            let (_, b, _) = self.f[3].run(w * (-p * 9.0).exp(), 1500.0, 0.35);
            let (_, c, _) = self.f[4].run(if p < 0.02 { 1.0 } else { 0.0 }, 340.0, 0.2);
            near += (b * 0.8 + c * 0.7) * v(K::Drill);
        }
        if v(K::Spray) > 0.002 {
            let (_, b, h) = self.f[5].run(w, 3200.0, 0.8);
            near += (b * 0.25 + h * 0.10) * v(K::Spray) * (0.8 + 0.2 * osc(17.0));
        }
        if v(K::Belt) > 0.002 {
            let (_, b, _) = self.f[6].run(w, 420.0, 0.6);
            let tick = (-at(6.4) * 60.0).exp();
            near += (b * 0.1 + tick * w * 0.10) * v(K::Belt);
        }
        // 足音
        if self.env[0] > 0.001 {
            let (_, b, _) = self.f[7].run(w * self.env[0], 700.0, 0.7);
            near += b * 0.5;
            self.env[0] *= 0.9993;
        }
        // ひびと小石
        if self.env[1] > 0.001 {
            if w2 > 0.9993 {
                self.env[5] = 1.0;
                self.stone = 500.0 + (w + 1.0) * 1400.0;
            }
            self.env[1] *= 0.99997;
        }
        if self.env[5] > 0.001 {
            let (_, b, _) = self.f[8].run(w * self.env[5], self.stone, 0.12);
            near += b * 0.8;
            self.env[5] *= 0.996;
        }
        // 崩落の地鳴り
        if self.env[2] > 0.0005 {
            let (lo, b, _) = self.f[9].run(w, 90.0 + 260.0 * self.env[2], 0.6);
            near += (lo * 2.6 + b * 0.7) * self.env[2].sqrt();
            self.env[2] *= 0.99997;
            self.env[1] = self.env[1].max(self.env[2] * 0.9);
        }
        // 台車の車輪。ゴロゴロと、継ぎ目のコトン
        if v(K::Roll) > 0.002 {
            let (lo, b, _) = self.f[14].run(w, 150.0 + 60.0 * osc(3.3), 0.6);
            near += (lo * 0.7 + b * 0.45) * v(K::Roll);
        }
        // 流し込み。満ちるほど高くなる、とくとくという音
        if v(K::Pour) > 0.002 {
            let g = 0.55 + 0.45 * osc(5.3) * osc(2.1);
            let (_, b, _) = self.f[15].run(w, 170.0 + 520.0 * v(K::Level) + 60.0 * osc(6.1), 0.16);
            let (lo, ..) = self.f[16].run(w2, 90.0, 0.8);
            near += (b * 0.55 * g + lo * 1.2 + 0.05 * osc(50.0)) * v(K::Pour);
        }
        if v(K::Paint) > 0.002 {
            let (_, b, h) = self.f[17].run(w, 2400.0, 0.5);
            near += (b * 0.10 + h * 0.05) * v(K::Paint) * (0.8 + 0.2 * osc(9.0));
        }
        if v(K::Gust) > 0.002 {
            let (lo, b, _) = self.f[18].run(w2, 240.0 + 420.0 * v(K::Gust) + 80.0 * osc(0.7), 0.35);
            near += (lo * 0.35 + b * 0.5) * v(K::Gust);
        }
        // 金具がはまる、鉄の音
        if self.env[6] > 0.001 {
            let e = self.env[6];
            let ring = osc(212.0) * 0.5 + osc(387.0) * 0.32 + osc(911.0) * 0.16 * e;
            let (_, b, _) = self.f[19].run(w * e * e, 900.0, 0.5);
            near += (ring * e + b * 0.9) * 0.55;
            self.env[6] *= 0.99982;
        }
        // 型枠が「カポッ」と外れる。空洞の音が、すっと上がる
        if self.env[7] > 0.001 {
            let e = self.env[7];
            self.pop = (self.pop + (95.0 + 330.0 * (1.0 - e).powi(2)) / RATE).fract();
            near += ((tau * self.pop).sin() * e * 1.1 + (tau * self.pop * 2.0).sin() * e * e * 0.3) * (1.0 - (1.0 - e) * 0.2);
            self.env[7] *= 0.99965;
        }
        if self.env[8] > 0.001 {
            let e = self.env[8];
            near += (w * e * e * e * 0.35 + osc(1480.0) * e * e * 0.12 + osc(100.0) * e * 0.10) * 0.9;
            self.env[8] *= 0.9995;
        }
        // 水と風
        let (wl, wb, _) = self.f[10].run(w2, 900.0 + 300.0 * osc(0.31), 1.1);
        far += (wb * 0.5 + wl * 0.15) * v(K::Water);
        let gust = 0.6 + 0.4 * osc(0.071) * osc(0.113);
        let (wd, ..) = self.f[11].run(w, 330.0 + 260.0 * gust, 1.2);
        far += wd * v(K::Wind) * gust * 0.5;
        // 昼の蝉。うなりのある高い声が、遠くで寄せては返す
        if v(K::Cicada) > 0.002 {
            let swell = (0.5 + 0.5 * osc(1.0 / 7.7)) * (0.6 + 0.4 * osc(1.0 / 3.1));
            let am = 0.6 + 0.4 * osc(37.0);
            let (_, b, _) = self.f[12].run(w, 4300.0 + 250.0 * swell, 0.06);
            far += b * am * swell * 0.05 * v(K::Cicada);
        }
        // 夕方のひぐらし。カナカナと下がりながら速くなる
        if v(K::Dusk) > 0.002 {
            for (k, (off, pan)) in [(0.0, 1.0), (0.43, 0.55)].into_iter().enumerate() {
                let u = (self.higurashi + off).fract();
                if u < 0.62 {
                    let s = u / 0.62;
                    let beat = ((s * 4.0 + s * s * 1.5) * 6.0).fract();
                    let env = (beat * 12.0).min(1.0) * (-beat * 3.2).exp() * (s * 5.0).min(1.0) * (1.0 - s);
                    let w = &mut self.turn[1 + k];
                    *w = (*w + (4050.0 - 130.0 * s - 90.0 * off) / RATE).fract();
                    far += (tau * *w).sin() * env * 0.035 * pan * v(K::Dusk);
                }
            }
        }
        // うぐいす
        if self.bird >= 0.0 && v(K::Cicada) > 0.02 {
            let b = self.bird + (self.n % 64) as f32 / RATE;
            let (hz, a) = if b < 0.95 {
                (1310.0, (b * 1.6).min(1.0) * (1.0 - ((b - 0.8) * 7.0).clamp(0.0, 1.0)))
            } else if b < 1.12 {
                (1900.0 + (b - 0.95) * 5200.0, 1.0)
            } else if b < 1.3 {
                (3100.0 - (b - 1.12) * 5000.0, 0.9)
            } else {
                (1700.0 + (b - 1.3) * 600.0, (1.0 - (b - 1.3) / 0.3).clamp(0.0, 1.0))
            };
            self.right = (self.right + hz / RATE).fract();
            far += (tau * self.right).sin() * a * 0.022 * v(K::Cicada);
        }
        // 坑内の響き
        let cave = v(K::Cave);
        let mut wet = [0.0f32; 2];
        for (i, (buf, at, lp)) in self.comb.iter_mut().enumerate() {
            let o = buf[*at];
            *lp += (o - *lp) * 0.32;
            buf[*at] = near * 0.22 + *lp * (0.62 + cave * 0.22);
            *at = (*at + 1) % buf.len();
            wet[i & 1] += o;
        }
        // 山が抜けていれば、向こう側の音も坑内に届く
        let far = far * (1.0 - cave * (0.93 - 0.3 * v(K::Open)));
        let mut ui = 0.0;
        for p in &mut self.plucks {
            ui += p.next();
        }
        if self.env[3] > 0.001 {
            ui += osc(1250.0) * self.env[3] * 0.10;
            self.env[3] *= 0.9965;
        }
        if self.env[4] > 0.001 {
            ui += (osc(415.0) + osc(523.0)).tanh() * 0.10 * (self.env[4] * 6.0).min(1.0);
            self.env[4] *= 0.99992;
        }
        let m = v(K::Master);
        let muffle = v(K::Muffle);
        let (soft, ..) = self.f[13].run(near + far, 900.0 + (1.0 - muffle) * 8000.0, 1.0);
        let dry = (near + far) * (1.0 - muffle) + soft * muffle;
        let out = |x: f32| ((dry * 0.8 + x * (0.15 + cave * 0.75) + ui) * m).tanh();
        (out(wet[0]), out(wet[1]))
    }
}

impl Iterator for Synth {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        // 左右を交互に返す
        self.side = !self.side;
        if self.side {
            let (l, r) = self.frame();
            self.held = r;
            Some(l)
        } else {
            Some(self.held)
        }
    }
}
impl Source for Synth {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).expect("2")
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE as u32).expect("44100")
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

pub struct SoundPlugin;
impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        let desk = Desk(Arc::new(std::array::from_fn(|_| AtomicU32::new(0f32.to_bits()))));
        app.add_audio_source::<Mix>()
            .insert_resource(Sound { desk, volume: 0.7 })
            .add_systems(Startup, |mut c: Commands, s: Res<Sound>, mut a: ResMut<Assets<Mix>>| {
                c.spawn((
                    AudioPlayer(a.add(Mix(s.desk.clone()))),
                    PlaybackSettings { volume: Volume::Linear(0.8), ..PlaybackSettings::LOOP },
                ));
            })
            .add_systems(Update, listen);
    }
}

#[allow(clippy::too_many_arguments)]
fn listen(
    s: Res<Sound>,
    sim: Option<Res<Sim>>,
    machines: Res<Machines>,
    players: Res<Players>,
    local: Res<Local>,
    cave: Res<CaveLight>,
    sky: Res<Sky>,
    mission: Res<crate::mission::Mission>,
    cams: Query<&Transform, With<MainCamera>>,
    (mut events, mut cues): (MessageReader<Site>, MessageReader<Cue>),
    time: Res<Time>,
    mut gust: bevy::prelude::Local<f32>,
    mut walked: Local2,
) {
    let d = &s.desk;
    let (Some(sim), Some(eye)) = (sim, cams.iter().next().map(|t| t.translation)) else {
        d.set(K::Master, s.volume);
        return;
    };
    let quiet = if sim.paused { 0.35 } else { 1.0 };
    d.set(K::Master, s.volume * quiet);
    let fresh = walked.2.replace(sim.epoch) != Some(sim.epoch);
    let me = players.0.iter().find(|p| p.id == local.id);
    let on = me.and_then(|p| p.on);
    let inside = on.and_then(|i| machines.0.get(i)).is_some_and(|m| me.is_some_and(|p| !p.outside[m.kind as usize]));
    // いちばんよく聞こえる重機
    let mut top = (0.0f32, None);
    for m in &machines.0 {
        if m.driver.is_some() {
            let g = 1.0 / (1.0 + (m.pose.pos.distance(eye) / 7.0).powi(2));
            if g > top.0 {
                top = (g, Some(m));
            }
        }
    }
    let (g, m) = top;
    d.set(K::Engine, g);
    let closed = inside && m.is_some_and(|m| matches!(m.kind, Kind::Shovel | Kind::Dozer | Kind::Truck));
    d.set(K::Muffle, if closed { 0.75 } else { 0.0 });
    if let Some(m) = m {
        d.set(K::Rpm, (m.speed.abs() / if m.kind == Kind::Truck { 17.0 } else { 4.0 } + m.working * 0.55).min(1.0));
        d.set(K::Load, m.load);
        let grind = match m.kind {
            Kind::Digger => 1.0,
            Kind::Shovel => 0.45,
            Kind::Dozer => 0.5,
            Kind::Paver => 0.2,
            Kind::Lift => 0.04,
            Kind::Roller => 0.42,
            Kind::Truck => 0.0,
        };
        d.set(K::Drum, m.working * g * grind);
        d.set(K::Spray, if m.spraying.is_some() { g } else { 0.0 });
    } else {
        for k in [K::Load, K::Drum, K::Spray] {
            d.set(k, 0.0);
        }
    }
    if let Some(p) = me.filter(|p| p.on.is_none()) {
        d.set(K::Drill, if p.tool == crate::player::Tool::Drill { p.working } else { 0.0 });
        if p.spraying.is_some() {
            d.set(K::Spray, 0.7);
        }
        if fresh {
            walked.0 = p.walked;
        }
        if (p.walked / 0.78).floor() != (walked.0 / 0.78).floor() {
            d.hit(K::Step);
        }
        walked.0 = p.walked;
    } else {
        d.set(K::Drill, 0.0);
    }
    let belt = sim.world.conveyor.outlet.map_or(0.0, |_| if sim.world.conveyor.queue > 0 { 0.6 } else { 0.0 });
    d.set(K::Belt, belt);
    // 川までの距離
    let q = |v: i64| v as f32 / 1024.0;
    let river = sim
        .feat
        .river
        .iter()
        .step_by(3)
        .chain(sim.feat.stream.iter().step_by(3))
        .map(|r| Vec3::new(q(r[0]), r[2] as f32 / 1e5, q(r[1])).distance(eye))
        // 用水路はずっと静か
        .chain(sim.feat.canals.iter().flat_map(|c| c.points.iter()).map(|r| Vec3::new(q(r[0]), r[2] as f32 / 1e5, q(r[1])).distance(eye) + 14.0))
        .fold(400.0f32, f32::min);
    d.set(K::Water, 0.55 / (1.0 + (river / 16.0).powi(2)) + 0.02);
    let day = crate::cavelight::smooth(-0.02, 0.2, crate::sky::sun_direction(sky.hour).y);
    d.set(K::Wind, 0.10 + sky.rain * 0.3);
    d.set(K::Cicada, day * (1.0 - sky.rain));
    d.set(K::Dusk, if (4.3..6.2).contains(&sky.hour) || (16.8..19.6).contains(&sky.hour) { 1.0 } else { 0.0 });
    // 仕上げの作業
    let form = mission.fin.form;
    let far = crate::finish::at(&mission.fin.road, form.s).map_or(99.0, |q| q.p.distance(eye));
    let g = 1.0 / (1.0 + (far / 9.0).powi(2));
    d.set(K::Roll, (form.v.abs() / 2.4).min(1.0) * g * 0.8);
    let pour = form.phase == Phase::Pour && players.0.iter().any(|p| p.push == Some(Cart::Form) && p.input.primary);
    d.set(K::Pour, if pour { g } else { 0.0 });
    d.set(K::Level, form.fill());
    d.set(K::Paint, if mission.fin.painting.is_some() { 0.8 } else { 0.0 });
    *gust *= (-time.delta_secs() * 0.28).exp();
    for Cue(s, p) in cues.read() {
        let near = p.distance(eye) < 60.0;
        match s {
            Sfx::Clunk | Sfx::Drive if near => d.hit(K::Clunk),
            Sfx::Full if near => {
                d.hit(K::Clunk);
                d.hit(K::Relay);
            }
            Sfx::Pop if near => d.hit(K::Pop),
            Sfx::Fit | Sfx::Relay if near => d.hit(K::Relay),
            Sfx::Drop if near => {
                d.hit(K::Crack);
                d.hit(K::Fall);
            }
            Sfx::Breach(_) => {
                d.hit(K::Fall);
                *gust = 1.0;
            }
            _ => {}
        }
    }
    d.set(K::Gust, *gust);
    d.set(K::Open, if mission.did(crate::mission::Stage::Through) { 1.0 } else { 0.0 });
    d.set(K::Cave, 1.0 - crate::cavelight::smooth(0.15, 0.9, cave.sample(eye).w));
    for Site(e) in events.read() {
        match e {
            SimEvent::Warn { .. } => d.hit(K::Crack),
            SimEvent::Collapse { .. } => d.hit(K::Fall),
            SimEvent::Opened { .. } => {}
        }
    }
    // 作業を1つ終えるたびに鳴る。バスが動き出すときは警笛も
    let n = mission.done.len() * 2 + usize::from(mission.bus > 0.0) + mission.now * 1000;
    if n != walked.1 {
        if !fresh && n > walked.1 && n / 1000 == walked.1 / 1000 {
            d.hit(if mission.stage == crate::mission::Stage::Done { K::Win } else { K::Chime });
            if mission.bus > 0.0 && mission.stage == crate::mission::Stage::Bus {
                d.hit(K::Horn);
            }
        }
        walked.1 = n;
    }
}
/// 鳴らし終えた足音の距離と、作業の進み。読み込みで世界が替わったら、鳴らさずに合わせ直す
type Local2<'s> = bevy::prelude::Local<'s, (f32, usize, Option<u32>)>;
