//! 純離線單元測試（涵蓋 AOB 解析、PE 區段驗證、選手編解碼、成長公式、引擎協定與無頭 UI 狀態機）。

use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

// ── 1. AOB 唯一性、跨 chunk 邊界與 RIP / CALL→LEA 解析測試

#[test]
fn aob_pattern_parse_and_unique_match() {
    let pat = Pattern::parse("48 8B 05 ?? ?? ?? ?? 48 85 C0").expect("應成功解析");
    assert_eq!(pat.len(), 10);
    assert!(Pattern::parse("").is_err());
    assert!(Pattern::parse("ZZ").is_err());
    assert!(Pattern::parse("123").is_err());
    assert!(Pattern::parse("+1 00").is_err());
    assert!(Pattern::parse("?? ??").is_err());

    let lead = Pattern::parse("? ?? 88 04 39").expect("前導萬用應合法");
    assert_eq!(lead.find_unique(&[0x11, 0x22, 0x88, 0x04, 0x39]), Some(0));
    assert!(!lead.matches_at(&[0x11, 0x22, 0x88, 0x04, 0x39], usize::MAX));

    for (name, pat_str, off) in [
        ("KOSHIEN_GETTER_AOB", KOSHIEN_GETTER_AOB, 0),
        ("KOSHIEN_GETTER_LEGACY_AOB", KOSHIEN_GETTER_LEGACY_AOB, 0),
        ("STAR_GLOBALS_AOB", STAR_GLOBALS_AOB, STAR_GLOBALS_USE_PTR_OFF),
        ("SHARED_ITEMS_CALLER_AOB", SHARED_ITEMS_CALLER_AOB, 0),
        ("SHARED_ITEMS_LEA_AOB", SHARED_ITEMS_LEA_AOB, 0),
        ("RECRUIT_RATE_TABLES_AOB_BASE", RECRUIT_RATE_TABLES_AOB, RECRUIT_RATE_BASE_INSN_OFF),
        ("RECRUIT_RATE_TABLES_AOB_BONUS", RECRUIT_RATE_TABLES_AOB, RECRUIT_RATE_BONUS_INSN_OFF),
    ] {
        let p = Pattern::parse(pat_str).unwrap_or_else(|e| panic!("{name} 解析失敗: {e}"));
        assert!(off < p.len(), "{name} offset {off} >= len {}", p.len());
    }

    let mut buf = vec![0x90u8; 64];
    let insn: [u8; 10] = [0x48, 0x8B, 0x05, 0x11, 0x22, 0x33, 0x44, 0x48, 0x85, 0xC0];
    buf[12..22].copy_from_slice(&insn);
    assert_eq!(pat.find_first(&buf), Some(12));
    assert_eq!(pat.find_unique(&buf), Some(12));
    buf[40..50].copy_from_slice(&insn);
    assert_eq!(pat.find_all(&buf), vec![12, 40]);
    assert_eq!(pat.find_unique(&buf), None);

    // 跨 chunk 邊界、pat.len() > chunk_size、chunk_size == 0 與空輸入測試
    let rep_pat = Pattern::parse("AA AA").unwrap();
    let hay = [0x00, 0xAA, 0xAA, 0xAA, 0xAA, 0x00, 0xAA, 0xAA];
    assert_eq!(scan_chunked_all(&hay, &rep_pat, 3), vec![1, 2, 3, 6]);
    assert_eq!(scan_chunked_all(&hay, &rep_pat, 2), vec![1, 2, 3, 6]);
    assert_eq!(scan_chunked_all(&hay, &rep_pat, 1), vec![1, 2, 3, 6]);
    assert!(scan_chunked_all(&hay, &rep_pat, 0).is_empty());
    assert!(scan_chunked_all(&[], &rep_pat, 4).is_empty());
    let long_pat = Pattern::parse("AA AA AA AA").unwrap();
    assert_eq!(scan_chunked_all(&hay, &long_pat, 2), vec![1]);
}

#[test]
fn aob_rip_resolution_matches_2026_11_12_koshien_and_star_layouts() {
    let koshien_bytes: [u8; 21] = [
        0x48, 0x8B, 0x05, 0x41, 0x43, 0x4D, 0x0E,
        0x48, 0x85, 0xC0,
        0x75, 0x05,
        0x48, 0x83, 0xC4, 0x28,
        0xC3,
        0x48, 0x8B, 0x40, 0x70,
    ];
    let pat_k = Pattern::parse(KOSHIEN_GETTER_AOB).unwrap();
    assert_eq!(pat_k.find_unique(&koshien_bytes), Some(0));
    let k_target = resolve_rip_mov_or_lea(0x145CF0220, &koshien_bytes, 0).unwrap();
    assert_eq!(k_target - 0x140000000, KOSHIEN_STATIC);
    assert_eq!(k_target, 0x1541C4568);

    let neg_disp: i32 = -0x100;
    let mut neg_buf = [0x48, 0x8D, 0x05, 0, 0, 0, 0];
    neg_buf[3..7].copy_from_slice(&neg_disp.to_le_bytes());
    assert_eq!(
        resolve_rip_mov_or_lea(0x140010000, &neg_buf, 0),
        Some(0x140010000 + 7 - 0x100)
    );
    assert_eq!(resolve_rip_mov_or_lea(0x10, &neg_buf, 0), None);
    assert_eq!(resolve_rip_mov_or_lea(0x140010000, &neg_buf[..5], 0), None);
    assert_eq!(resolve_call_rel32(0x140010000, &neg_buf, 0), None);

    let star_bytes: [u8; 56] = [
        0x48, 0x8B, 0x05, 0xC1, 0x50, 0x51, 0x0E,
        0x48, 0x89, 0x05, 0x62, 0xB6, 0x4E, 0x14,
        0x48, 0x8B, 0x88, 0x20, 0x06, 0x00, 0x00,
        0x48, 0x89, 0x0D, 0x5C, 0xB6, 0x4E, 0x14,
        0x48, 0x8D, 0x81, 0xA0, 0xB6, 0x0A, 0x00,
        0x48, 0x89, 0x05, 0x56, 0xB6, 0x4E, 0x14,
        0x48, 0x8D, 0x81, 0x88, 0x0E, 0x00, 0x00,
        0x48, 0x89, 0x05, 0x50, 0xB6, 0x4E, 0x14,
    ];
    let pat_s = Pattern::parse(STAR_GLOBALS_AOB).unwrap();
    assert_eq!(pat_s.find_unique(&star_bytes), Some(0));
    let root_va = resolve_rip_mov_or_lea(0x145CAF1F0, &star_bytes, 0).unwrap();
    let use_ptr_va =
        resolve_rip_mov_or_lea(0x145CAF1F0, &star_bytes, STAR_GLOBALS_USE_PTR_OFF).unwrap();
    assert_eq!(root_va - 0x140000000, STAR_ROOT_STATIC);
    assert_eq!(use_ptr_va - 0x140000000, STAR_USE_PTR);

    // 2026-11-12 RECRUIT_RATE_TABLES_AOB（0x1466888DE）解析 .debug 0x0B8E61E8 / 0x0B8E6200
    let recruit_bytes: [u8; 41] = [
        0x48, 0x83, 0xFD, 0x06,
        0x0F, 0x83, 0xA9, 0x00, 0x00, 0x00,
        0x48, 0x8D, 0x05, 0xF9, 0xD8, 0x25, 0x05, // +10 -> 0x14B8E61E8
        0x48, 0x89, 0x74, 0x24, 0x50,
        0x8B, 0x34, 0xA8,
        0x4C, 0x8D, 0x05, 0x32, 0xD9, 0x25, 0x05, // +25 -> 0x14B8E6230
        0x03, 0xF7,
        0x48, 0x8D, 0x05, 0xF9, 0xD8, 0x25, 0x05, // +34 -> 0x14B8E6200
    ];
    let pat_r = Pattern::parse(RECRUIT_RATE_TABLES_AOB).unwrap();
    assert_eq!(pat_r.find_unique(&recruit_bytes), Some(0));
    let base_va = resolve_rip_mov_or_lea(0x1466888DE, &recruit_bytes, RECRUIT_RATE_BASE_INSN_OFF).unwrap();
    let bonus_va = resolve_rip_mov_or_lea(0x1466888DE, &recruit_bytes, RECRUIT_RATE_BONUS_INSN_OFF).unwrap();
    assert_eq!(base_va - 0x140000000, RECRUIT_RATE_BASE_CANDS[0]);
    assert_eq!(bonus_va - 0x140000000, RECRUIT_RATE_BONUS_CANDS[0]);
}

