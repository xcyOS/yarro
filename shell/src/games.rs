// Игры: правила niri для игровых окон (на весь экран, VRR, разрывы на neri-niri, кеш шейдеров)
// и игровой режим шелла: пока игра (или любое окно на весь экран) в фокусе — уведомления
// молча уходят в историю, а профиль питания — «производительность»; после — как было.

use crate::app::{App, State};
use crate::gfx::R;
use crate::settings::title;
use crate::ui::{Act, Ui};

/// app-id игр по умолчанию (Steam/Proton, gamescope) — как регулярки niri
const GAME_IDS: &[&str] = &["^steam_app_", "^gamescope$"];

/// свои app-id из настроек: через запятую или пробел; `osu!` — точно, `minecraft*` — начало
fn user_ids(s: &str) -> Vec<String> {
    s.split([',', ' ']).map(|x| x.trim()).filter(|x| !x.is_empty()).map(String::from).collect()
}

pub(crate) fn regex_escape(s: &str) -> String {
    s.chars().map(|c| if r"\.+*?()|[]{}^$#".contains(c) { format!("\\{c}") } else { c.to_string() }).collect()
}

/// app-id из поля настроек → регулярки для правил niri: «steam*» — все app-id с этим началом,
/// остальное — буквально. Одна «*» легла бы на все окна — пропускается
pub(crate) fn id_regexes(s: &str) -> Vec<String> {
    user_ids(s)
        .iter()
        .filter_map(|u| match u.strip_suffix('*') {
            Some("") => None,
            Some(p) => Some(format!("^{}", regex_escape(p))),
            None => Some(format!("^{}$", regex_escape(u))),
        })
        .collect()
}

/// это игра? (по app-id)
pub fn is_game(set: &crate::config::Settings, app_id: &str) -> bool {
    app_id.starts_with("steam_app_")
        || app_id == "gamescope"
        || user_ids(&set.game_apps).iter().any(|u| match u.strip_suffix('*') {
            Some(p) => !p.is_empty() && app_id.starts_with(p),
            None => app_id == u,
        })
}

/// часть rules.kdl: правило игровых окон и кеш шейдеров
pub fn kdl(set: &crate::config::Settings, yarro: bool, l: &mut Vec<String>) {
    let tearing = set.game_tearing && yarro;
    // скруглённые углы обрезали бы угол картинки и интерфейса игры
    let square = set.num("win_radius") > 0;
    if set.game_fullscreen || set.game_vrr || tearing || square || set.game_workspace {
        l.push("// games (settings → games)".into());
        l.push("window-rule {".into());
        for id in GAME_IDS {
            l.push(format!("    match app-id=r#\"{id}\"#"));
        }
        for re in id_regexes(&set.game_apps) {
            l.push(format!("    match app-id=r#\"{re}\"#"));
        }
        if set.game_workspace {
            l.push("    open-on-workspace \"games\"".into());
        }
        if set.game_fullscreen {
            l.push("    open-fullscreen true".into());
        }
        if set.game_vrr {
            // VRR, когда игра на экране и у монитора variable-refresh-rate on-demand=true
            l.push("    variable-refresh-rate true".into());
        }
        if tearing {
            // neri-niri: кадр — сразу, без ожидания vblank (меньше задержка, возможны разрывы)
            l.push("    allow-tearing true".into());
        }
        if square {
            l.push("    geometry-corner-radius 0".into());
        }
        l.push("    border { off; }".into());
        l.push("}".into());
        l.push(String::new());
        if set.game_workspace {
            // the named workspace the rule sends games to; niri makes it at login
            l.push("workspace \"games\"".into());
            l.push(String::new());
        }
    }
    let mut env: Vec<String> = vec![];
    if set.game_cache {
        // кеш шейдеров побольше и без чистки: меньше фризов при первом запуске сцены
        env.push("    __GL_SHADER_DISK_CACHE_SIZE \"12000000000\"".into());
        env.push("    __GL_SHADER_DISK_CACHE_SKIP_CLEANUP \"1\"".into());
        env.push("    MESA_SHADER_CACHE_MAX_SIZE \"12G\"".into());
    }
    crate::gameboost::env_kdl(set, &mut env);
    if !env.is_empty() {
        l.push("environment {".into());
        l.append(&mut env);
        l.push("}".into());
        l.push(String::new());
    }
}

