// Доступность окон шелла: обход клавишей Tab с кольцом фокуса и дерево для экранного диктора.
// Модель (роль, имя, значение, рамка) собирают помощники Ui (yarro_px::a11y); здесь — клавиши, нажатие выбранного и (за флагом `a11y`)
// отдача дерева через AccessKit по AT-SPI. Сейчас охвачено окно настроек: самое большое; остальное — по тому же образцу.

use crate::app::{App, SKind};
use crate::ui::Act;
use yarro_px::a11y::{self, Role};
use yarro_px::gfx::R;
use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym};

/// собрана ли поддержка экранного диктора (cargo feature `a11y`)
pub fn compiled() -> bool {
    cfg!(feature = "a11y")
}

/// шаги обхода
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Next,
    Prev,
    Activate,
    Left,
    Right,
}

impl App {
    /// клавиши обхода в окне настроек; true — клавиша обработана
    pub fn a11y_key(&mut self, e: &KeyEvent) -> bool {
        let nav = match e.keysym {
            Keysym::Tab if self.mods.shift => Nav::Prev,
            Keysym::ISO_Left_Tab => Nav::Prev,
            Keysym::Tab => Nav::Next,
            Keysym::Return | Keysym::KP_Enter | Keysym::space => Nav::Activate,
            Keysym::Left => Nav::Left,
            Keysym::Right => Nav::Right,
            _ => return false,
        };
        self.a11y_nav(nav)
    }

    /// то же без клавиатуры: из теста (testdrive.rs) и от экранного диктора
    pub fn a11y_nav(&mut self, nav: Nav) -> bool {
        match nav {
            Nav::Next | Nav::Prev => {
                let nodes = self.st.a11y_nodes.borrow().clone();
                self.st.a11y_focus = a11y::step(&nodes, self.st.a11y_focus, if nav == Nav::Prev { -1 } else { 1 });
                self.a11y_reveal();
                self.dirty(&SKind::Modal);
                true
            }
            Nav::Activate if self.st.a11y_focus.is_some() => {
                self.a11y_activate();
                true
            }
            Nav::Left | Nav::Right if self.st.a11y_focus.is_some() => self.a11y_slide(if nav == Nav::Left { -1 } else { 1 }),
            _ => false,
        }
    }

    /// выбранный узел: роль и имя (для теста и диктора)
    pub fn a11y_focus_name(&self) -> Option<String> {
        self.st.a11y_focus.and_then(|i| self.st.a11y_nodes.borrow().get(i).map(|n| format!("{:?}:{}", n.role, n.name)))
    }

    /// выбранный узел оказался за краем страницы: прокрутить к нему (боковой список прокручивается своим колесом)
    fn a11y_reveal(&mut self) {
        let Some(n) = self.st.a11y_focus.and_then(|i| self.st.a11y_nodes.borrow().get(i).cloned()) else { return };
        let (w, h) = crate::settings::SIZE;
        let sw = crate::settings::SIDE_W;
        let body = crate::settings::body_rect(w, h, sw);
        // боковой список прокручивается своим колесом; в зеркальной раскладке он справа, и слева направо рамка считается отражённой
        let lx = if yarro_px::i18n::rtl() { w - n.rect.right() } else { n.rect.x };
        if lx < body.x - 8 {
            return;
        }
        let off = crate::settings::scroll_of(&self.st);
        let (top, bottom) = (body.y + 8, body.bottom() - 8);
        let want = if n.rect.y < top { off - (top - n.rect.y) } else if n.rect.bottom() > bottom { off + (n.rect.bottom() - bottom) } else { return };
        let max = (self.st.sscroll_h.get() - body.h).max(0);
        self.st.sscroll = (want.clamp(0, max), self.st.stab);
    }

    /// зона, что лежит под центром узла (последняя зарегистрированная — верхняя)
    fn a11y_zone_at(&self, n: &a11y::Node) -> Option<(u32, Act, R)> {
        let (cx, cy) = (n.rect.x + n.rect.w / 2, n.rect.y + n.rect.h / 2);
        self.surfs.iter().filter(|(_, s)| s.kind == SKind::Modal).find_map(|(sid, s)| s.zones.iter().rev().find(|z| z.r.contains(cx as f64, cy as f64)).map(|z| (*sid, z.act.clone(), z.r)))
    }