#[test]
fn aob_two_step_call_then_lea_resolves_shared_items_and_stops_at_func_padding() {
    let base: usize = 0x145B68360;
    let mut code = vec![0x90u8; 0x200];

    let caller_off = 0x20usize;
    let callee_off = 0x100usize;
    let rel_call: i32 = (callee_off as i32) - ((caller_off + 5) as i32);
    let mut caller_seq: [u8; 28] = [
        0xE8, 0, 0, 0, 0,
        0x8B, 0xD3,
        0x48, 0x8B, 0xC8,
        0xE8, 0xAA, 0xBB, 0xCC, 0x00,
        0x89, 0x07,
        0xFF, 0xC3,
        0x48, 0x8D, 0x7F, 0x04,
        0x83, 0xFB, 0x6F,
        0x7C, 0xE4,
    ];
    caller_seq[1..5].copy_from_slice(&rel_call.to_le_bytes());
    code[caller_off..caller_off + caller_seq.len()].copy_from_slice(&caller_seq);

    let lea_off = callee_off + 51;
    let lea_va = base + lea_off;
    let want_target = 0x15A2EC170usize;
    let lea_disp: i32 = (want_target as i64 - (lea_va as i64 + 7)) as i32;
    let mut lea_seq: [u8; 12] = [0x48, 0x8D, 0x05, 0, 0, 0, 0, 0x48, 0x83, 0xC4, 0x28, 0xC3];
    lea_seq[3..7].copy_from_slice(&lea_disp.to_le_bytes());
    code[lea_off..lea_off + lea_seq.len()].copy_from_slice(&lea_seq);
    // 函式結尾為單一 0xCC 對齊填充（ret; int3）＋ 指令中偶含 0xCC 0xCC
    code[callee_off + 10] = 0xCC;
    code[callee_off + 11] = 0xCC; // disp32 內的 0xCC 0xCC 不應提早截斷
    code[lea_off + 12] = 0xCC; // ret 後緊接單一 0xCC

    let pat_caller = Pattern::parse(SHARED_ITEMS_CALLER_AOB).unwrap();
    let pat_lea = Pattern::parse(SHARED_ITEMS_LEA_AOB).unwrap();
    assert_eq!(
        resolve_call_then_lea_in_slice(base, &code, &pat_caller, 0, &pat_lea, 128),
        Some(want_target)
    );

    // 若 callee 在 LEA 之前已先遇到 ret; int3 (0xC3 0xCC)，絕不可滲入下一個函式
    code[callee_off + 20] = 0xC3;
    code[callee_off + 21] = 0xCC;
    assert_eq!(
        resolve_call_then_lea_in_slice(base, &code, &pat_caller, 0, &pat_lea, 128),
        None
    );
}

// ── 2. PE 區段解析、保護屬性與相鄰區間合併測試

