//! GPUI 桌面介面模組（僅於 `feature = "gui"` 啟用）。

pub mod app;
pub mod bridge;
pub mod dock;
pub mod masthead;
pub mod roster;
pub mod tabs;
pub mod theme;
pub mod topbar;
pub mod widgets;

pub use app::{bind_app_keys, PeditApp};
pub use bridge::UiBridge;
pub use theme::{apply_prospi_theme, WINDOW_DEFAULT_H, WINDOW_DEFAULT_W, WINDOW_MIN_H, WINDOW_MIN_W};