/// игровой режим шелла
#[derive(Default)]
pub struct GameMode {
    /// сейчас в фокусе игра / окно на весь экран
    pub game: bool,
    pub fullscreen: bool,
    /// профиль до игры (чтобы вернуть)
    pub prof_before: Option<String>,
    /// игра в фокусе у GameMode (gameboost.rs)
    pub boost: crate::gameboost::Boost,
}

impl App {
    /// после событий niri: что в фокусе — игра, на весь экран?
    pub fn game_sync(&mut self) {
        let (game, full, pid) = match self.st.niri.focused_win() {
            Some(w) => {
                let out = w.ws.and_then(|i| self.st.niri.ws.iter().find(|x| x.id == i)).map(|x| x.output.clone()).unwrap_or_default();
                let (ow, oh) = self.output_size(&out);
                let full = w.layout.size.0 >= ow as f64 && w.layout.size.1 >= oh as f64;
                let game = is_game(&self.st.set, &w.app_id);
                (game, full, if game { w.pid } else { None })
            }
            None => (false, false, None),
        };
        crate::gameboost::focus(&self.st.set, &mut self.st.game.boost, pid);
        let was = std::mem::replace(&mut self.st.game.fullscreen, full);
        if was && !full {
            // вышли из полноэкранного: накопившееся под ним — нарисовать
            self.flush();
        }
        // «кофе само» — сразу, а не на следующем тике: в покое тот приходит раз в минуту
        if was != full {
            self.caffeine_auto();
        }
        let gm = &mut self.st.game;
        if game == gm.game {
            return;
        }
        gm.game = game;
        if !self.st.set.game_profile || !self.st.prof.present {
            return;
        }
        if game {
            if self.st.prof.active != "performance" && self.st.prof.list.iter().any(|p| p == "performance") {
                self.st.game.prof_before = Some(self.st.prof.active.clone());
                self.prof_set("performance".into());
            }
        } else if let Some(p) = self.st.game.prof_before.take() {
            self.prof_set(p);
        }
    }

    /// уведомления сейчас только в историю: «не беспокоить» или игра на весь экран
    pub fn quiet(&self) -> bool {
        crate::notif::dnd_on(&self.st.set) || (self.st.set.game_dnd && (self.st.game.game || self.st.game.fullscreen))
    }
}

/// a game of the list as the page shows it (the files of `yarro-game` are read here, nothing more: the launcher is its own program)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameRow {
    pub id: String,
    pub name: String,
    pub preset: String,
    pub gpu: String,
    /// the first step that fails for this game (`yarro-game doctor`), if any: «step»: what to do
    pub problem: Option<String>,
}

/// the keys of the settings page (the same as `yarro-game show` prints)
const KEYS: [&str; 10] = ["gpu", "window", "scale", "upscale", "fps", "sync", "shader_cache", "overlay", "gamemode", "backup_saves"];
const PRESETS: [&str; 4] = ["balanced", "performance", "quality", "compatibility"];
const CARDS: [&str; 3] = ["auto", "integrated", "discrete"];