#[test]
fn pe_parser_prot_flags_and_range_intersection() {
    assert!(writable(0x04));
    assert!(writable(0x404));
    assert!(writable(0x40));
    assert!(!writable(0x104));
    assert!(!writable(0x20));
    assert!(executable(0x20));
    assert!(executable(0x420));
    assert!(!executable(0x120));
    assert!(!executable(0x04));
    // PAGE_EXECUTE (0x10) 為不可讀純執行頁，pe_code_ranges 必須排除
    assert!(executable(0x10));
    assert!(!readable_executable(0x10));
    assert!(readable_executable(0x20));
    assert!(readable_executable(0x40));
    assert!(readable_executable(0x80));
    assert!(!readable_executable(0x120));
    assert!(!readable_executable(0x04));

    assert!(!is_user_ptr(0));
    assert!(!is_user_ptr(0x10001));
    assert!(is_user_ptr(0x10000));
    assert!(!plausible_heap(0x10000));
    assert!(plausible_heap(0x1_13e0_0000));
    assert!(!plausible_heap(0x7FF8_0000_0000));

    // 畸形與截斷 PE header 防呆
    assert!(parse_pe_exec_sections(&[]).is_empty());
    assert!(parse_pe_exec_sections(&[0u8; 0x80]).is_empty());
    let mut bad_pe = vec![0u8; 0x80];
    bad_pe[0..2].copy_from_slice(b"MZ");
    bad_pe[0x3C..0x40].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
    assert!(parse_pe_sections(&bad_pe).is_empty());

    let mut hdr = vec![0u8; 0x400];
    hdr[0..2].copy_from_slice(b"MZ");
    hdr[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    let pe = 0x80usize;
    hdr[pe..pe + 4].copy_from_slice(b"PE\0\0");
    hdr[pe + 6..pe + 8].copy_from_slice(&4u16.to_le_bytes());
    hdr[pe + 20..pe + 22].copy_from_slice(&0xF0u16.to_le_bytes());
    let sec = pe + 24 + 0xF0;
    let write_sec = |buf: &mut [u8], idx: usize, name: &[u8], va: u32, vsz: u32, ch: u32| {
        let o = sec + idx * 40;
        buf[o..o + name.len()].copy_from_slice(name);
        buf[o + 8..o + 12].copy_from_slice(&vsz.to_le_bytes());
        buf[o + 12..o + 16].copy_from_slice(&va.to_le_bytes());
        buf[o + 36..o + 40].copy_from_slice(&ch.to_le_bytes());
    };
    write_sec(&mut hdr, 0, b".XCODE", 0x1B1C8000, 0x17EBB135, 0xE000_0020);
    write_sec(&mut hdr, 1, b".text", 0x08000000, 0x00010000, 0x6000_0020);
    write_sec(&mut hdr, 2, b".debug", 0x0789D000, 0x05D58000, 0x4000_0040);
    write_sec(&mut hdr, 3, b".xdata", 0x00001000, 0x0789C000, 0x6000_0020);

    assert_eq!(parse_pe_xcode_section(&hdr), Some((0x1B1C8000, 0x17EBB135)));
    let secs = parse_pe_exec_sections(&hdr);
    assert_eq!(
        secs,
        vec![
            (".xdata".to_string(), 0x1000, 0x0789C000),
            (".text".to_string(), 0x08000000, 0x00010000),
        ]
    );
    // parse_pe_ro_data_sections 嚴格只取非執行唯讀資料段（.debug），排除 .xdata / .text / .xcode
    let ro_secs = parse_pe_ro_data_sections(&hdr);
    assert_eq!(ro_secs, vec![(".debug".to_string(), 0x0789D000, 0x05D58000)]);

    // intersect_ranges 排除空洞並合併相鄰頁（避免 AOB 跨頁邊界被切斷）
    let got = intersect_ranges(
        &[(0x1000, 0x5000)],
        &[(0x0, 0x2000), (0x2000, 0x1000), (0x4000, 0x3000)],
    );
    assert_eq!(got, vec![(0x1000, 0x2000), (0x4000, 0x2000)]);
}

// ── 3. 成長經驗值正反算與結構不變量測試

#[test]
fn growth_stat_forward_and_inverse_round_trip() {
    for stat in 0..=99 {
        let exp = exp_for_stat(stat);
        assert_eq!(stat_for_exp(exp), stat, "stat={stat}, exp={exp}");
    }
    assert_eq!(exp_for_stat(0), 0);
    assert_eq!(exp_for_stat(20), 400);
    assert_eq!(exp_for_stat(40), 2000);
    assert_eq!(exp_for_stat(50), 4000);
    assert_eq!(exp_for_stat(60), 8000);
    assert_eq!(exp_for_stat(70), 16000);
    assert_eq!(exp_for_stat(80), 30000);
    assert_eq!(exp_for_stat(90), 51000);
    assert_eq!(exp_for_stat(99), GROWTH_FIELD_MAX);
    assert_eq!(stat_for_exp(19069), 72);
    assert_eq!(stat_for_exp(GROWTH_EXP_MAX), 99);
    assert_eq!(stat_for_exp(i32::MIN), 0);
    assert_eq!(stat_for_exp(i32::MAX), 99);
    assert_eq!(exp_for_stat(-5), 0);
    assert_eq!(exp_for_stat(150), 72600);
}

#[test]
fn growth_speed_ball_grade_and_layout_invariants() {
    assert_eq!(speed_for_exp_with_thresholds(&SPEED_THRESHOLDS, 80210), 159);
    assert_eq!(
        exp_for_speed_with_thresholds(&SPEED_THRESHOLDS, 175),
        GROWTH_EXP_MAX
    );
    assert_eq!(
        speed_for_exp_with_thresholds(&SPEED_THRESHOLDS, GROWTH_EXP_MAX),
        175
    );
    // 超過 223600 時夾回原生上限 175（對齊 FUN_1463c5270）
    assert_eq!(
        speed_for_exp_with_thresholds(&SPEED_THRESHOLDS, 232_600),
        175
    );
    for spd in 80..=175 {
        let exp = exp_for_speed_with_thresholds(&SPEED_THRESHOLDS, spd);
        assert_eq!(
            speed_for_exp_with_thresholds(&SPEED_THRESHOLDS, exp),
            spd,
            "speed={spd}, exp={exp}"
        );
    }
    assert_eq!(
        exp_for_speed_with_thresholds(&SPEED_THRESHOLDS, -100),
        exp_for_speed_with_thresholds(&SPEED_THRESHOLDS, 80)
    );
    assert_eq!(
        speed_for_exp_with_thresholds(&SPEED_THRESHOLDS, i32::MIN),
        SPEED_MIN
    );
    assert!(exp_for_speed_with_thresholds(&SPEED_THRESHOLDS, 1_000_000) > 0);

    let expected = [0, 400, 2000, 4000, 8000, 16000, 30000, 51000];
    for (g, &want) in expected.iter().enumerate() {
        assert_eq!(exp_for_ball_grade(g as u8), want);
    }
    assert_eq!(exp_for_ball_grade(99), GROWTH_EXTRA_MAX);

    assert_eq!(STAR_OWNER_GROWTH_OFF - STAR_OWNER_PLAYER_OFF, GROWTH_FROM_PLAYER);
    assert_eq!(GROWTH_BALL_OFF + N_BALL * GROWTH_BALL_STRIDE, GROWTH_THRESH_OFF);
    assert_eq!(KOSHIEN_ARRAY, KOSHIEN_COUNT + 8);
    assert_eq!(KOSHIEN_PRACBUFF, 0x0C + KOSHIEN_ITEM_N * 4 + 2);
    for (i, &e) in STAT_TO_EXP.iter().enumerate() {
        if e >= 0 {
            assert_eq!(STAT_NAMES[i], GROWTH_EXP_NAMES[e as usize]);
        }
    }
}

// ── 4. 90 特殊能力 bitfield 編解碼與雙層防呆測試

#[test]
fn abil_bitfield_codec_and_illegal_value_guards() {
    let mut buf = [0u8; ABIL_BYTES];
    assert!(abil_illegal_vals(&buf).is_empty());
    assert!(abil_crash_vals(&buf).is_empty());

    set_nib_buf(&mut buf, 0, 0x3);
    set_nib_buf(&mut buf, 1, 0xB);
    assert_eq!(buf[0], 0xB3);
    assert_eq!(abil_nib(&buf, 0), 0x3);
    assert_eq!(abil_nib(&buf, 1), 0xB);
    assert_eq!(abil_nib(&buf, 99), 0);
    set_nib_buf(&mut buf, 99, 0xF);
    assert!(abil_legal_vals(99).is_empty());
    assert!(abil_val_causes_crash(28, 0));
    assert!(abil_val_causes_crash(0, 16));
    assert!(!abil_val_is_safe(28, 0));
    assert!(!abil_val_is_safe(0, 16));

    for &n in ABIL_GRADED {
        assert!(abil_val_causes_crash(n, 4));
        assert!(abil_val_causes_crash(n, 0xC));
        assert!(!abil_val_is_safe(n, 4));
        let mut bad = [0u8; ABIL_BYTES];
        set_nib_buf(&mut bad, n, 4);
        assert_eq!(abil_crash_vals(&bad), vec![(n, 4)]);
        assert_eq!(abil_illegal_vals(&bad), vec![(n, 4)]);
    }
    assert!(!abil_val_causes_crash(0, 0xB));
    assert!(!abil_val_causes_crash(27, 8));
    assert!(!abil_val_is_safe(27, 8));

    assert_eq!(abil_variant_desc(26, 0), "－");
    assert_eq!(abil_variant_desc(26, 3), "藏球 + 力量分配");
    assert_eq!(
        abil_variant_desc(27, 0xF),
        "盜壘頭部滑壘 + 衝回本壘 + 大場面 + 哥吉拉"
    );
    for n in 11..ABIL_NIBBLES {
        assert!(abil_missing(n).is_empty(), "n{n} 有未命名 bit");
    }

    let mut grades = [0u8; ABIL_BYTES];
    set_nib_buf(&mut grades, 0, 8);
    set_nib_buf(&mut grades, 2, 0);
    set_nib_buf(&mut grades, 3, 7);
    let changed = compute_max_abil_grades(&mut grades);
    assert!(changed >= 9);
    assert_eq!(abil_nib(&grades, 2), 0);
    assert_eq!(abil_nib(&grades, 3), 3);
    assert_eq!(abil_nib(&grades, 0) & 8, 8);
    assert!(abil_illegal_vals(&grades).is_empty());
    assert_eq!(compute_max_abil_grades(&mut grades), 0);
}

// ── 5. 栄冠學力 (+0xE88)、道具物件、共用道具與 roster 驗證測試

#[test]
fn koshien_academic_shared_items_and_roster_validation() {
    for v in 25..=35 {
        assert_eq!((academic_rank(v), academic_rank_name(v), academic_max_books(v)), (0, "E", 1));
    }
    for v in 36..=45 {
        assert_eq!((academic_rank(v), academic_rank_name(v), academic_max_books(v)), (1, "D", 2));
    }
    for v in 46..=55 {
        assert_eq!((academic_rank(v), academic_rank_name(v), academic_max_books(v)), (2, "C", 3));
    }
    for v in 56..=65 {
        assert_eq!((academic_rank(v), academic_rank_name(v), academic_max_books(v)), (3, "B", 4));
    }
    for v in 66..=75 {
        assert_eq!((academic_rank(v), academic_rank_name(v), academic_max_books(v)), (4, "A", 5));
    }
    for &legacy_test in &[0u8, 6, 24, 30, 76, 100, 117, 200, 255] {
        assert_eq!(academic_rank(legacy_test), 0);
    }
    for r in 0..=4u8 {
        assert_eq!(academic_rank(academic_for_rank(r)), r);
    }

    // koshien_item_obj_buf_valid
    let mut k_items = vec![0u8; KOSHIEN_ITEM_N * 4];
    assert!(koshien_item_obj_buf_valid(&k_items, 0));
    assert!(koshien_item_obj_buf_valid(&k_items, KOSHIEN_PRACBUFF_DAYS));
    assert!(!koshien_item_obj_buf_valid(&k_items, -5));
    assert!(!koshien_item_obj_buf_valid(&k_items, 31_000));
    k_items[0..4].copy_from_slice(&(-1i32).to_le_bytes());
    assert!(!koshien_item_obj_buf_valid(&k_items, 0));

    // shared_items_buf_valid: AOB 可信時允許全 0；保底候選須 <= 99 且至少 2 格 > 0
    let zeros = vec![0u8; SHARED_ITEM_N * 4];
    assert!(shared_items_buf_valid(&zeros, true));
    assert!(!shared_items_buf_valid(&zeros, false));
    let mut one = zeros.clone();
    one[0..4].copy_from_slice(&5u32.to_le_bytes());
    assert!(!shared_items_buf_valid(&one, false)); // 僅 1 格非零不夠嚴格
    one[4..8].copy_from_slice(&10u32.to_le_bytes());
    assert!(shared_items_buf_valid(&one, false));
    one[8..12].copy_from_slice(&100u32.to_le_bytes());
    assert!(!shared_items_buf_valid(&one, false)); // 保底模式超過原生上限 99
    assert!(shared_items_buf_valid(&one, true)); // AOB 模式相容 <= 999
    one[8..12].copy_from_slice(&1000u32.to_le_bytes());
    assert!(!shared_items_buf_valid(&one, true));

    assert!(validate_roster_addrs_basic(&[]).is_err());
    assert!(validate_roster_addrs_basic(&[0x1000, 0]).is_err());
    assert!(validate_roster_addrs_basic(&[0x1000, 0x1000]).is_err());
    assert!(validate_roster_addrs_basic(&(1..=129).collect::<Vec<_>>()).is_err());
    assert!(validate_roster_addrs_basic(&[0x1000, 0x2000]).is_ok());
}

// ── 6. 球種簽章、姓名篩選、九宮格、彈道與原創球種庫測試

#[test]
fn player_helpers_ball_sig_sane_name_zone_and_batting_style() {
    let mut sig = [0u8; 36];
    assert!(!ball_sig_ok(&sig));
    for k in 0..N_BALL {
        sig[k * 3] = BALL_EMPTY;
    }
    assert!(!ball_sig_ok(&sig));
    sig[5 * 3] = 0;
    assert!(ball_sig_ok(&sig));
    sig[1] = 1; // 空球種帶非零球威 → 拒
    assert!(!ball_sig_ok(&sig));
    sig[1] = 0;
    sig[6 * 3] = 4; // slot 0 空但 slot 6 非空 → 拒
    assert!(!ball_sig_ok(&sig));

    assert_eq!(
        Ball { id: BALL_EMPTY, power: 7, control: 7, move_: 7 }.encode(),
        [BALL_EMPTY, 0, 0]
    );
    assert_eq!(
        Ball { id: 4, power: 99, control: 99, move_: 99 }.encode(),
        [4, 63, 7]
    );

    assert!(sane_name("大谷 翔平"));
    assert!(sane_name("R.マルティネス"));
    assert!(sane_name("T-岡田"));
    assert!(sane_name("スチュワート\u{100003} カーター"));
    assert!(sane_name("John Doe"));
    assert!(!sane_name("Mesh-01"));
    assert!(!sane_name("v1.0"));
    assert!(!sane_name(""));
    assert!(!sane_name("   "));
    assert!(!sane_name("12345"));
    assert!(!sane_name("bad\u{FFFD}name"));

    let mut raw = 0xB800_0000u32;
    for i in 0..ZONE_N {
        let v = (i as i8 % 7) - 3;
        raw = zone_set(raw, i, v);
        assert_eq!(zone_get(raw, i), v);
    }
    assert_eq!(raw >> 27, 0x17);
    assert_eq!(zone_set(raw, 9, 3), raw);
    assert_eq!(zone_get(raw, 99), 0);

    for (idx, &(b7, low2, _)) in BATTING_STYLE_RAW.iter().enumerate() {
        let c2c = if b7 { 0x80 } else { 0x00 } | 0x70;
        let c2d = low2 | 0xFC;
        assert_eq!(batting_style_from_raw(c2c, c2d, 0xFF), Some(idx as u8));
    }
    assert_eq!(batting_style_from_raw(0x80, 3, 0), None);

    let mut list = vec![
        Player { addr: 0x10000, name: "田中".into(), ..Default::default() },
        Player { addr: 0x10000 + REC_INNER, name: "田中".into(), ..Default::default() },
        Player { addr: 0x20000 + REC_INNER, name: "佐藤".into(), ..Default::default() },
        Player { addr: 0x100, name: "鈴木".into(), ..Default::default() },
    ];
    drop_inner_copies(&mut list);
    assert_eq!(list.len(), 3);
    assert!(list.iter().all(|p| p.addr != 0x10000 + REC_INNER));
}

#[test]
fn origlib_json_roundtrip_and_filtering() {
    let mut raw_a = vec![0u8; REC];
    raw_a[0..4].copy_from_slice(&0u32.to_le_bytes());
    raw_a[REC_BASE] = 4;
    let entry_a = LibEntry {
        name: "スイーパー".into(),
        slot: 0,
        dir: 0,
        base: 4,
        kind: "官方".into(),
        holder: "前田 健太".into(),
        raw: raw_a.clone(),
    };
    let entry_b = LibEntry {
        name: "火の玉ストレート".into(),
        slot: 5,
        dir: 5,
        base: 0,
        kind: "官方".into(),
        holder: "藤川 球児".into(),
        raw: vec![0x11u8; REC],
    };

    let json = serialize_lib_json(&[entry_b.clone(), entry_a.clone()]).unwrap();
    assert_eq!(parse_lib_json(&json), vec![entry_a.clone(), entry_b.clone()]);

    let utf8_hex: String = "あ".repeat(REC * 2 / 3) + "aa";
    assert_eq!(utf8_hex.len(), REC * 2);
    let bad_utf8 = serde_json::json!([
        {"name":"utf8","slot":0,"dir":0,"base":0,"kind":"自訂","holder":"x","hex": utf8_hex},
        {"name":"plus","slot":0,"dir":0,"base":0,"kind":"自訂","holder":"x","hex": "+1".repeat(REC)},
        {"name":"baddir","slot":0,"dir":9,"base":0,"kind":"自訂","holder":"x","hex": "00".repeat(REC)},
        {"name":"badslot","slot":12,"dir":0,"base":0,"kind":"自訂","holder":"x","hex": "00".repeat(REC)},
        {"name":"short","slot":0,"dir":0,"base":0,"kind":"自訂","holder":"x","hex": "deadbeef"}
    ])
    .to_string();
    assert!(parse_lib_json(&bad_utf8).is_empty());
    assert!(parse_lib_json("not valid json").is_empty());

    let repo_origlib = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("origlib.json");
    if repo_origlib.exists() {
        let real = load_lib(&repo_origlib);
        assert!(!real.is_empty());
        assert!(real.iter().all(|e| e.raw.len() == REC && e.dir < 6 && e.slot < N_BALL));
    }

    let mut lib = vec![entry_a];
    let pl = Player {
        name: "大谷 翔平".into(),
        recs: vec![
            OrigRec {
                slot: 0,
                name: "スイーパー".into(),
                base: 4,
                official: true,
                raw: raw_a,
            },
            OrigRec {
                slot: REC_UNUSED_SLOT,
                name: "無效".into(),
                base: BALL_EMPTY,
                official: false,
                raw: vec![0u8; REC],
            },
            OrigRec {
                slot: 2,
                name: "魔球フォーク".into(),
                base: 14,
                official: false,
                raw: vec![0x22u8; REC],
            },
        ],
        ..Default::default()
    };
    assert_eq!(merge_recs_into_lib(&mut lib, &[pl]), 1);
    assert_eq!(lib.len(), 2);
    assert_eq!(lib[1].kind, "自訂");
}

// ── 7. Player::parse 偏移驗證

fn mkbuf() -> Vec<u8> {
    let mut b = vec![0u8; PLAYER_READ];
    for (i, v) in [3u8, 1, 4, 1, 5, 9, 2, 6].iter().enumerate() {
        b[0x18 + i] = *v;
        b[OFF_STATS + i] = 10 + i as u8;
    }
    b[OFF_DEF] = 71;
    let pack: u16 = (154 - 80) | (83 << 7) | 0xC000;
    b[OFF_PACK] = pack as u8;
    b[OFF_PACK + 1] = (pack >> 8) as u8;
    // pack_hi (0xC000) 佔據 +0x2A bit6..7（即 +0x28 DWORD bit22..23），與 bit24..30 共同組成 pitch_traits [3, 5, 7]
    let mut def_dw = u32::from_le_bytes(b[OFF_DEF..OFF_DEF + 4].try_into().unwrap());
    def_dw = (def_dw & !(0x7F << 24)) | (5 << 25) | (7 << 28);
    b[OFF_DEF..OFF_DEF + 4].copy_from_slice(&def_dw.to_le_bytes());
    b[OFF_CATCH] = (7 << CATCH_SHIFT) | 0x80;
    b[OFF_BATTING_STYLE] = 0x04;
    b[OFF_BATTING_AGGRESSION] = 4 | 0xA0;
    b[OFF_BATTING_AGGRESSION_SYNC] = 3 | 0xA0;
    b[OFF_TALENT_FLAGS..OFF_TALENT_FLAGS + 4].copy_from_slice(&(0x100 | TALENT_FLAG_MASK).to_le_bytes());
    b[OFF_GRADE] = 3;
    b[OFF_TRUST] = 180;
    b[OFF_PERSONALITY] = 5;
    b[OFF_MOOD] = 0;
    b[OFF_ENERGY..OFF_ENERGY + 2].copy_from_slice(&420u16.to_le_bytes());
    b[OFF_ACADEMIC] = 70;
    b[OFF_RECRUIT_EVAL..OFF_RECRUIT_EVAL + 2].copy_from_slice(&300u16.to_le_bytes());
    b[OFF_ITEM] = 1;
    b[OFF_BOOK] = 5;
    b[OFF_TEAM] = 7;
    let posw: u16 = (5 << POS_SHIFT) | POPULARITY_ON as u16;
    b[OFF_POS] = posw as u8;
    b[OFF_POS + 1] = (posw >> 8) as u8;
    let mut z: u32 = 3 | (5 << 3);
    z = zone_set(z, 8, -1);
    b[OFF_ZONE..OFF_ZONE + 4].copy_from_slice(&z.to_le_bytes());
    b[OFF_PLATE_DISCIPLINE] = (b[OFF_PLATE_DISCIPLINE] & !PLATE_DISCIPLINE_MASK)
        | (4 << PLATE_DISCIPLINE_SHIFT)
        | 0x80;
    b[OFF_PLATE_DISCIPLINE_SYNC] = 0xA0 | 3;
    for k in 0..N_BALL {
        b[OFF_BALL + k * 3] = BALL_EMPTY;
    }
    b[OFF_BALL] = 4;
    b[OFF_BALL + 1] = 5 * 8 + 7;
    b[OFF_BALL + 2] = 4;
    let nm = b"\xe5\xa4\xa7\xe8\xb0\xb7\x00\xe7\xbf\x94\xe5\xb9\xb3\x00";
    b[OFF_NAME..OFF_NAME + nm.len()].copy_from_slice(nm);
    b[OFF_ORIG..OFF_ORIG + 4].copy_from_slice(&0u32.to_le_bytes());
    b[OFF_ORIG + REC_BASE] = 4;
    b
}

#[test]
fn parse_reads_every_field_from_the_right_offset() {
    let pl = Player::parse(&mkbuf(), 0xDEAD0000).expect("應該解析得出來");
    assert_eq!(pl.addr, 0xDEAD0000);
    assert_eq!(pl.name, "大谷 翔平");
    assert_eq!(pl.stats, [10, 11, 12, 13, 14, 15, 16, 17]);
    assert_eq!(pl.field, [3, 1, 4, 1, 5, 9, 2, 6]);
    assert_eq!(pl.defense, 71);
    assert_eq!(pl.speed, 154);
    assert_eq!(pl.stamina, 83);
    assert_eq!(pl.pack_hi, 0xC000);
    assert_eq!(pl.pitch_traits, [3, 5, 7]);
    assert!(pl.talent);
    assert_eq!(pl.catcher, 7);
    assert_eq!(pl.batting_style, 1);
    assert_eq!(pl.batting_aggression, 4);
    assert_eq!(pl.plate_discipline, 4);
    assert!(pl.popularity);
    assert_eq!(pl.pos, 5);
    assert_eq!(pl.team, 7);
    assert_eq!(pl.grade, 3);
    assert_eq!(pl.trust, 180);
    assert_eq!(pl.personality, 5);
    assert_eq!(pl.mood, 0);
    assert_eq!(pl.energy, 420);
    assert_eq!(pl.academic, 70);
    assert_eq!(academic_rank_name(pl.academic), "A");
    assert_eq!(pl.recruit_eval, 300);
    assert_eq!(pl.item, 1);
    assert_eq!(pl.book, 5);
    assert_eq!(pl.zone[0], 3);
    assert_eq!(pl.zone[1], -3);
    assert_eq!(pl.zone[8], -1);
    assert_eq!(pl.balls.len(), N_BALL);
    assert_eq!(
        (pl.balls[0].id, pl.balls[0].power, pl.balls[0].control, pl.balls[0].move_),
        (4, 5, 4, 7)
    );
    assert_eq!(pl.balls[1].id, BALL_EMPTY);
    assert_eq!(pl.recs.len(), N_REC);
    assert_eq!(pl.recs[0].base, 4);
}

#[test]
fn parse_rejects_short_buffer() {
    assert!(Player::parse(&vec![0u8; PLAYER_READ - 1], 0).is_none());
}

#[test]
fn player_read_covers_every_offset_parse_touches() {
    for (name, off) in [
        ("能力", OFF_STATS + 8),
        ("球種", OFF_BALL + N_BALL * 3),
        ("原創球種記錄", OFF_ORIG + N_REC * REC),
        ("姓名", OFF_NAME + 64),
        ("隊伍", OFF_TEAM + 1),
        ("守備位置", OFF_POS + 2),
        ("打擊積極性", OFF_BATTING_AGGRESSION + 1),
        ("打擊積極性同步", OFF_BATTING_AGGRESSION_SYNC + 1),
        ("選球眼", OFF_PLATE_DISCIPLINE + 1),
        ("選球眼同步", OFF_PLATE_DISCIPLINE_SYNC + 1),
        ("九宮格", OFF_ZONE + 4),
        ("天才旗標", OFF_TALENT_FLAGS + 4),
        ("年級", OFF_GRADE + 1),
        ("學力", OFF_ACADEMIC + 1),
        ("招募評價", OFF_RECRUIT_EVAL + 2),
        ("書籍", OFF_BOOK + 1),
    ] {
        assert!(off <= PLAYER_READ, "{name} 需要讀到 {off:#x}，超過 PLAYER_READ");
    }
}

// ── 8. 非阻塞 Worker + LockTarget / Shutdown 排空 / CancelScan / 非阻塞 Drop 測試

#[test]
fn locker_types_and_worker_channel_lifecycle() {
    let mut cfg = LockConfig::default();
    assert!(!cfg.any_on());
    cfg.lock_balls = true;
    assert!(!cfg.any_on());
    cfg.lock_player = true;
    assert!(cfg.any_on());

    let mut pl = Player::parse(&mkbuf(), 0x2000_0000).unwrap();
    pl.balls[1] = Ball { id: BALL_EMPTY, power: 7, control: 7, move_: 7 };
    let lt = LockTarget::from_player(&pl);
    assert_eq!(lt.balls.len(), N_BALL * 3);
    assert_eq!(&lt.balls[0..3], &[4, 5 * 8 + 7, 4]);
    assert_eq!(&lt.balls[3..6], &[BALL_EMPTY, 0, 0]);

    let rg = ResolvedGlobals {
        pid: 1,
        base: 0x140000000,
        koshien_statics: vec![0x140000000 + KOSHIEN_STATIC],
        shared_items: vec![0x140000000 + SHARED_ITEMS],
        star_roots: vec![0x140000000 + STAR_ROOT_STATIC],
        star_use_ptrs: vec![0x140000000 + STAR_USE_PTR],
        recruit_rate_bases: vec![0x140000000 + RECRUIT_RATE_BASE_CANDS[0]],
        recruit_rate_bonuses: vec![0x140000000 + RECRUIT_RATE_BONUS_CANDS[0]],
        koshien_from_aob: true,
        shared_from_aob: true,
        star_root_from_aob: true,
        star_use_from_aob: true,
        star_from_aob: true,
        recruit_rate_from_aob: true,
    };
    let sum = ResolvedSummary::from_resolved(&rg);
    assert_eq!(sum.koshien_static_rva, Some(KOSHIEN_STATIC));
    assert_eq!(sum.shared_items_rva, Some(SHARED_ITEMS));
    assert_eq!(sum.star_root_rva, Some(STAR_ROOT_STATIC));
    assert_eq!(sum.star_use_ptr_rva, Some(STAR_USE_PTR));
    assert_eq!(sum.recruit_rate_base_rva, Some(RECRUIT_RATE_BASE_CANDS[0]));
    assert_eq!(sum.recruit_rate_bonus_rva, Some(RECRUIT_RATE_BONUS_CANDS[0]));
    assert!(sum.recruit_rate_from_aob);

    let woke = Arc::new(AtomicUsize::new(0));
    let woke2 = woke.clone();
    let (handle, rx) = EngineHandle::spawn_with_notifier(Arc::new(move || {
        woke2.fetch_add(1, Ordering::Relaxed);
    }));
    let tx_clone = handle.sender();

    // 非法情緒值直接回傳 ok: false BulkActionDone
    handle.send(EngineCommand::SetKoshienAllMood { mood: 99 }).unwrap();
    match rx.recv_timeout(Duration::from_secs(2)).unwrap() {
        EngineEvent::BulkActionDone { ok, affected, .. } => {
            assert!(!ok);
            assert_eq!(affected, 0);
        }
        other => panic!("預期 BulkActionDone(ok=false)，收到 {other:?}"),
    }

    // 含必當機特能值的 LockTarget 必須被拒絕
    let mut bad_lt = lt.clone();
    set_nib_buf(&mut bad_lt.abil, 0, 4);
    handle.send(EngineCommand::SetLockTarget(Some(bad_lt))).unwrap();
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        EngineEvent::Error(_)
    ));

    // 含非法球種編碼的 LockTarget 亦須被拒絕
    assert!(lock_balls_valid(&lt.balls));
    let mut bad_balls_len = lt.clone();
    bad_balls_len.balls.pop();
    assert!(!lock_balls_valid(&bad_balls_len.balls));
    handle.send(EngineCommand::SetLockTarget(Some(bad_balls_len))).unwrap();
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        EngineEvent::Error(_)
    ));
    let mut bad_empty_ball = lt.clone();
    bad_empty_ball.balls[3] = BALL_EMPTY;
    bad_empty_ball.balls[4] = 1; // 空球種帶非零 power/move
    assert!(!lock_balls_valid(&bad_empty_ball.balls));
    handle.send(EngineCommand::SetLockTarget(Some(bad_empty_ball))).unwrap();
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        EngineEvent::Error(_)
    ));
    let mut bad_pw_ball = lt.clone();
    bad_pw_ball.balls[1] = 64; // > 63
    assert!(!lock_balls_valid(&bad_pw_ball.balls));
    handle.send(EngineCommand::SetLockTarget(Some(bad_pw_ball))).unwrap();
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        EngineEvent::Error(_)
    ));

    // 合法 LockTarget 可成功設定並發出 LockTargetChanged，且空 expected_name 的 LockPlayerLive 必須被拒
    handle.send(EngineCommand::SetLockTarget(Some(lt))).unwrap();
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        EngineEvent::LockTargetChanged { target: Some((0x2000_0000, _)) }
    ));
    handle
        .send(EngineCommand::LockPlayerLive {
            addr: 0x2000_0000,
            expected_name: String::new(),
        })
        .unwrap();
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        EngineEvent::Error(_)
    ));

    // 驗證排隊指令在 shutdown() 前不會被 cancel 競態吞掉
    handle.send(EngineCommand::CancelScan).unwrap();
    handle.send(EngineCommand::ClearCaches).unwrap();
    handle.send(EngineCommand::Detach).unwrap();
    handle.send(EngineCommand::QueryStatus).unwrap();
    handle.shutdown();

    let mut statuses = 0usize;
    let mut lock_clears = 0usize;
    let mut saw_ack = false;
    while let Ok(ev) = rx.recv_timeout(Duration::from_secs(2)) {
        match ev {
            EngineEvent::Status(s) => {
                assert!(!s.attached);
                statuses += 1;
            }
            EngineEvent::LockTargetChanged { target: None } => {
                lock_clears += 1;
            }
            EngineEvent::ShutdownAck => {
                saw_ack = true;
                break;
            }
            other => panic!("未預期事件：{other:?}"),
        }
    }
    assert_eq!(statuses, 3, "ClearCaches + Detach + QueryStatus 皆須在 Shutdown 前執行完畢");
    assert_eq!(lock_clears, 1, "Detach 清除鎖定目標時必須發送 LockTargetChanged(None)");
    assert!(saw_ack);
    assert!(woke.load(Ordering::Relaxed) >= 5);
    assert!(tx_clone.send(EngineCommand::QueryStatus).is_err());

    // 非阻塞 Drop（未顯式呼叫 shutdown）亦須能正常發送 ShutdownAck
    let (h2, rx2) = EngineHandle::spawn();
    drop(h2);
    assert!(matches!(
        rx2.recv_timeout(Duration::from_secs(2)).unwrap(),
        EngineEvent::ShutdownAck
    ));

    // shutdown_timeout 驗證
    let (h2b, rx2b) = EngineHandle::spawn();
    assert!(h2b.shutdown_timeout(Duration::from_secs(2)));
    assert!(matches!(
        rx2b.recv_timeout(Duration::from_secs(2)).unwrap(),
        EngineEvent::ShutdownAck
    ));

    // 會 panic 的 UI notifier 不可擊倒背景 Worker
    let (h3, rx3) = EngineHandle::spawn_with_notifier(Arc::new(|| {
        panic!("simulated UI notifier panic");
    }));
    h3.send(EngineCommand::QueryStatus).unwrap();
    assert!(matches!(
        rx3.recv_timeout(Duration::from_secs(2)).unwrap(),
        EngineEvent::Status(_)
    ));
    h3.shutdown();
    assert!(matches!(
        rx3.recv_timeout(Duration::from_secs(2)).unwrap(),
        EngineEvent::ShutdownAck
    ));
}

