// Тик шелла: раз в секунду (100 мс, пока что-то движется) — часы, датчики, батарея, файл
// настроек, обновления; таймеры простоя (замок, гашение экрана).

use crate::app::*;
use crate::clock::local_now;
use crate::proc::reap_inherited;
use std::time::{Duration, Instant};

impl App {
    // ── тик: часы, датчики, файл настроек ───────────────────────────────────
    pub(crate) fn tick_interval(&self) -> Duration {
        let fast = !self.st.notifs.popups.is_empty() || self.st.osd.is_some() || self.st.field_focus.is_some() || self.st.modal == Some(Modal::Launcher) || self.st.walls.set_at.is_some() || self.st.walls.leaving.is_some();
        let fast = fast || self.st.upd.busy.is_some() || self.st.dock_leave.is_some() || !self.st.dock_bounce.is_empty();
        // заблокированный экран: четыре тика в секунду (мигание курсора — раз в полсекунды, часы — раз в секунду), а не десять
        let ms = if fast { 100 } else if self.jelly_on() { 125 } else if self.st.locked { 250 } else { 1000 };
        // текст песни с метками: следующий тик — к смене строки, а не через секунду
        let next = self.lyrics_live().then(|| self.st.lyrics.next_in(self.st.media.now_pos())).flatten().map(|s| (s * 1000.0) as u64 + 20);
        Duration::from_millis(next.map_or(ms, |n| n.clamp(40, ms)))
    }

    /// знак yarro на виду и движение включено: страница «о шелле», мастер первой настройки, экран блокировки
    pub(crate) fn jelly_on(&self) -> bool {
        self.st.set.anim() && (self.st.locked_at.is_some_and(|t| self.st.locked && t.elapsed().as_secs() < 45) || (self.st.modal == Some(Modal::Settings) && (self.st.stab == "about" || self.st.welcome.is_some())))
    }

    /// всплывашка показывает текст песни с метками времени, и трек играет
    fn lyrics_live(&self) -> bool {
        self.st.lyrics.synced && self.st.media.playing() && matches!(crate::popups::media_view(&self.st), "lyrics" | "both") && self.st.popup_is("media")
    }

    /// батарея садится: одно уведомление на 10% и одно на 5%, пока не поставят на зарядку
    pub(crate) fn bat_check(&mut self) {
        self.quip_power();
        self.power_policy();
        let Some(b) = self.st.sys.bat else { return };
        if b.charging || b.plugged {
            self.st.bat_warn = 0;
            return;
        }
        let lvl = if b.pct <= 5 { 2 } else if b.pct <= 10 { 1 } else { 0 };
        if lvl > self.st.bat_warn {
            self.st.bat_warn = lvl;
            let left = b.mins.map(|m| crate::tf!("осталось {} мин", "{} min left", "faltam {} min", m)).unwrap_or_default();
            self.toast_note(&crate::tf!("батарея {}%", "battery {}%", "bateria {}%", b.pct), if left.is_empty() { "подключи зарядку" } else { &left });
        }
    }

