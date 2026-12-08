//! 名冊列表模型、模式切換、副本合併、隊伍改名與選手／候選人選取邏輯。

use super::{AppMode, EditTab, KoshienView, PeditApp, RosterRowItem};
use crate::player::{save_teams, teams_path};
use crate::ui::theme::pos_meta;
use crate::ui_state::matches_player_query;
use gpui_kit::{App, Context, Window};
use std::collections::HashMap;
use std::time::Instant;

impl PeditApp {
    pub(crate) fn switch_mode(&mut self, mode: AppMode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        if self.scan.is_busy() {
            self.bridge.cancel_scan();
            self.scan.finish();
        }
        self.mode = mode;
        self.guard.on_context_changed();
        self.inline_picker = None;
        self.selected_addr = None;
        self.selected_roster_idx = None;
        self.selected_cand_idx = None;
        self.cur = None;
        self.growth_base = None;
        self.growth_exp = None;
        self.speed_thresholds = None;
        self.players.clear();
        self.roster_rows_cache.clear();
        self.reload_list(false, cx);
        cx.notify();
    }

    pub(crate) fn switch_koshien_view(&mut self, view: KoshienView, cx: &mut Context<Self>) {
        if self.koshien_view == view {
            return;
        }
        self.koshien_view = view;
        self.guard.on_context_changed();
        self.inline_picker = None;
        self.selected_addr = None;
        self.selected_roster_idx = None;
        self.selected_cand_idx = None;
        self.cur = None;
        self.bridge.query_mode_snapshot();
        if view == KoshienView::Recruit {
            if self.active_tab == EditTab::Pitches {
                self.active_tab = EditTab::Abilities;
            }
            self.bridge.load_recruit_regions();
            if let Some(r) = self.recruit_region {
                self.bridge.load_recruit_candidates(r);
            }
        } else {
            self.bridge.load_koshien_roster(false);
        }
        self.rebuild_roster_rows(cx);
        cx.notify();
    }

    pub(crate) fn reload_list(&mut self, allow_koshien_fallback: bool, cx: &mut Context<Self>) {
        self.bridge.query_mode_snapshot();
        match self.mode {
            AppMode::Koshien => {
                if self.koshien_view == KoshienView::Recruit {
                    self.bridge.load_recruit_regions();
                    if let Some(r) = self.recruit_region {
                        self.bridge.load_recruit_candidates(r);
                    }
                } else {
                    if allow_koshien_fallback {
                        self.scan.start("搜尋栄冠名單中…", Instant::now());
                    }
                    self.bridge.load_koshien_roster(allow_koshien_fallback);
                }
            }
            AppMode::StarProtag => {
                self.scan.start("搜尋明星主角中…", Instant::now());
                self.bridge.load_star_protagonist();
            }
            AppMode::StarFull => {
                self.scan.start("全記憶體掃描中…", Instant::now());
                self.bridge.scan_all_players();
            }
        }
        cx.notify();
    }