// ── 9. PR #2 雙修正 Player::overall()、S~G 實機門檻、招募星等與候選狀態測試

#[test]
fn player_overall_matches_2026_11_12_binary_edge_cases() {
    let mut fielder = Player {
        pos: 4,
        stats: [72, 68, 84, 70, 75, 66, 62, 60],
        field: [0, 30, 0, 78, 40, 0, 0, 0],
        batting_style: 2,
        ..Default::default()
    };
    let base_ov = fielder.overall();
    assert!((200..=999).contains(&base_ov));

    // 修正 #1：2026-11-12 FUN_146197b50 跳表 [0x40] 回傳 0，哥吉拉 (n27 bit3 = a[13] bit7) 差值必須為 0
    fielder.abil[13] |= 0x80;
    assert_eq!(fielder.overall(), base_ov, "哥吉拉 (0x40) 對總評貢獻必須為 0");
    fielder.abil[13] &= !0x80;

    // 修正 #2：v != 0 && special_raw == 0 時實機三組迴圈均回傳 +1
    // n11 (a[5] hi) = 3 -> case 0x05 v=3 -> raw=0 -> +1
    set_nib_buf(&mut fielder.abil, 11, 3);
    assert_eq!(fielder.overall(), base_ov + 1, "n11=3 (case 0x05) 實機應加 +1");
    set_nib_buf(&mut fielder.abil, 11, 0);

    // n12 (a[6] lo) = 3 -> case 0x0f v=3 -> raw=0 -> +1
    set_nib_buf(&mut fielder.abil, 12, 3);
    assert_eq!(fielder.overall(), base_ov + 1, "n12=3 (case 0x0f) 實機應加 +1");
    set_nib_buf(&mut fielder.abil, 12, 0);

    // 投手 case 0x1e: n17 (a[8] hi) = 3 -> raw=0 -> +1
    let mut pitcher = Player {
        pos: 0,
        speed: 155,
        stamina: 80,
        defense: 70,
        pitch_traits: [3, 5, 7],
        stats: [40, 40, 40, 50, 70, 60, 60, 70],
        balls: vec![
            Ball { id: 0, power: 6, control: 5, move_: 0 },
            Ball { id: 4, power: 5, control: 5, move_: 5 },
            Ball { id: 14, power: 6, control: 4, move_: 6 },
        ],
        ..Default::default()
    };
    let p_base = pitcher.overall();
    set_nib_buf(&mut pitcher.abil, 17, 3);
    assert_eq!(pitcher.overall(), p_base + 1, "投手 n17=3 (case 0x1e) 實機應加 +1");

    // 二刀流路徑（best_field >= 20 && batting_sum >= 150）
    let mut ohtani = pitcher.clone();
    ohtani.stats = [90, 88, 99, 85, 85, 75, 75, 85];
    ohtani.field = [0, 0, 0, 0, 0, 0, 0, 60];
    assert!(ohtani.overall() > p_base);

    // .debug 0x148569810 實機 S~G 門檻與招募星等
    assert_eq!(stat_grade(90), "S");
    assert_eq!(stat_grade(89), "A");
    assert_eq!(stat_grade(50), "D");
    assert_eq!(stat_grade(49), "E");
    assert_eq!(stat_grade(40), "E");
    assert_eq!(stat_grade(39), "F");
    assert_eq!(stat_grade(19), "G");
    assert_eq!(recruit_eval_stars(0), 1);
    assert_eq!(recruit_eval_stars(39), 1);
    assert_eq!(recruit_eval_stars(40), 2);
    assert_eq!(recruit_eval_stars(80), 3);
    assert_eq!(recruit_eval_stars(160), 4);
    assert_eq!(recruit_eval_stars(240), 5);
    assert_eq!(recruit_eval_stars(511), 5);
    assert_eq!(RecruitStatus::from_raw(-1, 0), RecruitStatus::Unscouted);
    assert_eq!(RecruitStatus::from_raw(2, 0), RecruitStatus::Scouted(2));
    assert_eq!(RecruitStatus::from_raw(0, 1), RecruitStatus::Recruited);
}

