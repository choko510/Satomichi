//! 工具の形。角の丸い箱ひとつで、球、円柱に近いカプセル、箱をすべて表す。

use crate::units::*;
use serde::{Deserialize, Serialize};

/// 向きの単位（1.0 = 1024）。
pub const AXIS: i32 = 1024;

/// 角の丸い箱。長さはすべて g単位、軸は 1024 で正規化した整数。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Shape {
    pub center: [i32; 3],
    /// 形の x 軸と z 軸の向き。y 軸は外積で求める
    pub ax: [i16; 3],
    pub az: [i16; 3],
    pub half: [u16; 3],
    pub round: u16,
}

impl Shape {
    pub fn sphere(center: [i32; 3], r: u16) -> Self {
        Self { center, ax: [1024, 0, 0], az: [0, 0, 1024], half: [0; 3], round: r }
    }

    #[inline]
    pub fn ay(&self) -> [i32; 3] {
        let (x, z) = (self.ax.map(i32::from), self.az.map(i32::from));
        [
            (z[1] * x[2] - z[2] * x[1]) >> 10,
            (z[2] * x[0] - z[0] * x[2]) >> 10,
            (z[0] * x[1] - z[1] * x[0]) >> 10,
        ]
    }

    /// 形の外接球の半径（g単位）。
    pub fn reach(&self) -> i32 {
        let h = self.half.map(|v| v as u32);
        isqrt(h[0] * h[0] + h[1] * h[1] + h[2] * h[2]) as i32 + self.round as i32 + 1
    }

    /// 面までの距離（g単位、内側が負）。`p` は中心からの差で、各成分は ±16384 以内。
    #[inline]
    pub fn sdf(&self, p: [i32; 3], ay: [i32; 3]) -> i32 {
        let dot = |a: [i32; 3]| ((p[0] * a[0] + p[1] * a[1] + p[2] * a[2]) >> 10).abs();
        let q = [
            dot(self.ax.map(i32::from)) - self.half[0] as i32,
            dot(ay) - self.half[1] as i32,
            dot(self.az.map(i32::from)) - self.half[2] as i32,
        ];
        let o = q.map(|v| v.max(0) as u32);
        let out = isqrt(o[0] * o[0] + o[1] * o[1] + o[2] * o[2]) as i32;
        out + q[0].max(q[1]).max(q[2]).min(0) - self.round as i32
    }
}