/// the games of ~/.local/share/yarro/games, by name, with the problem `yarro-game doctor` finds for each
pub fn load_list() -> Vec<GameRow> {
    let dir = yarro_px::paths::home().join(".local/share/yarro/games");
    let mut v: Vec<GameRow> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(e.path()).ok()?).ok())
        .filter_map(|j| {
            let s = |k: &str| j.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let id = s("id");
            (!id.is_empty()).then(|| GameRow { id, name: s("name"), preset: s("preset"), gpu: s("gpu"), problem: None })
        })
        .collect();
    v.sort_by_key(|g| g.name.to_lowercase());
    // one call for all of them: lines «✗ Name   stops at «step»: detail»
    if let Ok(o) = std::process::Command::new("yarro-game").arg("doctor").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output() {
        for l in String::from_utf8_lossy(&o.stdout).lines() {
            // «✗ ID<TAB>Name<TAB>stops at «step»: detail»: matched by the id, so that «Portal» never takes the line of «Portal 2»
            if let Some(rest) = l.strip_prefix("✗ ") {
                let mut f = rest.split('\t');
                if let (Some(id), Some(_), Some(why)) = (f.next(), f.next(), f.next()) {
                    if let Some(g) = v.iter_mut().find(|g| g.id == id) {
                        g.problem = why.strip_prefix("stops at ").map(|p| p.trim().to_string());
                    }
                }
            }
        }
    }
    v
}

/// the settings of one game as `yarro-game show` prints them: (key, value)
pub fn load_items(id: &str) -> Vec<(String, String)> {
    // JUSTIFICATION: id comes from yarro-game's own list (letters, digits, dashes inside), never starting with `-`
    let o = std::process::Command::new("yarro-game").args(["show", id]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output();
    String::from_utf8_lossy(&o.map(|o| o.stdout).unwrap_or_default())
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?.to_string(), f.next()?.to_string()))
        })
        .collect()
}

pub fn items_async(id: String, tx: calloop::channel::Sender<crate::app::Msg>) {
    std::thread::spawn(move || {
        let items = load_items(&id);
        let _ = tx.send(crate::app::Msg::GameItems(id, items));
    });
}

/// read the list in a thread and send it back (the page asks for this when it opens)
pub fn load_async(tx: calloop::channel::Sender<crate::app::Msg>) {
    std::thread::spawn(move || {
        let _ = tx.send(crate::app::Msg::GameList(load_list()));
    });
}

/// the `yarro-game` arguments that move a game to its next preset (`card` false) or next card (`card` true)
pub fn next_setting(g: &GameRow, card: bool) -> Vec<String> {
    // an empty table would make `% 0` panic: the current value stays
    let next = |list: &[&str], cur: &str| {
        if list.is_empty() {
            return cur.to_string();
        }
        list[(list.iter().position(|x| *x == cur).map(|i| i + 1).unwrap_or(0)) % list.len()].to_string()
    };
    if card {
        vec!["set".into(), g.id.clone(), "gpu".into(), next(&CARDS, if g.gpu.is_empty() { "auto" } else { &g.gpu })]
    } else {
        vec!["preset".into(), g.id.clone(), next(&PRESETS, &g.preset)]
    }
}