// ── 10. 純 Rust ui_state 狀態機單元測試（免開遊戲、無頭可測）

#[test]
fn ui_state_write_tracker_isolates_seq_and_target() {
    use crate::ui_state::{FieldSyncState, WriteTracker, WRITE_LOG_MAX};
    let mut wt = WriteTracker::new();
    let s1 = wt.begin_write(0x1000, "大谷", "stat_0", "對右打擊", "70", "80");
    let s2 = wt.begin_write(0x1000, "大谷", "stat_0", "對右打擊", "80", "90");
    let s3 = wt.begin_write(0x2000, "山本", "stat_0", "對右打擊", "50", "60");
    assert_eq!(wt.pending_count(), 3);

    // s2 先完成、舊的 s1 晚到失敗不得覆蓋較新的 Synced(s2)
    wt.mark_applied(s2, "ok", "12:00");
    assert!(matches!(
        wt.field_state(0x1000, "stat_0"),
        Some(FieldSyncState::Synced { seq, .. }) if *seq == s2
    ));
    wt.mark_failed(s1, "stale err", "12:00");
    assert!(matches!(
        wt.field_state(0x1000, "stat_0"),
        Some(FieldSyncState::Synced { seq, .. }) if *seq == s2
    ));
    // 不同選手位址獨立追蹤
    assert!(matches!(
        wt.field_state(0x2000, "stat_0"),
        Some(FieldSyncState::Pending { seq }) if *seq == s3
    ));
    wt.mark_applied(s3, "ok", "12:01");
    assert_eq!(wt.pending_count(), 0);

    // 紀錄上限不超過 WRITE_LOG_MAX
    for i in 0..(WRITE_LOG_MAX + 5) {
        let s = wt.begin_write(0x3000, "測試", format!("f{i}"), "能力", "1", "2");
        wt.mark_applied(s, "ok", "12:02");
    }
    assert_eq!(wt.recent_log().len(), WRITE_LOG_MAX);
}

