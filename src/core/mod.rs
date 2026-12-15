//! 核心領域層：Win32 行程記憶體存取、AOB 跨版本位址解析、選手結構與栄冠／明星模式資料操作。
//!
//! 嚴格遵守純資料讀寫原則：不含任何 `.xdata` 程式碼段 patch 或 inline hook。

pub mod aob;
pub mod diag;
pub mod koshien;
pub mod player;
pub mod process;
pub mod star;

pub use aob::*;
pub use diag::*;
pub use koshien::*;
pub use player::*;
pub use process::*;
pub use star::*;
