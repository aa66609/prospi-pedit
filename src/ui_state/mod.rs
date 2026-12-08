//! 純 Rust 介面狀態機與搜尋正規化（無任何 GPUI 依賴，無頭測試與 GUI 共用）。

pub mod draft;
pub mod guard;
pub mod scan_state;
pub mod search;
pub mod write_tracker;

pub use draft::*;
pub use guard::*;
pub use scan_state::*;
pub use search::*;
pub use write_tracker::*;
