//! 假名正規化（片假名↔平假名、全形英數轉半形、去空白與小寫）與名冊篩選工具。

/// 將搜尋關鍵字或選手姓名正規化：
/// - 片假名 `ァ..=ヶ` (`U+30A1..=U+30F6`) 轉為對應平假名 `ぁ..=ゖ` (`U+3041..=U+3096`)
/// - 全形英數 `！..=～` (`U+FF01..=U+FF5E`) 轉半形並小寫
/// - 移除所有空白字元（支援「大谷翔平」命中「大谷 翔平」）
pub fn normalize_search_key(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_whitespace() || c == '\u{3000}' {
            continue;
        }
        let mapped = match c as u32 {
            0x30A1..=0x30F6 => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            0xFF01..=0xFF5E => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            _ => c,
        };
        for lc in mapped.to_lowercase() {
            out.push(lc);
        }
    }
    out
}

pub fn matches_player_query(name: &str, query: &str) -> bool {
    let q = normalize_search_key(query);
    if q.is_empty() {
        return true;
    }
    normalize_search_key(name).contains(&q)
}

/// 將 64-bit 位址格式化為 4 位一組易讀 hex（例如 `0x1F3A_45C0`）。
pub fn format_addr_hex(addr: usize) -> String {
    let raw = format!("{addr:X}");
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len() + raw.len() / 4 + 2);
    out.push_str("0x");
    for (i, &b) in bytes.iter().enumerate() {
        let rem = bytes.len() - i;
        if i > 0 && rem.is_multiple_of(4) {
            out.push('_');
        }
        out.push(b as char);
    }
    out
}
