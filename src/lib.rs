//! prospi 共用核心：行程記憶體存取、AOB 跨版本位址解析、選手物件解析、
//! 栄冠／明星模式資料操作、非阻塞背景引擎與無頭 UI 狀態機。
//!
//! 模組分層：
//! - [`core`]：Win32 記憶體存取（[`process`]）、AOB 解析（[`aob`]）、選手結構（[`player`]）、
//!   栄冠模式（[`koshien`]）與明星模式（[`star`]），嚴格採用純資料讀寫，無任何 `.xdata` 程式碼 patch。
//! - [`engine`]：非阻塞背景 Worker ＋ Command/Event Channel API（[`EngineHandle`]）。
//! - [`ui_state`]：純資料無頭 UI 狀態機（可離線單元測試）。
//! - [`ui`]：原生 Windows GPUI 桌面介面（需啟用 `gui` feature）。

pub mod core;
pub mod engine;
pub mod ui_state;
#[cfg(feature = "gui")]
pub mod ui;

#[cfg(test)]
mod tests;

// 公開子模組別名與扁平 re-export（同時相容 `prospi::player::*` 與 `prospi::*`）。
pub use core::{aob, diag, koshien, player, process, star};
pub use core::*;
pub use engine::*;
