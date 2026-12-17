// Тик шелла: раз в секунду (100 мс, пока что-то движется) — часы, датчики, батарея, файл
// настроек, обновления; таймеры простоя (замок, гашение экрана).

use crate::app::*;
use crate::clock::local_now;
use crate::proc::reap_inherited;
use std::time::{Duration, Instant};

/// модули бара, которые меняются каждую секунду
const LIVE_MODULES: &[&str] = &["cpu", "ram", "temp", "gpu", "netspeed"];

/// на виду есть то, что меняется каждую секунду: тогда тик раз в секунду, иначе — раз в минуту
pub(crate) fn wants_seconds(st: &State) -> bool {
    let s = &st.set;
    let clock = s.clock_seconds && (s.on_bar("clock") || s.on_bar("notchdyn"));
    // всплывашки и окна показывают живое (датчики, время трека, лог обновления, отсчёт отката экрана);
    // подсказка ждёт задержки и потом живёт (остаток кофе)
    let shown = st.popup.is_some() || st.modal.is_some() || st.tip.is_some();
    // запись: точка гаснет, когда процесс записи ушёл (файл мог остаться); обои skwd-paper и мастер первого входа следят за файлами;
    // прежние обои после перехода отпускаются (до 33 МБ)
    let watch = st.recording || s.wall_skwd || st.welcome_due || st.wall_prev.is_some();
    clock || shown || watch || LIVE_MODULES.iter().any(|m| s.on_bar(m)) || crate::widgetkind::any_needs(&s.widgets, crate::widgetkind::Need::Seconds)
}

/// на баре есть секундное: живые датчики или часы с секундами
fn bar_live(s: &crate::config::Settings) -> bool {
    (s.clock_seconds && (s.on_bar("clock") || s.on_bar("notchdyn"))) || LIVE_MODULES.iter().any(|m| s.on_bar(m))
}

/// что из замера датчиков и сроков показывают остальные модули бара (сеть, батарея, диск, минуты кофе);
/// их смена — повод нарисовать бар, когда он сам не секундный
pub(crate) type BarSeen = (bool, bool, Option<crate::sys::Bat>, u32, Option<u64>);

fn bar_seen(st: &State) -> BarSeen {
    let s = &st.sys;
    (s.online, s.wifi, s.bat, (s.disk * 100.0).round() as u32, st.caffeine.left_min())
}

/// сколько ждать в покое: до начала следующей минуты (с запасом 50 мс, чтобы часы уже видели новую), но не дольше cap
pub(crate) fn idle_wait_ms(unix_ms: u64, cap: Option<u64>) -> u64 {
    let to_min = 60_000 - unix_ms % 60_000 + 50;
    cap.map_or(to_min, |c| c.min(to_min)).max(20)
}

/// кофе со сроком через left мс: бар показывает минуты (вверх), они сменятся через left % 60 с; в последнюю — сам срок
fn caffeine_wait_ms(left: u64) -> u64 {
    let r = match left % 60_000 {
        0 => left.min(60_000),
        r => r,
    };
    r + 20
}

/// обои показаны elapsed назад: wall_park отпустит полную картинку на 20-й секунде; не вышло (её ещё рисуют) — пробовать раз в 5 с
fn park_wait_ms(elapsed: Duration) -> u64 {
    let left = Duration::from_secs(20).saturating_sub(elapsed).as_millis() as u64;
    if left > 0 { left + 50 } else { 5000 }
}

/// пора ли (раз в every секунд); отмечает время запуска
fn due(at: &mut Instant, now: Instant, every: u64) -> bool {
    if now.duration_since(*at) + Duration::from_millis(50) >= Duration::from_secs(every) {
        *at = now;
        return true;
    }
    false
}

/// когда последний раз шли редкие дела тика
pub(crate) struct Every {
    pub update: Instant,
    pub five: Instant,
    pub profile: Instant,
}

impl Every {
    pub fn new(now: Instant) -> Every {
        Every { update: now, five: now, profile: now }
    }
}

impl App {
    // ── тик: часы, датчики, файл настроек ───────────────────────────────────
    pub(crate) fn tick_interval(&self) -> Duration {
        let fast = !self.st.notifs.popups.is_empty() || self.st.osd.is_some() || self.st.field_focus.is_some() || self.st.modal == Some(Modal::Launcher) || self.st.walls.set_at.is_some() || self.st.walls.leaving.is_some();
        let fast = fast || self.st.upd.busy.is_some() || self.st.dock_leave.is_some() || !self.st.dock_bounce.is_empty();
        // заблокированный экран: четыре тика в секунду (мигание курсора — раз в полсекунды, часы — раз в секунду), а не десять
        let ms = if fast {
            100
        } else if self.jelly_on() {
            125
        } else if self.st.locked {
            250
        } else if wants_seconds(&self.st) {
            1000
        } else {
            self.idle_ms()
        };
        // текст песни с метками: следующий тик — к смене строки, а не через секунду
        let next = self.lyrics_live().then(|| self.st.lyrics.next_in(self.st.media.now_pos())).flatten().map(|s| (s * 1000.0) as u64 + 20);
        Duration::from_millis(next.map_or(ms, |n| n.clamp(40, ms)))
    }