pub fn tab(ui: &mut Ui, st: &State, b: R) {
    let s = &st.set;
    let t = ui.t;
    let p = &st.game_probe;
    let half = (b.w - 20) / 2;
    let (l, r) = (b.x, b.x + half + 20);
    let mut y = b.y;
    // видеокарта: если дискретная выключена прошивкой или без драйвера — сказать, пока человек не искал причину в играх
    let gv = crate::gpu::verdict(&p.gpu, None);
    if let Some((bad, text)) = crate::gpu::message(&gv, p.asusctl, s.game_gpu_eco_ok) {
        y += ui.wrap(crate::font::PX, R::new(b.x, y, b.w, 80), &text, if bad { t.warn } else { t.text_faint }, 4) + 8;
        // карту выключили ради батареи — это выбор; тумблер гасит тревогу (и снова включает её)
        if gv == crate::gpu::Verdict::OffByFirmware {
            crate::schema::toggle(ui, st, R::new(b.x, y, b.w, 40), "game_gpu_eco_ok", None);
            y += 46;
        }
        y += 4;
    }
    // драйвер есть, но не работает (нет модуля для этого ядра, нет modeset…): по строке на каждую беду, тревогой
    for i in &p.drivers {
        y += ui.wrap(crate::font::PX, R::new(b.x, y, b.w, 80), &crate::gpu::driver_message(i).1, t.warn, 4) + 8;
    }
    // окна игр: как их открывает niri
    y = title(ui, b.x, y, b.w, "игровые окна");
    crate::schema::toggle(ui, st, R::new(l, y, half, 40), "game_fullscreen", None);
    crate::schema::toggle(ui, st, R::new(r, y, half, 40), "game_vrr", None);
    y += 46;
    let hint = if st.niri.yarro { "меньше задержка, возможны разрывы" } else { "нужен neri-niri (наш форк)" };
    crate::schema::toggle(ui, st, R::new(l, y, half, 40), "game_tearing", Some(hint));
    y += 46;
    // свои игры: какие ещё окна считать играми
    let focused = st.field_focus == Some("game_apps");
    ui.field(R::new(b.x, y, b.w - 130, 26), &st.game_field, "свои игры: app-id через запятую, osu!, minecraft*", focused, false, Act::SField("game_apps"));
    ui.button(R::new(b.right() - 120, y, 120, 26), "применить", "check", crate::ui::Tone::Plain, false, true, Act::SCycle("game_apply"));
    y += 30;
    y += ui.wrap(crate::font::PX, R::new(b.x, y, b.w, 40), "app-id окна видно в «niri msg windows». * в конце — по началу имени.", t.text_faint, 2) + 10;
    // пока игра в фокусе — и обратно после
    y = title(ui, b.x, y, b.w, "пока играешь");
    crate::schema::toggle(ui, st, R::new(l, y, half, 40), "game_dnd", None);
    let ph = if st.prof.present { "потом — как было" } else { "нет power-profiles-daemon" };
    crate::schema::toggle(ui, st, R::new(r, y, half, 40), "game_profile", Some(ph));
    y += 46;
    let gm = if p.gamemode { "игра в фокусе — сама" } else { "нет gamemoded" };
    crate::schema::toggle(ui, st, R::new(l, y, half, 40), "game_gamemode", Some(gm));
    crate::schema::toggle(ui, st, R::new(r, y, half, 40), "game_workspace", None);
    y += 52;
    // переменные окружения: действуют со следующего входа
    y = title(ui, b.x, y, b.w, "Proton и драйвер (со следующего входа)");
    let nt = if p.ntsync { "PROTON_USE_NTSYNC=1" } else { "нет /dev/ntsync" };
    crate::schema::toggle(ui, st, R::new(l, y, half, 40), "game_ntsync", Some(nt));
    crate::schema::toggle(ui, st, R::new(r, y, half, 40), "game_cache", None);
    y += 52;
    // your games: start, preset, card; the first step that fails is said under the name
    y = title(ui, b.x, y, b.w, "твои игры");
    if st.game_list.is_empty() {
        yarro_px::states::empty_state(ui, R::new(b.x, y, b.w, 120), "play", "пока пусто", "yarro-game scan (Steam) · yarro-game add · .exe: клик", None);
        y += 130;
    }
    for (i, g) in st.game_list.iter().enumerate() {
        // the name opens the settings of the game
        ui.text_in(crate::font::PX, R::new(b.x, y + 5, b.w - 380, 20), &g.name, if st.game_open.as_ref().is_some_and(|(o, _)| *o == g.id) { t.red } else { t.text });
        ui.zone(R::new(b.x, y, b.w - 380, 28), Act::GameOpen(i), crate::ui::Cur::Pointer);
        let card = match g.gpu.as_str() { "integrated" => "встроенная", "discrete" => "дискретная", _ => "авто" };
        ui.button(R::new(b.right() - 372, y, 96, 28), "играть", "play", crate::ui::Tone::Primary, false, true, Act::GamePlay(i));
        ui.button(R::new(b.right() - 270, y, 150, 28), if g.preset.is_empty() { "—" } else { &g.preset }, "", crate::ui::Tone::Plain, false, true, Act::GamePreset(i));
        ui.button(R::new(b.right() - 114, y, 114, 28), card, "", crate::ui::Tone::Plain, false, true, Act::GameCard(i));
        y += 32;
        if let Some(p) = &g.problem {
            y += ui.wrap(crate::font::PX, R::new(b.x + 8, y, b.w - 8, 40), p, t.warn, 2) + 4;
        }
        // its settings: one cycle button each (the technical names stay English, as MangoHud and gamescope do)
        if let Some((_, items)) = st.game_open.as_ref().filter(|(o, _)| *o == g.id) {
            let col = (b.w - 20) / 2;
            for (n, (k, v)) in items.iter().enumerate() {
                let key: &'static str = KEYS.iter().find(|x| *x == k).copied().unwrap_or("gpu");
                let rect = R::new(b.x + (n as i32 % 2) * (col + 20), y + (n as i32 / 2) * 32, col, 28);
                ui.button(rect, &format!("{}: {}", k.replace('_', " "), v), "", crate::ui::Tone::Plain, false, true, Act::GameSet(key));
            }
            y += (items.len() as i32 + 1) / 2 * 32 + 6;
        }
    }
}

