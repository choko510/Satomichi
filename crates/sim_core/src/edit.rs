//! 地形を変える命令。1人用でも、地形を変える方法はこれだけ。

use crate::shape::Shape;
use serde::{Deserialize, Serialize};

/// 掘った土の行き先。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Sink {
    /// 命令を出した重機のバケット
    Bucket,
    /// コンベアで坑外へ
    Conveyor,
    /// その場へ落とす（地中ならコンベアへ）
    Ground,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum EditKind {
    /// 掘る。`power` は速さ（256 = 標準の岩を毎刻み 1/8 マス）
    Dig { shape: Shape, power: u16, sink: Sink },
    /// バケットの土を落とす
    Dump { at: [i32; 3], radius: u16, amount: u32 },
    /// 排土板で押す。`at` は刃先の中央、`dir` は前（1024で正規化）
    Blade { at: [i32; 3], dir: [i16; 2], half_width: u16, grade: i16, cut: u16 },
    /// 踏み固める
    Compact { at: [i32; 2], dir: [i16; 2], half: [u16; 2], amount: u8 },
    /// 吹き付け
    Shotcrete { at: [i32; 3], radius: u16 },
    /// コンベアの出口
    Outlet { at: [i32; 3] },
    /// ベルトに残った土を、今の出口へ一度に落とす（ほかの現場へ移るとき）
    Flush,
    /// 舗装。`at` は仕上がり面の中央、`grade` は前方への勾配（1024 = 45°）
    Pave { at: [i32; 3], dir: [i16; 2], half: [u16; 2], grade: i16 },
}

/// 命令。誰が・いつ・何を。位置と向きはすべて整数に直してから入れる。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TerrainEdit {
    pub tick: u32,
    pub player: u8,
    pub machine: u8,
    pub seq: u16,
    pub kind: EditKind,
}

impl TerrainEdit {
    /// 位置と大きさが、あふれずに計算できる範囲か。通信で届いた、でたらめな命令を防ぐ。
    pub fn valid(&self) -> bool {
        /// 位置は ±2km、工具は 16m まで
        const FAR: u32 = 1 << 21;
        const BIG: u32 = 1 << 14;
        let at = |p: &[i32]| p.iter().all(|v| v.unsigned_abs() <= FAR);
        let size = |s: &[u16]| s.iter().map(|v| *v as u32).sum::<u32>() <= BIG;
        // 長さ 1024 の向き。わずかな丸めは見逃す
        let dir = |d: &[i16]| d.iter().all(|v| v.unsigned_abs() <= 1100);
        match &self.kind {
            EditKind::Dig { shape: s, .. } => {
                at(&s.center) && size(&[s.half[0], s.half[1], s.half[2], s.round]) && dir(&s.ax) && dir(&s.az)
            }
            EditKind::Dump { at: p, radius, .. } | EditKind::Shotcrete { at: p, radius } => at(p) && size(&[*radius]),
            EditKind::Outlet { at: p } => at(p),
            EditKind::Flush => true,
            EditKind::Blade { at: p, dir: d, half_width, grade, .. } => {
                at(p) && dir(d) && size(&[*half_width]) && grade.unsigned_abs() <= 4096
            }
            EditKind::Compact { at: p, dir: d, half, .. } => at(p) && dir(d) && size(half),
            EditKind::Pave { at: p, dir: d, half, grade } => {
                at(p) && dir(d) && size(half) && grade.unsigned_abs() <= 4096
            }
        }
    }

    /// 実行の順番。同じ刻みの中では、プレイヤー、重機、連番の順。
    pub fn order(&self) -> (u32, u8, u8, u16) {
        (self.tick, self.player, self.machine, self.seq)
    }
}
