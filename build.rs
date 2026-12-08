//! Windows GUI 建置腳本：嵌入自訂棒球計分板圖示 (`assets/pedit.ico`) 與檔案版本資訊。
//!
//! 零外部建置相依：直接呼叫 Windows SDK `rc.exe` 編譯 `.res` 並以
//! `cargo:rustc-link-arg-bin=pedit=...` 僅連結至 `pedit.exe`，完全不影響無頭函式庫與測試。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/pedit.ico");
    println!("cargo:rerun-if-env-changed=RC_PATH");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let gui_enabled = env::var_os("CARGO_FEATURE_GUI").is_some();
    if target_os != "windows" || !gui_enabled {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico_path = manifest_dir.join("assets").join("pedit.ico");
    if !ico_path.is_file() {
        panic!("找不到應用程式圖示：{}", ico_path.display());
    }

    let rc_exe = find_rc_exe().expect(
        "找不到 Windows SDK rc.exe（請安裝 Windows 10/11 SDK 或設定 RC_PATH 環境變數）",
    );

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_file = out_dir.join("pedit.rc");
    let res_file = out_dir.join("pedit.res");

    let ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.3.0".to_string());
    let nums: Vec<u16> = ver
        .split('.')
        .take(3)
        .map(|s| s.parse::<u16>().unwrap_or(0))
        .collect();
    let (maj, min, pat) = (
        nums.first().copied().unwrap_or(0),
        nums.get(1).copied().unwrap_or(3),
        nums.get(2).copied().unwrap_or(0),
    );

    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_src = format!(
        r#"1 ICON "{ico_escaped}"

1 VERSIONINFO
FILEVERSION {maj},{min},{pat},0
PRODUCTVERSION {maj},{min},{pat},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040404b0"
        BEGIN
            VALUE "FileDescription", "eBaseball PRO SPIRIT 單機選手編輯器"
            VALUE "FileVersion", "{ver}"
            VALUE "InternalName", "pedit"
            VALUE "OriginalFilename", "pedit.exe"
            VALUE "ProductName", "prospi 選手編輯器"
            VALUE "ProductVersion", "{ver}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0404, 1200
    END
END
"#
    );

    // 以 UTF-8 BOM 寫入，搭配 rc.exe /c 65001 確保繁體中文字串正確編碼進 VERSIONINFO
    let mut rc_bytes = vec![0xEFu8, 0xBB, 0xBF];
    rc_bytes.extend_from_slice(rc_src.as_bytes());
    fs::write(&rc_file, &rc_bytes).expect("無法寫入 pedit.rc");

    let status = Command::new(&rc_exe)
        .args(["/nologo", "/c", "65001", "/fo"])
        .arg(&res_file)
        .arg(&rc_file)
        .status()
        .unwrap_or_else(|e| panic!("無法執行 {}：{e}", rc_exe.display()));
    if !status.success() {
        panic!("rc.exe 編譯資源檔失敗（exit={status}）");
    }

    println!("cargo:rustc-link-arg-bin=pedit={}", res_file.display());
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(explicit) = env::var("RC_PATH") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(fxc) = env::var("GPUI_FXC_PATH") {
        let p = Path::new(&fxc).with_file_name("rc.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let cand = dir.join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let kits_root = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(kits_root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    for ver_dir in versions.into_iter().rev() {
        let cand = ver_dir.join("x64").join("rc.exe");
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}