#[cfg(test)]
mod space_tests {
    use super::*;

    #[test]
    fn the_games_desk_is_a_rule_and_a_named_workspace_only_when_asked_for() {
        let mut s = crate::config::Settings { game_fullscreen: false, game_vrr: false, game_tearing: false, ..Default::default() };
        let mut off = vec![];
        kdl(&s, false, &mut off);
        assert!(!off.iter().any(|l| l.contains("workspace")), "off: nothing about workspaces: {off:?}");
        s.game_workspace = true;
        let mut on = vec![];
        kdl(&s, false, &mut on);
        assert!(on.iter().any(|l| l.contains("open-on-workspace \"games\"")), "{on:?}");
        assert!(on.iter().any(|l| l.trim() == "workspace \"games\""), "the workspace the rule sends games to exists: {on:?}");
        // the rule is inside the window-rule block, the workspace outside it
        let rule_end = on.iter().position(|l| l == "}").unwrap();
        let open = on.iter().position(|l| l.contains("open-on-workspace")).unwrap();
        let ws = on.iter().position(|l| l.trim() == "workspace \"games\"").unwrap();
        assert!(open < rule_end && ws > rule_end);
    }
}

#[cfg(test)]
mod list_tests {
    use super::*;

    #[test]
    fn the_next_preset_and_card_cycle_and_wrap() {
        let g = |preset: &str, gpu: &str| GameRow { id: "x".into(), name: "X".into(), preset: preset.into(), gpu: gpu.into(), problem: None };
        assert_eq!(next_setting(&g("balanced", ""), false), ["preset", "x", "performance"]);
        assert_eq!(next_setting(&g("compatibility", ""), false), ["preset", "x", "balanced"], "wraps");
        assert_eq!(next_setting(&g("", ""), false), ["preset", "x", "balanced"], "none yet: the first");
        assert_eq!(next_setting(&g("", ""), true), ["set", "x", "gpu", "integrated"], "auto is the first of the cards");
        assert_eq!(next_setting(&g("", "discrete"), true), ["set", "x", "gpu", "auto"]);
    }
}

#[cfg(test)]
mod caffeine_tests {
    /// the idle tick comes once a minute: «coffee by itself» must follow a window going fullscreen (or leaving it) where the
    /// change is seen, not wait for the tick
    #[test]
    fn going_fullscreen_moves_the_coffee_at_once() {
        let src = include_str!("games.rs");
        let body = &src[src.find("fn game_sync").expect("game_sync")..];
        let body = &body[..body.find("\n    }\n").expect("end of game_sync")];
        assert!(body.contains("self.caffeine_auto()"), "game_sync no longer runs caffeine_auto");
    }
}
