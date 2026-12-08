//! 滑桿雙向同步與 80ms 節流寫入處理器。

use super::PeditApp;
use crate::engine::PlayerWriteOp;
use crate::player::{SPEED_UI_MAX, STAT_UI_MAX};
use gpui_kit::{component::slider::SliderState, Context, Entity, Window};
use std::time::{Duration, Instant};

impl PeditApp {
    fn should_dispatch_slider(&mut self, key: &'static str, changed: bool, force: bool) -> bool {
        let now = Instant::now();
        if force {
            let had_pending = self.pending_slider_flush.remove(key);
            if changed || had_pending {
                self.last_slider_send.insert(key, now);
                return true;
            }
            return false;
        }
        if !changed {
            return false;
        }
        let ready = self
            .last_slider_send
            .get(key)
            .is_none_or(|&t| now.saturating_duration_since(t) >= Duration::from_millis(80));
        if ready {
            self.pending_slider_flush.remove(key);
            self.last_slider_send.insert(key, now);
            true
        } else {
            self.pending_slider_flush.insert(key);
            false
        }
    }

    pub(crate) fn sync_sliders_from_cur(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ref pl) = self.cur else {
            return;
        };
        let mut sync_one = |key: &'static str, ent: &Entity<SliderState>, val: f32| {
            if self.active_drag_slider != Some(key) {
                ent.update(cx, |s, cx| s.set_value(val, window, cx));
            }
        };
        sync_one("speed", &self.sliders.speed, pl.speed.clamp(80, SPEED_UI_MAX) as f32);
        sync_one("stamina", &self.sliders.stamina, pl.stamina.min(99) as f32);
        const STAT_KEYS: [&str; 8] = [
            "stat_0", "stat_1", "stat_2", "stat_3", "stat_4", "stat_5", "stat_6", "stat_7",
        ];
        const FIELD_KEYS: [&str; 8] = [
            "field_0", "field_1", "field_2", "field_3", "field_4", "field_5", "field_6", "field_7",
        ];
        for i in 0..8 {
            sync_one(
                STAT_KEYS[i],
                &self.sliders.stats[i],
                pl.stats[i].clamp(1, STAT_UI_MAX) as f32,
            );
            sync_one(FIELD_KEYS[i], &self.sliders.field[i], pl.field[i].min(99) as f32);
        }
        sync_one(
            "growth_target",
            &self.sliders.growth_target,
            self.growth_draft.target_stat as f32,
        );
        sync_one("trust", &self.sliders.trust, pl.trust.min(200) as f32);
        sync_one("energy", &self.sliders.energy, pl.energy.min(500) as f32);
        sync_one("academic", &self.sliders.academic, pl.academic.clamp(25, 75) as f32);
        sync_one(
            "recruit_eval",
            &self.sliders.recruit_eval,
            pl.recruit_eval.min(511) as f32,
        );
        sync_one("item", &self.sliders.item, pl.item.min(9) as f32);
        sync_one("book", &self.sliders.book, pl.book.min(9) as f32);
        sync_one("defense", &self.sliders.defense, pl.defense.min(99) as f32);
    }

    // ── 滑桿事件處理

    pub(super) fn on_slider_speed(&mut self, v: f32, force: bool, cx: &mut Context<Self>) {
        let nv = (v.round() as u16).clamp(80, SPEED_UI_MAX);
        let Some((old, stamina, pack_hi)) = self.cur.as_mut().map(|c| {
            let old = c.speed;
            c.speed = nv;
            (old, c.stamina, c.pack_hi)
        }) else {
            return;
        };
        if self.should_dispatch_slider("speed", old != nv, force) {
            let sync_growth = self.should_sync_growth();
            self.dispatch_write(
                "speed",
                "球速",
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::Pack {
                    speed: nv,
                    stamina,
                    pack_hi,
                    sync_growth,
                },
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(super) fn on_slider_stamina(&mut self, v: f32, force: bool, cx: &mut Context<Self>) {
        let nv = (v.round() as u16).min(99);
        let Some((old, speed, pack_hi)) = self.cur.as_mut().map(|c| {
            let old = c.stamina;
            c.stamina = nv;
            (old, c.speed, c.pack_hi)
        }) else {
            return;
        };
        if self.should_dispatch_slider("stamina", old != nv, force) {
            let sync_growth = self.should_sync_growth();
            self.dispatch_write(
                "stamina",
                "耐力",
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::Pack {
                    speed,
                    stamina: nv,
                    pack_hi,
                    sync_growth,
                },
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(super) fn on_slider_stat(
        &mut self,
        idx: usize,
        key: &'static str,
        v: f32,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        let nv = (v.round() as u8).clamp(1, STAT_UI_MAX);
        let Some(old) = self.cur.as_mut().map(|c| {
            let old = c.stats[idx];
            c.stats[idx] = nv;
            old
        }) else {
            return;
        };
        if self.should_dispatch_slider(key, old != nv, force) {
            let sync_growth = self.should_sync_growth();
            self.dispatch_write(
                key,
                crate::player::STAT_NAMES[idx],
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::Stat {
                    idx,
                    val: nv,
                    sync_growth,
                },
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(super) fn on_slider_growth_target(&mut self, v: f32, _force: bool, cx: &mut Context<Self>) {
        self.growth_draft.set_target(v.round() as i32);
        cx.notify();
    }

    pub(super) fn on_slider_trust(&mut self, v: f32, force: bool, cx: &mut Context<Self>) {
        let nv = (v.round() as u8).min(200);
        let Some(old) = self.cur.as_mut().map(|c| {
            let old = c.trust;
            c.trust = nv;
            old
        }) else {
            return;
        };
        if self.should_dispatch_slider("trust", old != nv, force) {
            self.dispatch_write(
                "trust",
                "信賴度",
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::Trust { val: nv },
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(super) fn on_slider_energy(&mut self, v: f32, force: bool, cx: &mut Context<Self>) {
        let nv = (v.round() as u16).min(500);
        let Some(old) = self.cur.as_mut().map(|c| {
            let old = c.energy;
            c.energy = nv;
            old
        }) else {
            return;
        };
        if self.should_dispatch_slider("energy", old != nv, force) {
            self.dispatch_write(
                "energy",
                "體力",
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::Energy { val: nv },
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(super) fn on_slider_academic(&mut self, v: f32, force: bool, cx: &mut Context<Self>) {
        let nv = (v.round() as u8).clamp(25, 75);
        let Some(old) = self.cur.as_mut().map(|c| {
            let old = c.academic;
            c.academic = nv;
            old
        }) else {
            return;
        };
        if self.should_dispatch_slider("academic", old != nv, force) {
            self.dispatch_write(
                "academic",
                "學力",
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::Academic { val: nv },
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(super) fn on_slider_recruit_eval(&mut self, v: f32, force: bool, cx: &mut Context<Self>) {
        let nv = (v.round() as u16).min(511);
        let Some(old) = self.cur.as_mut().map(|c| {
            let old = c.recruit_eval;
            c.recruit_eval = nv;
            old
        }) else {
            return;
        };
        if self.should_dispatch_slider("recruit_eval", old != nv, force) {
            self.dispatch_write(
                "recruit_eval",
                "招募評價",
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::RecruitEval { val: nv },
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(super) fn on_slider_item(&mut self, v: f32, force: bool, cx: &mut Context<Self>) {
        let nv = (v.round() as u8).min(9);
        let Some(old) = self.cur.as_mut().map(|c| {
            let old = c.item;
            c.item = nv;
            old
        }) else {
            return;
        };
        if self.should_dispatch_slider("item", old != nv, force) {
            self.dispatch_write(
                "item",
                "球棒已用次數",
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::Item { item: nv },
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(super) fn on_slider_book(&mut self, v: f32, force: bool, cx: &mut Context<Self>) {
        let nv = (v.round() as u8).min(9);
        let Some(old) = self.cur.as_mut().map(|c| {
            let old = c.book;
            c.book = nv;
            old
        }) else {
            return;
        };
        if self.should_dispatch_slider("book", old != nv, force) {
            self.dispatch_write(
                "book",
                "書籍已用次數",
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::Book { book: nv },
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(super) fn on_slider_defense(&mut self, v: f32, force: bool, cx: &mut Context<Self>) {
        let nv = (v.round() as u8).min(99);
        let Some(old) = self.cur.as_mut().map(|c| {
            let old = c.defense;
            c.defense = nv;
            old
        }) else {
            return;
        };
        if self.should_dispatch_slider("defense", old != nv, force) {
            let sync_growth = self.should_sync_growth();
            self.dispatch_write(
                "defense",
                "投手適性",
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::Defense {
                    val: nv,
                    sync_growth,
                },
                cx,
            );
        } else {
            cx.notify();
        }
    }

    pub(super) fn on_slider_field(
        &mut self,
        idx: usize,
        key: &'static str,
        v: f32,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        let nv = (v.round() as u8).min(99);
        let Some(old) = self.cur.as_mut().map(|c| {
            let old = c.field[idx];
            c.field[idx] = nv;
            old
        }) else {
            return;
        };
        if self.should_dispatch_slider(key, old != nv, force) {
            let sync_growth = self.should_sync_growth();
            self.dispatch_write(
                key,
                crate::player::FIELD_NAMES[idx],
                format!("{old}"),
                format!("{nv}"),
                PlayerWriteOp::Field {
                    idx,
                    val: nv,
                    sync_growth,
                },
                cx,
            );
        } else {
            cx.notify();
        }
    }

}
