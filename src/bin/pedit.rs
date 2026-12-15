//! pedit —— eBaseball PRO SPIRIT 選手編輯器（原生 Windows GPUI 桌面應用）。
//!
//! 所有行程記憶體讀寫皆由背景 Worker（`prospi::EngineHandle`）非阻塞執行，
//! 主執行緒僅負責渲染與事件分派；視窗關閉或應用程式退出時同步還原 `.debug` 招募表。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui_kit::{
    px, size, AppContext as _, Bounds, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions,
};
use prospi::ui::{
    apply_prospi_theme, bind_app_keys, PeditApp, UiBridge, WINDOW_DEFAULT_H, WINDOW_DEFAULT_W,
    WINDOW_MIN_H, WINDOW_MIN_W,
};

fn main() {
    prospi::diag::init_diag_log();
    prospi::diag::install_panic_hook();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            apply_prospi_theme(cx);
            bind_app_keys(cx);

            let bounds = Bounds::centered(
                None,
                size(px(WINDOW_DEFAULT_W), px(WINDOW_DEFAULT_H)),
                cx,
            );
            let opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(WINDOW_MIN_W), px(WINDOW_MIN_H))),
                titlebar: Some(TitlebarOptions {
                    title: Some("prospi 選手編輯器".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            gpui_kit::open_window(opts, cx, |window, cx| {
                #[cfg(target_os = "windows")]
                win_icon::apply_current_thread_window_icon();

                let app = cx.new(|cx| PeditApp::new(window, cx));
                let shutdown_win = app.read(cx).shutdown_handle();
                let shutdown_quit = shutdown_win.clone();

                window.on_window_should_close(cx, move |_window, cx| {
                    UiBridge::shutdown_sync(&shutdown_win);
                    prospi::diag::flush_diag_log();
                    cx.quit();
                    true
                });

                cx.on_app_quit(move |_| {
                    let h = shutdown_quit.clone();
                    async move {
                        UiBridge::shutdown_sync(&h);
                        prospi::diag::flush_diag_log();
                    }
                })
                .detach();

                app
            })
            .detach_and_log_err(cx);
        });
}

/// 將內嵌於執行檔資源 ID `1`（`assets/pedit.ico`）的多解析度圖示套用至目前執行緒的視窗標題列與工作列。
#[cfg(target_os = "windows")]
#[allow(clippy::upper_case_acronyms)]
mod win_icon {
    use std::ffi::c_void;

    type HANDLE = *mut c_void;
    type HWND = *mut c_void;
    type BOOL = i32;
    type LPARAM = isize;
    type WPARAM = usize;

    const IMAGE_ICON: u32 = 1;
    const LR_DEFAULTCOLOR: u32 = 0x0000;
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: WPARAM = 0;
    const ICON_BIG: WPARAM = 1;
    const SM_CXICON: i32 = 11;
    const SM_CYICON: i32 = 12;
    const SM_CXSMICON: i32 = 49;
    const SM_CYSMICON: i32 = 50;

    #[repr(C)]
    struct Icons {
        small: HANDLE,
        big: HANDLE,
    }

    extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> HANDLE;
        fn GetCurrentThreadId() -> u32;
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn LoadImageW(
            h_inst: HANDLE,
            name: *const u16,
            r#type: u32,
            cx: i32,
            cy: i32,
            fu_load: u32,
        ) -> HANDLE;
        fn EnumThreadWindows(
            dw_thread_id: u32,
            lpfn: extern "system" fn(HWND, LPARAM) -> BOOL,
            lparam: LPARAM,
        ) -> BOOL;
        fn SendMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize;
    }

    extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let icons = &*(lparam as *const Icons);
            if !icons.big.is_null() {
                SendMessageW(hwnd, WM_SETICON, ICON_BIG, icons.big as LPARAM);
            }
            if !icons.small.is_null() {
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL, icons.small as LPARAM);
            }
        }
        1
    }

    pub fn apply_current_thread_window_icon() {
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            if hinst.is_null() {
                return;
            }
            let res_id = std::ptr::without_provenance::<u16>(1);
            let big = LoadImageW(
                hinst,
                res_id,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXICON).max(32),
                GetSystemMetrics(SM_CYICON).max(32),
                LR_DEFAULTCOLOR,
            );
            let small = LoadImageW(
                hinst,
                res_id,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON).max(16),
                GetSystemMetrics(SM_CYSMICON).max(16),
                LR_DEFAULTCOLOR,
            );
            if big.is_null() && small.is_null() {
                return;
            }
            let icons = Icons { small, big };
            EnumThreadWindows(
                GetCurrentThreadId(),
                enum_proc,
                (&icons as *const Icons) as LPARAM,
            );
        }
    }
}
