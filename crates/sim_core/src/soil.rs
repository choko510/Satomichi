//! 地表をおおう土の種類と、整数の安息角の表。

/// 土の種類。番号はGPUとシェーダーでも使う。
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum Kind {
    /// 根の張った森の表土。掘られたり流れたりすると `Dirt` になる
    Forest = 0,
    /// 草地
    Grass = 1,
    /// 掘り返した土
    Dirt = 2,
    /// ずり（掘った岩）
    Muck = 3,
    /// 敷砂利
    Gravel = 4,
    /// 泥・粘土
    Clay = 5,
    /// 川砂・川石
    River = 6,
    /// 舗装
    Asphalt = 7,
}

pub const KINDS: usize = 8;

impl Kind {
    pub const ALL: [Kind; KINDS] = [
        Kind::Forest, Kind::Grass, Kind::Dirt, Kind::Muck,
        Kind::Gravel, Kind::Clay, Kind::River, Kind::Asphalt,
    ];
    #[inline]
    pub fn from_u8(v: u8) -> Kind {
        Self::ALL[(v as usize).min(KINDS - 1)]
    }
}

/// 隣のマス（25cm先）との高さの差の限界。0.01mm単位。
/// 25000 × tan(安息角)。森と草地は根が土を押さえる。
pub const REPOSE: [i32; KINDS] = [
    43_300, // 森 60°
    35_700, // 草地 55°
    16_860, // 土 34°
    19_530, // ずり 38°
    18_160, // 砂利 36°
    11_650, // 泥 25°
    16_230, // 川砂 33°
    250_000, // 舗装は流れない
];

/// 斜め方向（√2倍の距離）の限界。
pub const REPOSE_DIAG: [i32; KINDS] = {
    let mut t = [0; KINDS];
    let mut i = 0;
    while i < KINDS {
        t[i] = REPOSE[i] / 64 * 90; // 90/64 = 1.406。√2 をこえないので角度は必ず表以下になる
        i += 1;
    }
    t
};

/// 流れた後の種類。根の張った土は、動くとただの土になる。
pub const LOOSENED: [u8; KINDS] = [2, 2, 2, 3, 4, 5, 6, 3];

/// マスの属性を1つの u32 に詰める（GPUと同じ並び）。
#[inline]
pub const fn pack(kind: u8, moisture: u8, compaction: u8, fresh: u8) -> u32 {
    kind as u32 | (moisture as u32) << 8 | (compaction as u32) << 16 | (fresh as u32) << 24
}
#[inline]
pub const fn kind_of(m: u32) -> u8 {
    m as u8
}
#[inline]
pub const fn moisture_of(m: u32) -> u8 {
    (m >> 8) as u8
}
#[inline]
pub const fn compaction_of(m: u32) -> u8 {
    (m >> 16) as u8
}
#[inline]
pub const fn fresh_of(m: u32) -> u8 {
    (m >> 24) as u8
}