#[test]
fn ui_state_guard_enforces_l0_l1_l2_l3_and_context_invalidation() {
    use crate::ui_state::{AbilWriteGate, GuardState, L3ClickResult, PendingL2Confirm, L3_ARM_TTL};
    let mut g = GuardState::new();
    let t0 = std::time::Instant::now();

    // L0：等級格值 4 / 0xC 永不放行
    assert_eq!(g.check_abil_write(0, 4), AbilWriteGate::BlockedL0Crash);
    assert_eq!(g.check_abil_write(3, 0xC), AbilWriteGate::BlockedL0Crash);
    assert_eq!(g.check_abil_write(99, 1), AbilWriteGate::BlockedL0Crash);

    // L2：僅阻擋未觀察等級格 (n0..n10)，絕不阻擋 68 項變體獨立 bit (n11..n27)
    let unseen_graded = (0u8..16)
        .find(|&v| !abil_val_causes_crash(0, v) && !abil_val_is_safe(0, v))
        .expect("n0 應存在未觀察但不當機的值");
    assert_eq!(g.check_abil_write(0, unseen_graded), AbilWriteGate::NeedsL2Confirm);
    g.allow_unseen_graded = true;
    assert_eq!(
        g.check_abil_write(0, unseen_graded),
        AbilWriteGate::Allow { unseen_warning: true }
    );
    g.allow_unseen_graded = false;

    // 變體格 (n11..n27) 即使未出現在 1491 樣本，也不會被 L2 阻擋（確保正面能力皆可獨立並存）
    let unseen_variant = (0u8..16)
        .find(|&v| !abil_val_is_safe(11, v))
        .expect("n11 應有未觀察組合");
    assert_eq!(
        g.check_abil_write(11, unseen_variant),
        AbilWriteGate::Allow { unseen_warning: true }
    );

    // L3：目標＋世代雙重綁定，3 秒內再點確認，逾時或切換目標失效
    assert_eq!(g.click_l3("clear_abil", Some(0x1000), t0), L3ClickResult::Armed);
    assert!(g.is_l3_armed("clear_abil", Some(0x1000), t0 + Duration::from_secs(1)));
    assert!(!g.is_l3_armed("clear_abil", Some(0x2000), t0 + Duration::from_secs(1)));
    assert_eq!(
        g.click_l3("clear_abil", Some(0x1000), t0 + Duration::from_secs(1)),
        L3ClickResult::Confirmed
    );
    assert!(!g.is_l3_armed("clear_abil", Some(0x1000), t0 + Duration::from_secs(1)));

    assert_eq!(g.click_l3("all_mood", None, t0), L3ClickResult::Armed);
    assert_eq!(
        g.click_l3("all_mood", None, t0 + L3_ARM_TTL + Duration::from_millis(10)),
        L3ClickResult::Armed
    );

    // L1 凍結必須同時清空待確認的 L2 與 L3
    g.pending_l2 = Some(PendingL2Confirm {
        target_addr: 0x1000,
        target_name: "大谷".into(),
        nibble: 0,
        new_val: unseen_graded,
        label: "短打".into(),
    });
    g.set_frozen("位址姓名不符");
    assert!(g.frozen);
    assert!(g.pending_l2.is_none());
    assert!(!g.is_l3_armed("all_mood", None, t0));
    assert_eq!(g.check_abil_write(0, 1), AbilWriteGate::BlockedL1Frozen);
    assert_eq!(g.click_l3("all_mood", None, t0), L3ClickResult::BlockedFrozen);

    // 切換上下文遞增世代並解除凍結
    let prev_gen = g.session_gen();
    g.on_context_changed();
    assert_ne!(g.session_gen(), prev_gen);
    assert!(!g.frozen);
}