    pub(crate) fn tick(&mut self) {
        self.walls_set_tick();
        // переход обоев закончился: прежняя картинка больше не нужна (до 33 МБ на 4K)
        if self.st.wall_prev.is_some() && self.st.wall_changed.elapsed() > crate::wall::TRANSITION {
            self.st.wall_prev = None;
        }
        reap_inherited();
        self.caffeine_tick();
        // тихие часы наступили или кончились: значки колокольчика меняются сами
        let dnd = crate::notif::dnd_on(&self.st.set);
        if dnd != self.st.dnd_shown {
            self.st.dnd_shown = dnd;
            self.dirty(&SKind::Bar);
            self.dirty(&SKind::Popup);
        }
        // запись экрана началась или кончилась (xcy-shot record): точка в баре
        let rec = crate::recording::running().is_some();
        if rec != self.st.recording {
            self.st.recording = rec;
            self.dirty(&SKind::Bar);
        }
        let now = Instant::now();
        // служба с окнами паролей, показом экрана и дисками упала — поднять заново (ей никто больше не следит)
        if now.duration_since(self.agents_seen) >= Duration::from_secs(20) {
            self.agents_seen = now;
            if crate::proc::have("yarro-agents") && !crate::agents::alive() {
                App::spawn(&["yarro-agents".to_string()]);
            }
        }
        // старт позади (конфиги, темы значков, шрифты, все модули) или окно закрыто полминуты
        // назад: их код больше не исполняется — из памяти; нужное вернётся из кеша страниц
        // и дальше раз в три минуты, пока шелл простаивает: часы и тик каждую секунду возвращают в память одни и те же
        // страницы кода, а в покое им нужна лишь малая часть; возврат из кеша страниц — доли миллисекунды
        if self.shed_at.is_some_and(|t| now >= t) && self.st.modal.is_none() && self.st.popup.is_none() {
            // покой — это тот же признак, по которому тик замедляется до секунды
            let idle = self.tick_interval() >= Duration::from_millis(1000);
            self.shed_at = Some(now + Duration::from_secs(if idle { 180 } else { 20 }));
            if idle {
                yarro_px::shed_code();
                yarro_px::trim_heap();
            }
        }
        // текст песни: звучит следующая строка — перерисовать
        if self.lyrics_live() {
            let at = self.st.lyrics.now(self.st.media.now_pos());
            if at != self.st.lyrics.shown {
                self.st.lyrics.shown = at;
                self.dirty(&SKind::Popup);
            }
        }
        // знак yarro покачивается: кадр раз в 125 мс, только пока он на виду
        if self.jelly_on() {
            let f = (self.st.started.elapsed().as_millis() / 125) as u8 % yarro_px::brand::FRAMES;
            if f != self.st.jelly {
                self.st.jelly = f;
                self.dirty(&SKind::Modal);
                for l in self.lock_surfs.iter_mut() {
                    l.dirty = true;
                }
            }
        }
        // мигание курсора ввода — раз в полсекунды
        let blink = (self.st.started.elapsed().as_millis() / 500).is_multiple_of(2);
        if blink != self.st.blink {
            self.st.blink = blink;
            if self.st.field_focus.is_some() || self.st.locked || self.st.modal == Some(Modal::Launcher) {
                self.dirty(&SKind::Modal);
                self.dirty_where(|k| matches!(k, SKind::Widget(_) | SKind::Popup));
                for l in self.lock_surfs.iter_mut() {
                    l.dirty = true;
                }
            }
        }
        if now.duration_since(self.last_sample) >= Duration::from_millis(990) {
            self.last_sample = now;
            // игра на весь экран закрывает все бары: датчики видеокарты не нужны, а nvidia-smi раз в
            // 3 с под игрой — лишняя работа драйвера (рывки кадров)
            let fo = self.focus_out();
            let hidden = self.st.game.fullscreen && self.output_names().iter().all(|n| *n == fo || !self.bar_on(n));
            self.st.sys.want_gpu = self.st.sys.has_gpu && self.uses("gpu") && !hidden;
            self.st.sys.sample();
            self.weather_tick();
            self.wall_park();
            self.bat_check();
            // память видна только в настройках: не читать её каждую секунду зря
            if self.st.modal == Some(Modal::Settings) || self.st.rss == 0.0 {
                self.st.rss = crate::sys::self_mem_mb();
            }
            // вкладка скриншотов показывает файл xcy-shot: он мог поменять его сам
            if self.st.modal == Some(Modal::Settings) && self.st.shot_cfg.fresh() {
                self.dirty(&SKind::Modal);
            }
            // плеер во всплывашке: время и полоса позиции идут (с эквалайзером их двигают его кадры)
            if crate::popups::shows_player(&self.st) && self.st.media.playing() && !crate::popups::shows_viz(&self.st) {
                self.dirty(&SKind::Popup);
            }
            let lt = local_now();
            let sec_needed = self.st.set.clock_seconds || crate::widgetkind::any_needs(&self.st.set.widgets, crate::widgetkind::Need::Seconds);
            if sec_needed || lt.min != self.last_min {
                self.last_min = lt.min;
                self.dirty_where(|k| matches!(k, SKind::Bar | SKind::Widget(_) | SKind::Popup));
                for l in self.lock_surfs.iter_mut() {
                    l.dirty = true;
                }
            } else {
                self.dirty(&SKind::Bar);
            }
            self.check_settings_file();
            self.need_tick();
            self.welcome_tick();
            self.skwd_tick();
            // ночной свет упал сам — значок в баре гаснет
            // under syndr nothing runs: the switch itself is the state
            let n = if crate::night::native() { self.st.set.night } else { self.st.night.running() };
            if n != self.st.night.on {
                self.st.night.on = n;
                self.dirty(&SKind::Bar);
            }
            if self.st.started.elapsed().as_secs().is_multiple_of(60) {
                self.update_tick();
            }
            if self.st.started.elapsed().as_secs().is_multiple_of(5) {
                self.session_tick();
                self.templates_tick();
            }
            // профиль могли сменить снаружи (powerprofilesctl, другой апплет)
            if self.st.started.elapsed().as_secs().is_multiple_of(15) && self.st.set.on_bar("profile") {
                crate::profile::refresh(None, self.tx.clone());
            }
        }
        // уведомления и всплывашка громкости гаснут сами
        self.update_log_tick();
        if self.notif_tick() {
            self.sync_notifs();
        }
        self.dock_tick();
        self.disp_tick();
        self.tip_tick();
        if let Some((_, t)) = self.st.osd {
            if t.elapsed() > Duration::from_millis(1500) {
                self.st.osd = None;
                self.close_kind(&SKind::Osd);
                self.dirty(&SKind::Bar);
            }
        }
    }

    pub(crate) fn uses(&self, src: &str) -> bool {
        let s = &self.st.set;
        s.widgets.iter().any(|w| w.on && w.kind == "graph" && w.source == src) || (src == "gpu" && (self.st.popup_is("sys") || s.on_bar("gpu")))
    }

    // ── простой: замок и гашение экрана ─────────────────────────────────────
    pub(crate) fn setup_idle(&mut self) {
        let cfg = (self.st.set.lock_after, self.st.set.screen_off_after, crate::kbdlight::idle_secs(&self.st.set));
        if cfg == self.idle_cfg && !self.idle_notes.is_empty() {
            return;
        }
        self.idle_cfg = cfg;
        for n in self.idle_notes.drain(..) {
            n.destroy();
        }
        let (Some(idle), Some(seat)) = (self.idle.clone(), self.seat.seats().next()) else { return };
        if cfg.0 > 0 {
            self.idle_notes.push(idle.get_idle_notification(cfg.0 * 60_000, &seat, &self.qh, 0));
        }
        if cfg.1 > 0 {
            self.idle_notes.push(idle.get_idle_notification(cfg.1 * 60_000, &seat, &self.qh, 1));
        }
        // подсветка клавиатуры (kbdlight.rs): свой простой, в секундах
        if cfg.2 > 0 {
            self.idle_notes.push(idle.get_idle_notification(cfg.2 * 1000, &seat, &self.qh, 2));
        }
    }
}