    pub(crate) fn select_roster_player(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pl) = self.players.get(index).cloned() else {
            return;
        };
        self.guard.on_context_changed();
        self.active_drag_slider = None;
        self.inline_picker = None;
        self.research_loaded_byte = None;
        self.selected_roster_idx = Some(index);
        self.selected_cand_idx = None;
        self.selected_addr = Some(pl.addr);
        self.cur = Some(pl.clone());
        self.growth_base = None;
        self.growth_exp = None;
        self.speed_thresholds = None;
        self.growth_draft.bind_player(Some(pl.addr));
        self.sync_sliders_from_cur(window, cx);
        self.bridge.reload_player(pl.addr, pl.name);
        cx.notify();
    }

    pub(crate) fn select_candidate(
        &mut self,
        cand_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(c) = self.recruit_candidates.get(cand_idx).cloned() else {
            return;
        };
        self.guard.on_context_changed();
        self.active_drag_slider = None;
        self.inline_picker = None;
        self.research_loaded_byte = None;
        self.selected_cand_idx = Some(cand_idx);
        self.selected_roster_idx = None;
        self.selected_addr = Some(c.player.addr);
        if self.active_tab == EditTab::Pitches {
            self.active_tab = EditTab::Abilities;
        }
        self.cur = Some(c.player.clone());
        self.growth_base = None;
        self.growth_exp = None;
        self.speed_thresholds = None;
        self.growth_draft.bind_player(Some(c.player.addr));
        self.sync_sliders_from_cur(window, cx);
        self.bridge.reload_player(c.player.addr, c.player.name);
        cx.notify();
    }

    pub(crate) fn rebuild_dups(&mut self) {
        self.dup_rep.clear();
        let mut group: HashMap<(u8, String), Vec<usize>> = HashMap::new();
        for (i, pl) in self.players.iter().enumerate() {
            group.entry((pl.team, pl.name.clone())).or_default().push(i);
        }
        for (k, mut idxs) in group {
            idxs.sort_by_key(|&i| self.players[i].addr);
            let rep = idxs
                .iter()
                .copied()
                .find(|&i| self.growth_owners.contains(&self.players[i].addr))
                .unwrap_or(idxs[0]);
            self.dup_rep.insert(k, (rep, idxs.len()));
        }
    }

    pub(crate) fn siblings_of_current(&self) -> Vec<usize> {
        let Some(ref cur) = self.cur else {
            return Vec::new();
        };
        if self.is_candidate_mode() {
            return Vec::new();
        }
        let mut v: Vec<usize> = (0..self.players.len())
            .filter(|&i| self.players[i].team == cur.team && self.players[i].name == cur.name)
            .collect();
        v.sort_by_key(|&i| self.players[i].addr);
        v
    }

    pub(crate) fn step_copy(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let sibs = self.siblings_of_current();
        if sibs.len() <= 1 {
            return;
        }
        let k = sibs
            .iter()
            .position(|&i| Some(i) == self.selected_roster_idx)
            .unwrap_or(0);
        let next = ((k as isize + delta).rem_euclid(sibs.len() as isize)) as usize;
        let idx = sibs[next];
        self.select_roster_player(idx, window, cx);
        self.set_toast(
            format!(
                "已切換到副本 {}/{}（{:#X}）",
                next + 1,
                sibs.len(),
                self.players[idx].addr
            ),
            false,
        );
    }

    pub(crate) fn rebuild_roster_rows(&mut self, cx: &App) {
        let q = self.search_input.read(cx).value().to_string();
        let mut rows = Vec::new();

        if self.mode == AppMode::Koshien && self.koshien_view == KoshienView::Recruit {
            for (ci, cand) in self.recruit_candidates.iter().enumerate() {
                let pl = &cand.player;
                if !matches_player_query(&pl.name, &q) {
                    continue;
                }
                if self.only_pitchers && pl.pos != 0 {
                    continue;
                }
                rows.push(RosterRowItem::CandidateRow { cand_idx: ci });
            }
            self.roster_rows_cache = rows;
            return;
        }

        let raw_koshien = self.mode == AppMode::Koshien && self.koshien_view == KoshienView::Raw;
        if raw_koshien {
            for (i, pl) in self.players.iter().enumerate() {
                if !matches_player_query(&pl.name, &q) {
                    continue;
                }
                if self.only_pitchers && pl.pos != 0 {
                    continue;
                }
                if let Some(g) = self.grade_filter {
                    if pl.grade != g {
                        continue;
                    }
                }
                rows.push(RosterRowItem::PlayerRow {
                    index: i,
                    raw_idx: Some(i),
                    copies: 1,
                    is_star: self.growth_owners.contains(&pl.addr),
                });
            }
            self.roster_rows_cache = rows;
            return;
        }

        let mut order: Vec<usize> = (0..self.players.len())
            .filter(|&i| {
                let pl = &self.players[i];
                matches_player_query(&pl.name, &q)
                    && !(self.only_pitchers && pl.pos != 0)
                    && (self.mode != AppMode::Koshien
                        || self.grade_filter.is_none_or(|g| pl.grade == g))
            })
            .collect();

        order.sort_by_key(|&i| {
            let pl = &self.players[i];
            let strength = if pl.pos == 0 {
                pl.speed as i32
            } else {
                pl.stats[0] as i32
            };
            (pl.pos, -strength)
        });

        let mut copies_map: HashMap<usize, usize> = HashMap::new();
        if self.merge_dups {
            order.retain(|&i| {
                let pl = &self.players[i];
                match self.dup_rep.get(&(pl.team, pl.name.clone())) {
                    Some(&(rep, n)) if rep == i => {
                        copies_map.insert(i, n);
                        true
                    }
                    Some(_) => false,
                    None => true,
                }
            });
        }

        if self.mode == AppMode::Koshien {
            let mut by_pos: Vec<(u8, Vec<usize>)> = Vec::new();
            for i in order {
                let pos = self.players[i].pos;
                if let Some(last) = by_pos.last_mut() {
                    if last.0 == pos {
                        last.1.push(i);
                        continue;
                    }
                }
                by_pos.push((pos, vec![i]));
            }
            for (pos, idxs) in by_pos {
                let (_, _, _, full, _) = pos_meta(pos);
                rows.push(RosterRowItem::SectionHeader {
                    title: full.to_string(),
                    count: idxs.len(),
                });
                for i in idxs {
                    let pl = &self.players[i];
                    rows.push(RosterRowItem::PlayerRow {
                        index: i,
                        raw_idx: None,
                        copies: copies_map.get(&i).copied().unwrap_or(1),
                        is_star: self.growth_owners.contains(&pl.addr),
                    });
                }
            }
        } else {
            let mut by_team: std::collections::BTreeMap<u8, Vec<usize>> =
                std::collections::BTreeMap::new();
            for i in order {
                by_team.entry(self.players[i].team).or_default().push(i);
            }
            let searching = !q.trim().is_empty();
            for (tid, idxs) in by_team {
                let hint_player = idxs
                    .first()
                    .map(|&i| self.players[i].name.clone())
                    .unwrap_or_default();
                let title = self
                    .teams
                    .get(&tid)
                    .cloned()
                    .unwrap_or_else(|| format!("隊伍 {tid}（{hint_player}…）"));
                let expanded = searching || !self.collapsed_teams.contains(&tid);
                rows.push(RosterRowItem::TeamHeader {
                    tid,
                    title,
                    count: idxs.len(),
                    expanded,
                    hint_player,
                });
                if self.rename_team == Some(tid) {
                    rows.push(RosterRowItem::TeamRenameRow { tid });
                }
                if expanded {
                    for i in idxs {
                        let pl = &self.players[i];
                        rows.push(RosterRowItem::PlayerRow {
                            index: i,
                            raw_idx: None,
                            copies: copies_map.get(&i).copied().unwrap_or(1),
                            is_star: self.growth_owners.contains(&pl.addr),
                        });
                    }
                }
            }
        }

        self.roster_rows_cache = rows;
    }

    pub(crate) fn commit_team_rename(&mut self, cx: &mut Context<Self>) {
        let Some(tid) = self.rename_team.take() else {
            return;
        };
        let v = self.team_rename_input.read(cx).value().trim().to_string();
        if v.is_empty() {
            self.teams.remove(&tid);
        } else {
            self.teams.insert(tid, v);
        }
        match save_teams(&teams_path(), &self.teams) {
            Ok(()) => self.set_toast(format!("已儲存隊名 → {}", teams_path().display()), false),
            Err(e) => self.set_toast(e, true),
        }
        self.rebuild_roster_rows(cx);
        cx.notify();
    }

}