#[test]
fn ui_state_scan_draft_and_search_normalization() {
    use crate::ui_state::{
        format_addr_hex, matches_player_query, normalize_search_key, GrowthDraft, ScanPhase,
        ScanState,
    };
    let mut s = ScanState::default();
    let t0 = std::time::Instant::now();
    s.start("全掃中", t0);
    assert!(s.is_busy());
    assert_eq!(s.eta_secs(), None);
    s.on_progress(500, 2000, t0 + Duration::from_secs(1));
    assert!((s.ratio() - 0.25).abs() < 1e-5);
    assert_eq!(s.eta_secs(), Some(3));
    s.request_cancel();
    assert_eq!(s.phase, ScanPhase::Cancelling);
    assert_eq!(s.eta_secs(), None);
    s.finish();
    assert!(!s.is_busy());

    let mut d = GrowthDraft::default();
    d.bind_player(Some(0x1000));
    assert!(!d.dirty);
    d.set_target(85);
    assert!(d.dirty);
    assert_eq!(d.target_stat, 85);
    d.bind_player(Some(0x2000));
    assert!(!d.dirty);

    assert_eq!(normalize_search_key("オオタニ 翔平"), "おおたに翔平");
    assert_eq!(normalize_search_key("ＡＢＣ　１２３"), "abc123");
    assert!(matches_player_query("大谷 翔平", "大谷翔平"));
    assert!(matches_player_query("イチロー", "いちろー"));
    assert_eq!(format_addr_hex(0x1F3A45C0), "0x1F3A_45C0");
    assert_eq!(format_addr_hex(0x123), "0x123");
}

#[test]
fn tri_review_regressions_origlib_checked_and_l3_prune_flag() {
    use crate::ui_state::{GuardState, L3ClickResult, L3_ARM_TTL};
    // B-4：損毀 JSON 必須回 Err，絕不靜默當空陣列
    assert!(parse_lib_json_checked("{not valid json").is_err());
    assert!(parse_lib_json_checked("{}").is_err());
    assert_eq!(parse_lib_json_checked("[]").unwrap().len(), 0);

    // A-2：prune_expired_l3 僅在實際過期清除時回傳 true
    let mut g = GuardState::new();
    let t0 = std::time::Instant::now();
    assert!(!g.prune_expired_l3(t0));
    assert_eq!(g.click_l3("clear_abil", Some(0x1000), t0), L3ClickResult::Armed);
    assert!(!g.prune_expired_l3(t0 + Duration::from_secs(1)));
    assert!(g.prune_expired_l3(t0 + L3_ARM_TTL + Duration::from_millis(50)));
    assert!(!g.prune_expired_l3(t0 + L3_ARM_TTL + Duration::from_secs(1)));

    // B-3：RawByte 特殊能力區雙 nibble 必當機值檢查
    let is_crash_byte = |off: usize, val: u8| {
        let lo = (off - OFF_ABIL2) * 2;
        abil_val_causes_crash(lo, val & 0xF) || abil_val_causes_crash(lo + 1, (val >> 4) & 0xF)
    };
    assert!(is_crash_byte(OFF_ABIL2 + 1, 0x40));
    assert!(is_crash_byte(OFF_ABIL2 + 1, 0x0C));
    assert!(!is_crash_byte(OFF_ABIL2 + 1, 0x33));
    // n11..n27 變體區 0x44 / 0xCC 全數合法
    assert!(!is_crash_byte(OFF_ABIL2 + 6, 0x44));
    assert!(!is_crash_byte(OFF_ABIL2 + 6, 0xCC));
}

// ── 7. 診斷日誌（pedit.log）與 OpenProcess 錯誤診斷測試

#[test]
fn diag_buffer_dedup_sanitize_flush_cap_and_file_attach() {
    use crate::diag::{sanitize_single_line, DiagBuffer, DiagTargetKind};

    assert_eq!(sanitize_single_line("a\r\nb\nc\0d"), "a  b c d");

    let mut b = DiagBuffer::new_memory(4096);
    b.log("12:00:00.000", "attach", "fail err=5");
    b.log("12:00:00.100", "attach", "fail err=5");
    b.log("12:00:00.200", "attach", "fail err=5");
    let snap1 = b.snapshot();
    assert!(snap1.contains("[12:00:00.000] [attach] fail err=5"));
    assert!(snap1.contains("重複省略 2 次"));

    // snapshot 為純唯讀，繼續重複仍應累計為 3 次
    b.log("12:00:00.300", "attach", "fail err=5");
    b.log("12:00:01.000", "aob", "resolved ok");
    let snap2 = b.snapshot();
    assert!(snap2.contains("重複省略 3 次"));
    assert!(snap2.contains("[12:00:01.000] [aob] resolved ok"));

    // 測試 attach_file 會覆寫舊內容並補寫既有記憶體紀錄
    let tmp = std::env::temp_dir().join(format!("prospi_diag_test_{}.log", std::process::id()));
    std::fs::write(&tmp, "STALE_PREVIOUS_RUN\n").unwrap();
    b.attach_file(tmp.clone(), DiagTargetKind::TempDir).unwrap();
    b.log("12:00:02.000", "scan", "done");
    b.log("12:00:02.100", "scan", "done");
    b.flush_pending("12:00:03.000");

    let disk = std::fs::read_to_string(&tmp).unwrap();
    let _ = std::fs::remove_file(&tmp);
    assert!(!disk.contains("STALE_PREVIOUS_RUN"));
    assert!(disk.contains("[12:00:00.000] [attach] fail err=5"));
    assert!(disk.contains("[12:00:02.000] [scan] done"));
    assert!(disk.contains("重複省略 1 次"));

    // 測試大小上限保護：超出後只印一次截斷標記並停止追加
    let mut small = DiagBuffer::new_memory(64);
    small.log("00:00:00.000", "t", "short line");
    assert!(!small.is_truncated());
    small.log("00:00:01.000", "t", &"X".repeat(100));
    assert!(small.is_truncated());
    let len_after_cap = small.snapshot().len();
    small.log("00:00:02.000", "t", "should be ignored");
    assert_eq!(small.snapshot().len(), len_after_cap);
    assert!(small.snapshot().contains("已達日誌上限"));
}