    /// покой (ничего секундного на виду): тик к следующей минуте — часы бара сменят цифру, датчики и
    /// батарея снимутся раз в минуту; раньше — только если какой-то срок наступает раньше
    fn idle_ms(&self) -> u64 {
        let into = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let mut cap: Option<u64> = None;
        let mut by = |ms: u64| cap = Some(cap.map_or(ms, |c| c.min(ms)));
        // окна поменялись: снимок сеанса пишется через несколько секунд, как прежде
        if self.st.set.session_restore && self.st.session.dirty {
            by(5000);
        }
        // без событий ядра о питании (нет netlink) зарядку замечаем опросом раз в 5 с, как прежде
        if self.st.sys.bat.is_some() && !crate::watch::power_events() {
            by(5000);
        }
        // полная картинка обоев (до 33 МБ) уходит через 20 с после показа (wall_park), а не через минуту с лишним
        if !self.st.wall_parked && !self.st.locked && self.st.wall.as_ref().is_some_and(|w| w.w.max(w.h) > crate::wall::PARK) {
            by(park_wait_ms(self.wall_at.elapsed()));
        }
        // кофе со сроком: цифра минут в баре и сам срок
        if let Some(t) = self.st.caffeine.until {
            by(caffeine_wait_ms(t.saturating_duration_since(Instant::now()).as_millis() as u64));
        }
        idle_wait_ms(into, cap)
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
        // запись экрана началась или кончилась (xcy-shot record): точка в баре. Начало приносит inotify (on_watch)
        let rec = crate::watch::recording_polled(self.st.recording) && crate::recording::running().is_some();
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
            let minute = std::mem::replace(&mut self.last_min, lt.min) != lt.min;
            // бар — только если на нём что-то секундное или то, что показывают его модули, сдвинулось: секунды
            // виджета часов не причина рисовать заново и бар (кадр совпал бы, но рисовка и отпечаток — каждую секунду)
            let seen = bar_seen(&self.st);
            let bar = minute || bar_live(&self.st.set) || seen != self.bar_seen;
            self.bar_seen = seen;
            if minute {
                self.dirty_where(|k| matches!(k, SKind::Widget(_)));
            } else if sec_needed {
                let ws: Vec<u32> = self.st.set.widgets.iter().filter(|w| crate::widgetkind::any_needs(std::slice::from_ref(*w), crate::widgetkind::Need::Seconds)).map(|w| w.id).collect();
                self.dirty_where(|k| matches!(k, SKind::Widget(id) if ws.contains(id)));
            }
            if minute || sec_needed {
                self.dirty(&SKind::Popup);
                for l in self.lock_surfs.iter_mut() {
                    l.dirty = true;
                }
            }
            if bar {
                self.dirty(&SKind::Bar);
            }
            // файл настроек под inotify: правку приносит on_watch, лишний stat на каждом тике не нужен
            if crate::watch::settings_polled() {
                self.check_settings_file();
            }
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
            // сроки по часам, а не по номеру секунды: в покое тик приходит раз в минуту, и «секунда кратна 5»
            // почти никогда бы не совпала
            if due(&mut self.every.update, now, 60) {
                self.update_tick();
            }
            if due(&mut self.every.five, now, 5) {
                self.session_tick();
                self.templates_tick();
            }
            // профиль могли сменить снаружи (powerprofilesctl, другой апплет): обычно об этом говорит сигнал демона
            // (profile::spawn_watch); без него — опрос раз в 15 с, как прежде
            let every = if crate::profile::watching() { 600 } else { 15 };
            if due(&mut self.every.profile, now, every) && self.st.set.on_bar("profile") {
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

    /// файлы или ядро сказали, что что-то поменялось (watch.rs): то, что тик в покое заметил бы только через минуту
    pub(crate) fn on_watch(&mut self, w: crate::watch::Event) {
        use crate::watch::Event;
        match w {
            Event::Files => {
                self.check_settings_file();
                self.templates_tick();
                let rec = crate::recording::running().is_some();
                if rec != self.st.recording {
                    self.st.recording = rec;
                    self.dirty(&SKind::Bar);
                }
            }
            Event::Net => {
                if self.st.sys.net_changed() {
                    self.dirty(&SKind::Bar);
                    self.dirty(&SKind::Popup);
                }
            }
            Event::Power => {
                if self.st.sys.bat_changed() {
                    self.bat_check();
                    self.dirty_where(|k| matches!(k, SKind::Bar | SKind::Widget(_) | SKind::Popup));
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn st() -> State {
        State::new(crate::config::Settings::default(), Default::default())
    }

    #[test]
    fn the_default_desktop_needs_no_second_tick() {
        let mut s = st();
        assert!(!wants_seconds(&s), "default clock widget and bar clock in minutes, net, battery, profile, caffeine: all change at most once a minute");
        for w in s.set.widgets.iter_mut() {
            w.seconds = true;
        }
        assert!(wants_seconds(&s), "a clock widget with seconds ticks every second");
    }

    #[test]
    fn what_changes_every_second_keeps_the_second_tick() {
        let st = || {
            let mut s = st();
            s.set.widgets.clear();
            s
        };
        let mut s = st();
        s.set.clock_seconds = true;
        assert!(wants_seconds(&s), "seconds in the bar clock");
        s.set.bar_center.clear();
        assert!(!wants_seconds(&s), "seconds asked for, but no clock on the bar");
        for m in LIVE_MODULES {
            let mut s = st();
            s.set.bar_right.push(m.to_string());
            assert!(wants_seconds(&s), "bar module {m}");
        }
        let mut s = st();
        s.set.widgets.push(crate::config::Widget { kind: "graph".into(), on: true, ..Default::default() });
        assert!(wants_seconds(&s), "a live graph on the desktop");
        let mut s = st();
        s.recording = true;
        assert!(wants_seconds(&s), "the recording dot goes out when the recorder is gone");
        let mut s = st();
        s.modal = Some(Modal::Settings);
        assert!(wants_seconds(&s), "an open window shows live state");
    }

    #[test]
    fn a_seconds_widget_does_not_repaint_the_bar_every_second() {
        let mut s = st();
        for w in s.set.widgets.iter_mut() {
            w.seconds = true;
        }
        assert!(wants_seconds(&s) && !bar_live(&s.set), "a seconds clock widget ticks, the default bar does not");
        s.set.bar_right.push("cpu".into());
        assert!(bar_live(&s.set));
        let mut s = st();
        s.set.clock_seconds = true;
        assert!(bar_live(&s.set));
        // what the other modules show: a change repaints the bar even on a quiet second
        let a = bar_seen(&s);
        s.sys.online = !s.sys.online;
        assert_ne!(bar_seen(&s), a, "net went away");
        s.sys.online = !s.sys.online;
        s.sys.bat = Some(crate::sys::Bat { pct: 41, ..Default::default() });
        assert_ne!(bar_seen(&s), a, "the battery moved");
    }

    #[test]
    fn idle_waits_for_the_next_minute_and_lands_just_past_it() {
        assert_eq!(idle_wait_ms(1_700_000_000_000, None), 40_000 + 50, "…000 ms is 20 s into the minute");
        assert_eq!(idle_wait_ms(60_000 * 7, None), 60_050);
        assert_eq!(idle_wait_ms(60_000 * 7 + 59_990, None), 60);
        assert_eq!(idle_wait_ms(60_000 * 7 + 10_000, Some(5000)), 5000, "a sooner deadline wins");
        assert_eq!(idle_wait_ms(60_000 * 7 + 59_000, Some(5000)), 1050, "the minute wins when it is sooner");
        assert!(idle_wait_ms(0, Some(0)) > 0, "never a busy loop");
    }

    #[test]
    fn a_shown_wallpaper_is_parked_on_time_not_a_minute_later() {
        assert_eq!(park_wait_ms(Duration::from_secs(5)), 15_050);
        assert_eq!(park_wait_ms(Duration::from_secs(25)), 5000, "still drawn: try again soon, not every second");
    }

    #[test]
    fn coffee_wakes_when_its_minute_figure_changes() {
        assert_eq!(caffeine_wait_ms(90_000), 30_020, "1:30 left shows «2m» until 1:00");
        assert_eq!(caffeine_wait_ms(120_000), 60_020);
        assert_eq!(caffeine_wait_ms(500), 520, "the last moments: the deadline itself");
    }

    #[test]
    fn rare_chores_go_by_the_clock_not_by_the_tick_count() {
        let t0 = Instant::now();
        let mut at = t0;
        assert!(!due(&mut at, t0 + Duration::from_secs(4), 5));
        assert!(due(&mut at, t0 + Duration::from_secs(5), 5));
        assert!(!due(&mut at, t0 + Duration::from_secs(6), 5));
        // a minute-long idle tick still runs a five-second chore every time it comes
        assert!(due(&mut at, t0 + Duration::from_secs(65), 5));
        assert!(due(&mut at, t0 + Duration::from_secs(125), 60));
    }
}