    /// нажать выбранный узел так, как нажала бы мышь
    pub fn a11y_activate(&mut self) {
        let Some(n) = self.st.a11y_focus.and_then(|i| self.st.a11y_nodes.borrow().get(i).cloned()) else { return };
        match n.role {
            Role::TextInput => {
                // поле: фокус ввода тем же путём, что и щелчок
            }
            Role::Heading => return,
            _ => {}
        }
        if let Some((sid, act, r)) = self.a11y_zone_at(&n) {
            self.on_click(act, 0x110, sid, r, false);
        }
    }

    /// стрелки на ползунке: на одно деление
    fn a11y_slide(&mut self, dir: i32) -> bool {
        let Some(n) = self.st.a11y_focus.and_then(|i| self.st.a11y_nodes.borrow().get(i).cloned()) else { return false };
        if n.role != Role::Slider {
            return false;
        }
        if let Some((_, Act::SSlider(key, _, _, segs), _)) = self.a11y_zone_at(&n) {
            let step = 1.0 / segs.max(1) as f32;
            self.slider_set(key, (n.fraction + dir as f32 * step).clamp(0.0, 1.0));
            self.dirty(&SKind::Modal);
            return true;
        }
        false
    }
}

impl App {
    /// просьба экранного диктора: сфокусировать узел или нажать его
    pub fn a11y_request(&mut self, idx: usize, click: bool) {
        if idx >= self.st.a11y_nodes.borrow().len() {
            return;
        }
        self.st.a11y_focus = Some(idx);
        self.a11y_reveal();
        if click {
            self.a11y_activate();
        }
        self.dirty(&SKind::Modal);
    }

    /// после отрисовки окна настроек: дерево — диктору (мост создаётся при первом открытии)
    pub fn a11y_sync(&mut self) {
        #[cfg(feature = "a11y")]
        {
            if self.st.modal != Some(crate::app::Modal::Settings) {
                self.a11y.blur();
                return;
            }
            let title = crate::i18n::tr("настройки").to_string();
            // the sender is cloned only when the tree goes out: a clone dropped unused pings calloop's channel
            // (PingOnDrop), the ping wakes the loop, the loop flushes again: yarrod spun ~3,000 times a second
            // with the settings open (trace on the first real install)
            let tx = &self.tx;
            self.a11y.frame(&self.st.a11y_nodes.borrow(), self.st.a11y_focus, self.st.stab, &title, move || {
                let tx = tx.clone();
                Box::new(move |idx, click| {
                    let _ = tx.send(crate::app::Msg::A11y(idx, click));
                })
            });
        }
    }
}

#[cfg(test)]
mod spin_tests {
    /// calloop's channel pings the loop when a Sender is dropped (to notice the last one going): a clone made per
    /// frame and dropped unused wakes the loop, which flushes a frame again. yarrod spun ~3,000 times a second
    #[test]
    fn a_dropped_sender_clone_wakes_the_loop_so_no_frame_path_clones_one() {
        use calloop::{EventLoop, channel};
        use std::time::{Duration, Instant};
        let mut ev: EventLoop<u32> = EventLoop::try_new().unwrap();
        let (tx, rx) = channel::channel::<()>();
        ev.handle().insert_source(rx, |_, _, n: &mut u32| *n += 1).unwrap();
        let mut n = 0;
        drop(tx.clone());
        let t = Instant::now();
        ev.dispatch(Some(Duration::from_secs(2)), &mut n).unwrap();
        assert!(t.elapsed() < Duration::from_secs(1), "a dropped clone woke the loop at once");
        // the frame path: a11y_sync clones the sender only inside the factory, which runs when the tree goes out
        let src = include_str!("a11y.rs");
        let body = &src[src.find("pub fn a11y_sync").unwrap()..src.find("mod spin_tests").unwrap()];
        assert!(!body.contains("self.tx.clone()"), "a11y_sync clones the sender every frame again");
    }
}