#[test]
fn diag_path_temp_detection_and_user_profile_redaction() {
    use crate::diag::{is_path_in_temp, redact_user_dir};
    use std::path::Path;

    let temp = Path::new(r"C:\Users\Alice\AppData\Local\Temp");
    assert!(is_path_in_temp(
        Path::new(r"C:\users\alice\appdata\local\temp\Rar$EX00\pedit.exe"),
        temp
    ));
    assert!(is_path_in_temp(
        Path::new(r"\\?\C:\Users\Alice\AppData\Local\Temp\zip\pedit.exe"),
        temp
    ));
    assert!(!is_path_in_temp(Path::new(r"C:\Temp2\pedit.exe"), Path::new(r"C:\Temp")));
    assert!(!is_path_in_temp(temp, temp));
    assert!(!is_path_in_temp(Path::new(r"D:\prospi\pedit.exe"), temp));

    assert_eq!(
        redact_user_dir(
            r"讀取 c:\users\alice\Desktop\origlib.json 與 C:\Users\Alice\tmp 失敗",
            r"C:\Users\Alice\"
        ),
        r"讀取 %USERPROFILE%\Desktop\origlib.json 與 %USERPROFILE%\tmp 失敗"
    );
    // 自訂非 Users 前綴必須保留邊界，不可誤傷 Alice2 / Alice.bak
    assert_eq!(
        redact_user_dir(r"路徑 D:\Profiles\Alice2\Desktop\a.json", r"D:\Profiles\Alice"),
        r"路徑 D:\Profiles\Alice2\Desktop\a.json"
    );
    assert_eq!(
        redact_user_dir(r"路徑 D:\Profiles\Alice.bak\Desktop\a.json", r"D:\Profiles\Alice"),
        r"路徑 D:\Profiles\Alice.bak\Desktop\a.json"
    );
    assert_eq!(
        redact_user_dir(r"路徑 D:\Profiles\Alice\Desktop\a.json", r"D:\Profiles\Alice"),
        r"路徑 %USERPROFILE%\Desktop\a.json"
    );
    // 跨帳號提權、前綴重疊（John vs John Smith / Alice.DESKTOP-123）、含引號括號帳號名與逗號/分號保護
    assert_eq!(
        redact_user_dir(r"讀取 C:\Users\John Smith\Desktop\origlib.json 失敗", r"C:\Users\John"),
        r"讀取 %USERPROFILE%\Desktop\origlib.json 失敗"
    );
    assert_eq!(
        redact_user_dir(
            r"讀取 C:\Users\Alice.DESKTOP-123\Desktop\origlib.json 失敗",
            r"C:\Users\Alice"
        ),
        r"讀取 %USERPROFILE%\Desktop\origlib.json 失敗"
    );
    assert_eq!(
        redact_user_dir(r"讀取 C:\Users\O'Brien\Downloads\origlib.json 失敗", r"C:\Users\Admin"),
        r"讀取 %USERPROFILE%\Downloads\origlib.json 失敗"
    );
    assert_eq!(
        redact_user_dir(r"讀取 C:\Users\Bob, 改用 .\origlib.json", r"C:\Users\Admin"),
        r"讀取 %USERPROFILE%, 改用 .\origlib.json"
    );
    // 跨帳號提權、8.3 短路徑、正斜線、Debug 跳脫、含空白帳號名與 Cargo registry panic 路徑
    assert_eq!(
        redact_user_dir(r"讀取 C:\Users\Bob\Desktop\pedit\origlib.json 失敗", r"C:\Users\Admin"),
        r"讀取 %USERPROFILE%\Desktop\pedit\origlib.json 失敗"
    );
    assert_eq!(
        redact_user_dir(
            r"讀取 C:\Users\JOHNSM~1\AppData\Local\Temp\Rar$EX00\origlib.json 失敗",
            r"C:\Users\John Smith"
        ),
        r"讀取 %USERPROFILE%\AppData\Local\Temp\Rar$EX00\origlib.json 失敗"
    );
    assert_eq!(
        redact_user_dir(
            r"讀取 C:\Users\John Smith\Desktop\origlib.json 失敗",
            r"C:\Users\Admin"
        ),
        r"讀取 %USERPROFILE%\Desktop\origlib.json 失敗"
    );
    assert_eq!(
        redact_user_dir("讀取 C:/Users/Alice/Desktop/origlib.json 失敗", r"C:\Users\Alice"),
        "讀取 %USERPROFILE%/Desktop/origlib.json 失敗"
    );
    assert_eq!(
        redact_user_dir(
            &format!("failed to open {:?}", r"C:\Users\Alice\Desktop\origlib.json"),
            r"C:\Users\Alice"
        ),
        "failed to open \"%USERPROFILE%\\\\Desktop\\\\origlib.json\""
    );
    assert_eq!(
        redact_user_dir(
            r"at C:\Users\aa666\.cargo\registry\src\index.crates.io\gpui\src\lib.rs:42:10: boom",
            r"C:\Users\Player1"
        ),
        r"at %USERPROFILE%\.cargo\registry\src\index.crates.io\gpui\src\lib.rs:42:10: boom"
    );
    assert_eq!(
        redact_user_dir(r"讀取 C:\Users\Alice 失敗，改用 D:\tmp\a.json", ""),
        r"讀取 %USERPROFILE% 失敗，改用 D:\tmp\a.json"
    );
    assert_eq!(
        redact_user_dir(r"讀取 C:\Users\小明\Desktop\origlib.json 失敗", r"C:\Users\小明"),
        r"讀取 %USERPROFILE%\Desktop\origlib.json 失敗"
    );
    assert_eq!(redact_user_dir(r"路徑 C:\Users\", ""), r"路徑 C:\Users\");
    assert_eq!(redact_user_dir("無路徑", ""), "無路徑");
}

#[test]
fn process_open_error_format_multi_pid_picker_and_pe_timestamp() {
    use crate::diag::{is_elevated, windows_version_string};

    let m_user = format_open_process_error(17284, 5, Some(false));
    assert!(m_user.contains("pid 17284"));
    assert!(m_user.contains("err=5"));
    assert!(m_user.contains("以系統管理員身分執行"));

    let m_admin = format_open_process_error(17284, 5, Some(true));
    assert!(m_admin.contains("err=5"));
    assert!(m_admin.contains("已為管理員"));

    let m_unk = format_open_process_error(17284, 5, None);
    assert!(m_unk.contains("err=5"));

    let m_dead = format_open_process_error(17284, 87, Some(false));
    assert!(m_dead.contains("err=87"));

    let m_other = format_open_process_error(17284, 299, Some(false));
    assert_eq!(m_other, "OpenProcess 失敗 (pid 17284, err=299)");

    let pe_denied = format_pe_read_error(17284, 5);
    assert!(pe_denied.contains("pid 17284"));
    assert!(pe_denied.contains("err=5"));
    assert!(pe_denied.contains("防毒或反作弊"));
    assert_eq!(
        format_pe_read_error(17284, 299),
        "讀取遊戲 PE Header 失敗 (pid 17284, err=299)"
    );

    assert_eq!(format_probe_result(Ok(())), "OK");
    assert_eq!(format_probe_result(Err(5)), "Err(5)");

    // 多行程失敗時優先回報最具行動力的 err=5
    let picked = pick_attach_error(&[
        (100, 87, "err87".into()),
        (200, 5, "err5".into()),
        (300, 0, "mod0".into()),
    ]);
    assert_eq!(picked, "err5");
    assert_eq!(
        pick_attach_error(&[(100, 87, "first".into()), (200, 299, "last".into())]),
        "last"
    );
    assert!(!pick_attach_error(&[]).is_empty());

    // PE TimeDateStamp 解析與邊界防呆
    let mut hdr = vec![0u8; 0x100];
    hdr[0..2].copy_from_slice(b"MZ");
    hdr[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    hdr[0x80..0x84].copy_from_slice(b"PE\0\0");
    hdr[0x88..0x8C].copy_from_slice(&0x6926_1234u32.to_le_bytes());
    assert_eq!(pe_timestamp(&hdr), Some(0x6926_1234));
    assert_eq!(pe_timestamp(&hdr[..0x30]), None);
    hdr[0x3C..0x40].copy_from_slice(&0xFFFF_FFFCu32.to_le_bytes());
    assert_eq!(pe_timestamp(&hdr), None);

    // Windows 實機環境探針基本 smoke test（不觸碰任何外部行程）
    assert!(is_elevated().is_some());
    assert!(windows_version_string().starts_with("Windows "));
}
