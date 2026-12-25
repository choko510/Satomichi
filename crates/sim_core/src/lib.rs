//! 土と地形の計算（CPU版）。
//!
//! この箱は「正解の基準」。Bevy にも GPU にも依存せず、結果に関わる計算は整数だけで行う。
//! 地形を変える入口は [`World::step`] に渡す [`TerrainEdit`] だけ。

mod cache;
pub mod collapse;
pub mod edit;
pub mod flow;
pub mod geology;
pub mod noise;
pub mod pass;
pub mod save;
pub mod shape;
pub mod soil;
pub mod terrain;
pub mod units;
pub mod voxel;
pub mod world;
pub mod worldgen;

pub use edit::{EditKind, Sink, TerrainEdit};
pub use shape::Shape;
pub use soil::Kind;
pub use terrain::Terrain;
pub use units::*;
pub use world::{CollapseMode, Config, Ledger, SimEvent, World};
