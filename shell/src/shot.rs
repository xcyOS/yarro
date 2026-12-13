// Снимки панелей без Wayland: рисует в память и пишет PNG. Чтобы проверить вид и перевод,
// не трогая экран пользователя (и не открывая ничего поверх его игры).
//
//   yarrod shot [ЦЕЛЬ…] [--lang ru|en] [--theme dark|light] [--defaults] [--transparent] [-o ПАПКА]
//
// Без цели — все панели. При --lang en печатает надписи, оставшиеся русскими, и выходит с 1.
// Окна, программы и уведомление — мок-овые (снимок не зависит от машины), датчики — настоящие.

use crate::app::{Modal, Popup, Res, State, BAR_H};
use crate::config::{Settings, Widget};
use crate::font::Fonts;
use crate::gfx::Canvas;
use crate::icons::Icons;
use crate::niri::{Niri, Win, Ws};
use crate::gfx::C;
use crate::ui::Ui;
use std::path::{Path, PathBuf};
use std::time::Instant;

const TARGETS: &[&str] = &[
    "bar",
    "bar:pill",
    "bar:float",
    "bar:split",
    "bar:pills",
    "bar:hug",
    "bar:notch",
    "bar:notch-wide",
    "bar:notch-music",
    "bar:notch-event",
    "bar:notch-open0",
    "bar:notch-open1",
    "bar:notch-open2",
    "bar:notch-open3",
    "bar:notch-open4",
    "bar:notch-frame20",
    "bar:notch-frame50",
    "bar:emb-hug",
    "bar:emb-hug-music",
    "bar:emb-hug-open0",
    "bar:emb-hug-open1",
    "bar:emb-pills",
    "bar:emb-pills-open0",
    "bar:emb-float",
    "bar:emb-panel",
    "bar:emb-panel-open2",
    "bar:emb-pills-teal-open0",
    "bar:emb-hug-warm-open1",
    "bar:emb-squeezed",
    "bar:hug-solid",
    "popup:net-bar",
    "bar:emb-hug-pixel-open0",
    "bar:emb-float-solid-open2",
    "bar:emb-pills-dark-open1",
    "bar:emb-hug-a60-open0",
    "bar:styled",
    "bar:compact",
    "bar:updates",
    "bar:sys",
    "bar:sys-graph",
    "bar:sys-number",
    "bar:tasks-left",
    "bar:tasks-mid",
    "bar:tasks-right",
    "bar:tasks-crowd",
    "bar:privacy",
    "bar:island-note",
    "bar:island-crowd",
    "bar:island-count",
    "bar:island-vol",
    "bar:island-bright",
    "bar:left",
    "bar:right",
    "bar:left-float",
    "bar:right-full",
    "settings:color",
    "settings:bar",
    "settings:bar-look",
    "settings:bar-notch",
    "settings:bar-clock",
    "settings:color-themes",
    "settings:color-apps",
    "settings:color-apps-scroll",
    "settings:color-catalog",
    "settings:wall-skwd",
    "settings:widgets",
    "settings:widgets-scripts",
    "settings:widgets-layouts",
    "settings:widgets-panels",
    "settings:widgets-gallery",
    "settings:widgets-gallery-end",
    "settings:startup",
    "settings:search",
    "settings:search-long",
    "settings:comfort",
    "settings:power",
    "settings:updates-software",
    "settings:updates-prepared",
    "settings:updates-scheduled",
    "settings:region",
    "settings:look",
    "settings:anim",
    "settings:access",
    "settings:access-hc",
    "settings:look-sets",
    "settings:wall",
    "settings:system",
    "settings:bt",
    "settings:bar-designs",
    "settings:mouse",
    "settings:phone",
    "settings:about",
    "launcher",
    "launcher:calc",
    "launcher:emoji",
    "launcher:setting",
    "launcher:find",
    "launcher:win",
    "launcher:cmd",
    "launcher:all",
    "reply",
    "clipboard",
    "clipboard:search",
    "power",
    "displays",
    "power-armed",
    "popup:cal",
    "popup:cal-groups",
    "cheat",
    "cheat:none",
    "gallery-window",
    "tip:caffeine",
    "tip:night",
    "tip:battery",
    "tip:profile",
    "tip:net",
    "tip:bt",
    "tip:vol",
    "tip:kb",
    "tip:clock",
    "tip:privacy",
    "popup:sound",
    "popup:media",
    "popup:media-flat",
    "popup:media-both",
    "popup:media-lyrics",
    "popup:media-plain",
    "popup:media-minimal",
    "popup:media-none",
    "popup:net",
    "popup:wifi",
    "popup:bt",
    "popup:privacy",
    "popup:control",
    "popup:control-media",
    "popup:control-failed",
    "popup:sys",
    "popup:profile",
    "popup:tray",
    "walls",
    "wall-transition",
    "walls-accent",
    "walls-1080",
    "menu:widget",
    "widget:clock",
    "widget:graph",
    "widget:net",
    "widget:media",
    "widget:cal",
    "widget:weather",
    "widget:weather-s",
    "widget:weather-l",
    "widget:weather-none",
    "widget:bt",
    "widget:bt-l",
    "widget:script",
    "widget:script-none",
    "widget:clock-reef",
    "widget:clock-reefbare",
    "widget:clock-washi",
    "widget:clock-custom",
    "widget:clock-custom-360x90",
    "widget:clock-custom-520x300",
    "widget:vitals-custom-360x90",
    "widget:sky-custom-150x64",
    "widget:weather-custom-160x230",
    "widget:media-custom-520x300",
    "widget:clock-serif",
    "widget:graph-custom",
    "widget:quote-custom",
    "widget:clock-koku",
    "widget:clock-koku-wide",
    "widget:clock-koku-sq",
    "widget:clock-koku-framed",
    "widget:year",
    "widget:year-s",
    "widget:year-l",
    "widget:year-washi",
    "widget:year-washi-s",
    "widget:year-washi-l",
    "widget:note",
    "widget:note-s",
    "widget:note-l",
    "widget:note-empty",
    "widget:note-long",
    "widget:note-sticky",
    "widget:note-sticky-l",
    "widget:note-sticky-long",
    "widget:note-sticky-empty",
    "widget:countdown",
    "widget:countdown-s",
    "widget:countdown-l",
    "widget:countdown-today",
    "widget:countdown-empty",
    "widget:countdown-washi",
    "widget:countdown-washi-s",
    "widget:countdown-washi-l",
    "widget:countdown-washi-today",
    "widget:moon",
    "widget:moon-s",
    "widget:moon-l",
    "widget:moon-full",
    "widget:moon-wane",
    "widget:moon-washi",
    "widget:moon-washi-s",
    "widget:moon-washi-l",
    "widget:moon-washi-wane",
    "widget:quote",
    "widget:quote-long",
    "widget:quote-long-s",
    "widget:quote-long-l",
    "widget:quote-long-washi",
    "widget:quote-long-washi-s",
    "widget:quote-long-washi-l",
    "widget:quote-long-editorial",
    "widget:quote-long-editorial-s",
    "widget:quote-long-editorial-l",
    "widget:quote-s",
    "widget:quote-l",
    "widget:quote-washi",
    "widget:quote-washi-s",
    "widget:quote-washi-l",
    "widget:quote-editorial",
    "widget:quote-editorial-s",
    "widget:quote-editorial-l",
    "widget:media-idle",
    "widget:cal-washi",
    "widget:cal-washi-s",
    "widget:cal-washi-l",
    "widget:clock-washi-s",
    "widget:clock-washi-l",
    "widget:clock-editorial",
    "widget:clock-editorial-s",
    "widget:clock-editorial-l",
    "widget:cal-reef",
    "widget:graph-reef",
    "widget:clock-tide",
    "widget:cal-tide",
    "widget:graph-tide",
    "widget:sky",
    "widget:vitals",
    "widget:week",
    // каждый вид в малом и большом размере: сетка проверки перед переделкой ядра виджетов (рабочие картинки не должны сдвинуться ни на пиксель)
    "widget:clock-s",
    "widget:clock-l",
    "widget:graph-s",
    "widget:graph-l",
    "widget:net-s",
    "widget:net-l",
    "widget:media-s",
    "widget:media-l",
    "widget:cal-s",
    "widget:cal-l",
    "widget:sky-s",
    "widget:sky-l",
    "widget:vitals-s",
    "widget:vitals-l",
    "widget:week-s",
    "widget:week-l",
    "popup:weather",
    "popup:weather-none",
    "notif",
    "notif:shot",
    "notif:island",
    "notif:island-mix",
    "notif:actions",
    "notif:progress",
    "grid",
    "osd",
    "lock",
    "curtain",
    "curtain:badge",
    "osd:curtain",
    "osd:bright",
    "settings:shots",
    "settings:shots-scroll",
    "settings:windows",
    "settings:dock",
    "settings:screens",
    "settings:screens-syndr",
    "settings:syndr",
    "settings:bar-drag",
    "settings:keys",
    "settings:games",
    "settings:games-eco",
    "settings:games-eco-ok",
    "settings:games-open",
    "settings:fonts",
    "settings:keys-rec",
    "settings:keys-custom",
    "settings:keys-layout",
    "settings:agents",
    "settings:login",
    "settings:login-fail",
    "settings:login-none",
    "settings:notif",
    "settings:changed",
    "settings:changed-some",
    "settings:system-scroll",
    "settings:updates",
    "settings:diag",
    "settings:updates-new",
    "settings:updates-main-busy",
    "settings:updates-main-unsigned",
    "settings:updates-report",
    "settings:updates-unsigned",
    "settings:updates-busy",
    "settings:updates-pick",
    "settings:updates-need",
    "welcome:hello",
    "welcome:hello-leave",
    "welcome:style",
    "welcome:color",
    "welcome:color-more",
    "welcome:wall",
    "welcome:look",
    "welcome:anim",
    "welcome:bar",
    "welcome:dock",
    "welcome:windows",
    "welcome:widgets",
    "welcome:niri",
    "welcome:niri-others",
    "welcome:modules",
    "welcome:modules-pass",
    "welcome:modules-busy",
    "welcome:modules-failed",
    "welcome:keys",
    "welcome:services",
    "welcome:done",
    "dock",
    "dock:badges",
    "icons",
    "gallery",
    "gallery:light",
    "gallery:sakura",
    "gallery:rtl",
];

/// снимки тесноты: обрезка многоточием там задумана (--fit её не считает)
const CROWD: &[&str] = &["bar:pill", "bar:tasks-crowd", "bar:island-crowd"];

/// надписи, которые и в английском интерфейсе пишутся по-русски
const NATIVE: &[&str] = &["Русский"]; // i18n-ok

/// --transparent: без подложки, с честной альфой (картинки для README кладутся на обои)
static CLEAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn run(args: &[String]) -> i32 {
    let mut lang = String::new();
    let mut out = PathBuf::from("shots");
    let mut defaults = false;
    let mut fit = false;
    let mut mode: Option<bool> = None;
    let mut targets: Vec<String> = vec![];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--lang" => lang = it.next().cloned().unwrap_or_default(),
            "-o" | "--out" => out = it.next().map(PathBuf::from).unwrap_or(out),
            "--defaults" => defaults = true,
            "--fit" => fit = true,
            "--theme" => mode = it.next().map(|m| m == "light"),
            "--transparent" => CLEAR.store(true, std::sync::atomic::Ordering::Relaxed),
            "-h" | "--help" | "list" => {
                println!("yarrod shot [TARGET…] [--lang CODE] [--defaults] [--fit] [--transparent] [-o DIR]\ntargets: {}", TARGETS.join(" "));
                return 0;
            }
            // widget:КИНД-СУФФИКС — любой вид любого размера (s, m, l) с подложкой (f): `widget:graph-lf`; для проверки всех видов подряд
            t if TARGETS.contains(&t) || t.strip_prefix("widget:").is_some_and(|r| crate::widgetkind::get(r.split('-').next().unwrap_or("")).is_some()) => targets.push(t.to_string()),
            t => {
                eprintln!("shot: unknown target {t}; `yarrod shot list`");
                return 2;
            }
        }
    }
    if targets.is_empty() {
        targets = TARGETS.iter().map(|s| s.to_string()).collect();
    }
    let mut set = if defaults { Settings::default() } else { Settings::load() };
    if !lang.is_empty() {
        set.lang = lang;
    }
    if let Some(l) = mode {
        set.light = l;
    }
    crate::i18n::set(&set.lang);
    yarro_px::rtl::set_digits(set.arabic_digits);
    yarro_px::time::set_hour12(set.clock12);
    yarro_px::gfx::set_vector_icons(set.vector_icons());
    let mut res = Res { icons: Icons::new(&set.icon_theme), fonts: Fonts::with(&set.font_family()), font: set.font_family(), iset: crate::app::icon_set(&set.icon_theme) };
    res.icons.set_style(crate::theme::Theme::new(set.accent_rgb(), set.tint, set.glass, set.lift, set.inner, set.light).icon_ramp(), set.icon_pixel, set.icon_tint);
    let mut st = State::new(set, mock_niri());
    st.apps = mock_apps();
    mock_tray(&mut st);
    st.sys.sample();
    mock_sys(&mut st.sys);
    if std::fs::create_dir_all(&out).is_err() {
        eprintln!("shot: cannot create {}", out.display());
        return 2;
    }
    crate::i18n::audit(crate::i18n::translated());
    yarro_px::gfx::watch_text(fit);
    let (mut bad, mut loose) = (0, 0);
    for t in &targets {
        let path = out.join(format!("{}.png", t.replace(':', "-")));
        // свой снимок может поменять настройку (walls-accent включает акцент из обоев): следующие снимки — с прежней
        let accent_before = st.set.wall_accent;
        let (wall_before, kanji_before) = (st.wall.clone(), st.set.wall_kanji);
        shoot(&mut st, &mut res, t, &path);
        st.set.wall_accent = accent_before;
        if t == "wall-transition" {
            st.wall = wall_before;
            st.wall_prev = None;
            st.set.wall_kanji = kanji_before;
        }
        if fit {
            // эти снимки и проверяют тесноту: там многоточие — задуманное
            let p: Vec<String> = yarro_px::gfx::fit_report().into_iter().filter(|p| !(CROWD.contains(&t.as_str()) && p.starts_with("cut "))).collect();
            loose += p.len();
            for s in p {
                println!("{}  layout: {s}", path.display());
            }
        }
        let missed: Vec<String> = crate::i18n::take_missed().into_iter().filter(|s| !NATIVE.contains(&s.as_str())).collect();
        if missed.is_empty() {
            println!("{}", path.display());
        } else {
            bad += missed.len();
            println!("{}  untranslated: {}", path.display(), missed.iter().map(|s| format!("«{s}»")).collect::<Vec<_>>().join(" "));
        }
    }
    if bad > 0 {
        eprintln!("shot: {bad} untranslated string(s): add them to PAIRS in i18n.rs or use tf!/tr()");
        return 1;
    }
    if loose > 0 {
        eprintln!("shot: {loose} text(s) do not fit: cut, past the edge or over another text");
        return 1;
    }
    0
}

/// --fit: надписи, которым не хватило места (длинные языки): обрезаны многоточием или по
/// строкам, вылезли за свою обрезку, легли на другую надпись того же холста
fn shoot(st: &mut State, res: &mut Res, target: &str, path: &Path) {
    // кадр движения знака yarro для проверки петли: XCY_SHOT_JELLY=0..15
    st.jelly = std::env::var("XCY_SHOT_JELLY").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let (kind, arg) = target.split_once(':').unwrap_or((target, ""));
    // образцы формы бара: свои настройки — только на этот снимок
    if kind == "bar" && !arg.is_empty() {
        let (set, media, wins) = (st.set.clone(), st.media.title.clone(), st.niri.wins.clone());
        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        st.set.bar_float = true;
        st.set.bar_split = arg == "split" || arg == "pills";
        st.set.bar_pills = arg == "pills";
        st.set.bar_center_align = "center".into();
        // свой вид бара: шрифт, цвет текста, акцент и прозрачность плашки (настройки → бар → плашка)
        if arg == "styled" {
            (st.set.bar_font, st.set.bar_ink, st.set.bar_accent, st.set.bar_alpha) = ("Liberation Serif".into(), "#f3e9d2".into(), "#4dd0c8".into(), 0.6);
        }
        // формы бара: hug и notch (по содержимому) и notch шириной в долю экрана (остаётся место острову)
        // выемка: самостоятельная (notch, notch-music, notch-event, notch-openN, notch-frameNN) и внутри бара другой формы (emb-<форма>[-musicб-openN])
        let notch_mods = v(&["launcher", "workspaces", "sep", "notchdyn", "sep", "net", "vol", "bat", "control"]);
        if arg.starts_with("notch-music") || arg.starts_with("notch-event") || arg.starts_with("notch-open") || arg.starts_with("notch-frame") || arg.starts_with("emb-") {
            st.set.bar_split = false;
            st.set.bar_left = v(&["launcher", "workspaces"]);
            st.set.bar_center = v(&["clock"]);
            st.set.bar_right = v(&["net", "vol", "bat", "control"]);
            if let Some(rest) = arg.strip_prefix("emb-") {
                // emb-hug, emb-pills, emb-float, emb-panel, дальше по желанию -music / -openN / -event
                let shape = rest.split('-').next().unwrap_or("");
                st.set.bar_notch = true;
                st.set.bar_notch_mods = v(&["notchdyn"]);
                st.set.bar_float = matches!(shape, "pills" | "float");
                st.set.bar_split = shape == "pills";
                st.set.bar_pills = shape == "pills";
                st.set.bar_shape = if shape == "hug" { "hug".into() } else { String::new() };
                // варианты вида: -pixel, -solid, -dark, -a60 (прозрачность выемки 60 %)
                for part in rest.split('-').skip(1) {
                    match part {
                        "pixel" | "solid" | "frost" | "outline" | "glow" => st.set.bar_panel = part.into(),
                        "dark" => st.set.bar_notch_color = "dark".into(),
                        "a60" => st.set.bar_notch_alpha = 0.6,
                        "teal" => st.set.bar_notch_color = "#4dd0c8".into(),
                        "warm" => {
                            st.set.bar_notch_ink = "#f3e9d2".into();
                            st.set.bar_notch_accent = "#ff9f43".into();
                        }
                        _ => {}
                    }
                }
            } else {
                st.set.bar_float = false;
                st.set.bar_shape = "notch".into();
                st.set.bar_notch_mods = notch_mods.clone();
            }
            if arg.contains("music") || arg.contains("open") || arg.contains("frame") {
                st.media.title = "Midnight City".into();
                st.media.artist = "M83".into();
                st.media.status = "Playing".into();
                st.viz = vec![0.3, 0.6, 0.4, 0.8, 0.5, 0.9, 0.35, 0.7, 0.45, 0.6, 0.3, 0.5, 0.8, 0.4, 0.6];
            }
            if arg.contains("event") {
                st.set.island = true;
                st.osd = Some(("vol", std::time::Instant::now()));
            }
            crate::bar::set_notch_frame(None);
            if let Some(i) = arg.find("open") {
                let tab: usize = arg[i + "open".len()..].chars().take(1).collect::<String>().parse().unwrap_or(0);
                crate::bar::set_notch_state(true, tab);
            } else if let Some(i) = arg.find("frame") {
                // кадр анимации: notch-frame25 — на четверти раскрытия
                let pct: f32 = arg[i + "frame".len()..].parse().unwrap_or(50.0);
                crate::bar::set_notch_state(true, 1);
                crate::bar::set_notch_frame(Some(pct / 100.0));
            } else {
                crate::bar::set_notch_state(false, 0);
            }
        }
        if matches!(arg, "hug" | "notch" | "notch-wide") {
            st.set.bar_float = false;
            st.set.bar_split = false;
            st.set.bar_shape = if arg == "hug" { "hug".into() } else { "notch".into() };
            st.set.bar_notch_fit = arg == "notch";
            if arg == "notch-wide" {
                st.set.bar_width_pc = 60;
            }
            st.set.bar_notch_mods = notch_mods.clone();
            st.set.bar_left = v(&["launcher", "workspaces"]);
            st.set.bar_center = v(&["clock"]);
            st.set.bar_right = v(&["net", "vol", "bat", "control"]);
        }
        if arg == "hug-solid" {
            st.set.bar_float = false;
            st.set.bar_split = false;
            st.set.bar_shape = "hug".into();
            st.set.bar_alpha = 1.0;
            st.set.bar_left = v(&["launcher", "workspaces"]);
            st.set.bar_center = v(&["clock"]);
            st.set.bar_right = v(&["net", "vol", "bat", "control"]);
        }
        if arg == "emb-squeezed" {
            // тесный бар: длинная левая группа прижимает середину — часы должны остаться внутри своей плашки
            st.set.bar_float = true;
            st.set.bar_split = true;
            st.set.bar_split_gap = 17;
            st.set.bar_notch = true;
            st.set.bar_notch_mods = v(&["notchdyn"]);
            st.set.bar_left = v(&["launcher", "workspaces", "sep", "cpu", "temp", "ram", "disk", "gpu", "media", "sep", "mode", "weather"]);
            st.set.bar_right = v(&["net", "vol", "bat", "control"]);
            st.media.title = "Midnight City".into();
            st.media.status = "Paused".into();
            st.set.bar_notch_show = "clock".into();
        }
        if arg == "pills" {
            // таблетки (BN1): у каждой группы своя плашка, как в раскладке bnsplits
            st.set.bar_width_pc = 100;
            st.set.bar_left = v(&["workspaces", "sep", "cpu", "temp", "ram"]);
            st.set.bar_center = v(&["clock", "sep", "weather"]);
            st.set.bar_right = v(&["caffeine", "night", "notif", "vol", "bt", "net", "sep", "bat"]);
        } else if arg == "pill" {
            // как в issue: плашка 60 %, столы и длинный трек слева, часы ровно по центру
            st.set.bar_width_pc = 60;
            st.set.bar_left = v(&["workspaces", "sep", "media"]);
            st.set.bar_center = v(&["clock"]);
            st.set.bar_right = v(&["settings", "net", "vol", "temp"]);
            st.media.title = "a very long track title that pushes the clock".into();
        } else if arg.starts_with("island") {
            // остров в баре: таблетка по середине поверх часов
            st.set.island = true;
            st.set.bar_width_pc = 100;
            st.set.bar_left = v(&["workspaces", "sep", "media"]);
            st.set.bar_center = v(&["clock"]);
            st.set.bar_right = v(&["tray", "net", "vol", "sep", "settings", "power"]);
            st.bright = Some(0.65);
            if arg == "island-crowd" {
                st.set.bar_left = v(&["launcher", "sep", "workspaces", "sep", "tasks"]);
                st.set.bar_right = v(&["tray", "net", "vol", "sep", "settings", "power"]);
                st.media.title = "Midnight City".into();
                for i in 3..=14u64 {
                    st.niri.wins.push(Win { id: i, app_id: "kitty".into(), title: format!("~/src/project-{i}"), ws: Some(1), ..Default::default() });
                }
            }
            match arg {
                "island-vol" => st.osd = Some(("volume", Instant::now())),
                "island-bright" => st.osd = Some(("bright", Instant::now())),
                _ => {
                    let mut n = mock_note();
                    n.id = 1;
                    n.app = "mail".into();
                    n.summary = "New mail".into();
                    n.body = "From Sam".into();
                    n.count = if arg == "island-count" { 3 } else { 1 };
                    st.notifs.history = vec![n];
                    st.notifs.popups = vec![1];
                }
            }
        } else if arg == "updates" {
            // UPD шаг 7: обновления ждут — точка на шестерёнке
            st.set.bar_width_pc = 100;
            st.set.bar_right = v(&["net", "vol", "sep", "clock", "sep", "settings", "power"]);
            let mut sm = yarro_updates::model::Summary::default();
            sm.total = 5;
            st.ups.state = Some(yarro_updates::model::UpdState { summary: sm, ..Default::default() });
        } else if arg == "compact" {
            // #11: трей стрелкой и короткая температура
            st.set.bar_width_pc = 100;
            st.set.tray_mode = "arrow".into();
            st.set.temp_style = "compact".into();
            st.set.bar_right = v(&["tray", "sep", "net", "cpu", "temp", "sep", "vol", "sep", "clock", "sep", "settings", "power"]);
        } else if arg.starts_with("tasks") {
            // #28: окна стола в любой группе, своей ширины; в тесноте сжимаются только они
            st.set.bar_width_pc = 100;
            st.media.title = "Midnight City".into();
            let (l, c, r): (&[&str], &[&str], &[&str]) = match arg {
                "tasks-left" => (&["launcher", "sep", "workspaces", "sep", "tasks"], &["clock"], &["tray", "net", "vol", "sep", "settings", "power"]),
                "tasks-right" => (&["launcher", "sep", "workspaces"], &["clock"], &["tasks", "sep", "net", "vol", "sep", "settings", "power"]),
                _ => (&["launcher", "sep", "workspaces"], &["tasks", "sep", "clock", "media"], &["tray", "net", "vol", "sep", "settings", "power"]),
            };
            (st.set.bar_left, st.set.bar_center, st.set.bar_right) = (v(l), v(c), v(r));
            if arg == "tasks-crowd" {
                for i in 3..=14u64 {
                    st.niri.wins.push(Win { id: i, app_id: "kitty".into(), title: format!("~/src/project-{i}"), ws: Some(1), ..Default::default() });
                }
            }
        } else if arg.starts_with("left") || arg.starts_with("right") {
            // боковой бар: столбец модулей; -float — плашка 70 % высоты, -full — все узкие виды разом
            st.set.bar_pos = if arg.starts_with("left") { "left" } else { "right" }.into();
            st.set.bar_float = arg.ends_with("float");
            st.set.bar_width_pc = if arg.ends_with("float") { 70 } else { 100 };
            st.media.title = "Midnight City".into();
            if arg.ends_with("full") {
                st.set.clock_seconds = true;
                st.set.cpu_style = "graph".into();
                st.set.bar_left = v(&["launcher", "sep", "workspaces", "sep", "tasks"]);
                st.set.bar_center = v(&["clock", "sep", "media"]);
                st.set.bar_right = v(&["privacy", "tray", "sep", "kb", "cpu", "ram", "temp", "netspeed", "sep", "weather", "night", "notif", "vol", "net", "sep", "settings", "power"]);
                mock_privacy(st);
                mock_weather(st, true);
            } else if arg.ends_with("float") {
                st.set.bar_left = v(&["launcher", "sep", "workspaces"]);
                st.set.bar_center = v(&["tasks"]);
                st.set.bar_right = v(&["tray", "sep", "cpu", "vol", "net", "sep", "clock", "sep", "power"]);
            }
        } else if arg == "privacy" {
            // индикатор приватности: микрофон, камера и показ экрана заняты разом
            st.set.bar_width_pc = 100;
            st.set.bar_right = v(&["privacy", "sep", "net", "vol", "sep", "clock", "sep", "settings", "power"]);
            mock_privacy(st);
        } else if arg.starts_with("sys") {
            // #8: видеокарта и диск рядом с цп, озу и температурой; sys-graph — стилем «график»
            st.set.bar_width_pc = 100;
            st.set.cpu_style = if arg == "sys-graph" { "graph" } else if arg == "sys-number" { "number" } else { "gauge" }.into();
            st.set.bar_right = v(&["cpu", "ram", "gpu", "temp", "disk", "sep", "weather", "sep", "clock"]);
            mock_weather(st, true);
            let sy = &mut st.sys;
            (sy.has_gpu, sy.gpu_sleep, sy.gpu_load, sy.gpu_temp, sy.disk) = (true, false, 0.42, 61.0, 0.73);
            for i in 0..40 {
                sy.h_gpu_load.push(((i * 5 % 13) as f32 / 13.0) * 0.9);
            }
        } else {
            st.set.bar_width_pc = 100;
        }
        shoot(st, res, "bar", path);
        st.set = set;
        st.ups.state = None;
        st.osd = None;
        st.notifs.history.clear();
        st.notifs.popups.clear();
        st.media.title = media;
        st.niri.wins = wins;
        (st.mic, st.camera, st.niri.casts) = (vec![], vec![], vec![]);
        return;
    }
    st.modal = None;
    st.welcome = None;
    st.mods_here = crate::welcome::Here::all();
    st.popup = None;
    st.menu = None;
    if !(kind == "bar" && st.set.island) {
        st.osd = None;
    }
    st.curtain = None;
    st.locked = false;
    if st.wall.is_none() && (matches!(kind, "bar" | "lock") || target == "settings:wall") {
        // обои — как у шелла, только без нити
        st.wall = crate::wall::prepare(&crate::wall::Job::new(&st.set, &st.t, 1920, 1080, crate::wall::source(st))).0.map(std::rc::Rc::new);
    }
    let (w, h) = match kind {
        // бар как на мониторе 1920: с отступом и тенью, если он плашкой
        "bar" if crate::bar::vert(&st.set) => {
            // боковой — столбец монитора 1080 в высоту и полоска стола рядом
            let (m, _, th) = crate::bar::geo(&st.set, 1080);
            (m + th + 6, 1080)
        }
        "bar" => {
            let (top, _, sh) = crate::bar::geo(&st.set, 1920);
            (1920, (top + sh + 6).max(BAR_H))
        }
        "settings" => {
            st.modal = Some(Modal::Settings);
            st.stab = crate::settings::find(if arg.starts_with("access") { "access" } else { arg }).map(|t| t.id).unwrap_or("color");
            // высокая контрастность: тема считается заново, как после переключателя
            if arg == "access-hc" {
                st.set.high_contrast = true;
                st.t = st.set.theme();
            }
            if arg == "diag" {
                // образец: не процессы этой машины
                st.diag = Some(crate::diagtab::Diag {
                    procs: vec![("yarrod".into(), 10.4, 20), ("yarro-agents".into(), 2.6, 5), ("xcy-files --portal".into(), 0.8, 3)],
                    present: 22,
                    missing: vec![("wlsunset", "ночной свет", false), ("tesseract", "текст со скриншота", false)], // i18n-ok
                    niri: "niri 26.04-yarro.6".into(),
                    overrides: 1,
                    last_override: "2026-11-20 14:02 · 3.2.1 · unsigned".into(),
                    // a sample of the health section: a few findings of different weight
                    findings: crate::health::evaluate(&crate::health::Probe {
                        disk_free: Some(8),
                        mismatched: vec![("xcy-files".into(), "3.2.0".into())],
                        failed_units: vec!["app-picom@autostart.service".into()],
                        battery_health: Some(52),
                        ..Default::default()
                    }),
                });
            }
            // как на ноутбуке ASUS в режиме Eco: только встроенная карта, прошивка выключила дискретную (F6)
            st.set.game_gpu_eco_ok = arg == "games-eco-ok";
            st.game_probe.gpu = if arg.starts_with("games-eco") {
                crate::gpu::Report { gpus: vec![crate::gpu::Gpu { vendor: "intel", pci: "0000:00:02.0".into(), driver: Some("i915".into()) }], asus_dgpu_disabled: Some(true) }
            } else {
                Default::default()
            };
            st.game_probe.asusctl = arg.starts_with("games-eco");
            // the list: one game that can start, one that stops at a step (the page shows the step under the name)
            if arg == "games" || arg == "games-open" || arg.starts_with("games-eco") {
                st.game_list = vec![
                    crate::games::GameRow { id: "being-a-dik".into(), name: "Being a DIK".into(), preset: "balanced".into(), gpu: String::new(), problem: None },
                    crate::games::GameRow { id: "win-game".into(), name: "Windows game".into(), preset: "performance".into(), gpu: "discrete".into(), problem: Some("«runner»: no Proton runner: yarro-game prepare".into()) },
                ];
                // the settings of the first game open (the values of the balanced preset)
                if arg == "games-open" {
                    let v = [("gpu", "auto"), ("window", "default"), ("scale", "0"), ("upscale", "off"), ("fps", "0"), ("sync", "auto"), ("shader_cache", "game"), ("overlay", "off"), ("gamemode", "on"), ("backup_saves", "off")];
                    st.game_open = Some(("being-a-dik".into(), v.iter().map(|(k, x)| (k.to_string(), x.to_string())).collect()));
                }
            }
            if arg.starts_with("games-eco") || arg == "games-open" {
                st.stab = "games";
            }
            // the page is longer than the window: show its end, where the list of games is
            if arg == "games-open" {
                st.sscroll = (400, "games");
            }
            if arg == "phone" {
                st.phone.found = Some(crate::phone::Found {
                    tool: true,
                    devs: vec![
                        crate::phone::Dev { id: "0123abcd".into(), name: "Pixel 8".into(), paired: true, reachable: true },
                        crate::phone::Dev { id: "4455cc".into(), name: "tablet".into(), paired: true, reachable: false },
                        crate::phone::Dev { id: "77ee".into(), name: "new phone".into(), paired: false, reachable: true },
                    ],
                });
            }
            if arg == "bt" {
                // образец, а не адаптер этой машины: подключённые с зарядом, сопряжённое, новое рядом
                mock_bt(st);
                st.bt.discovering = true;
            }
            if st.sel_widget == 0 {
                st.sel_widget = st.set.widgets.first().map(|w| w.id).unwrap_or(0);
            }
            // вкладка «бар», раздел «вид»: форма бара, отступы
            st.bar_ed.look = arg == "bar-look" || arg == "bar-clock";
            st.bar_ed.notch = arg == "bar-notch";
            // вкладка «цвет», раздел «темы» (#8): свои темы карточками
            st.color_page = match arg {
                "color-themes" => 1,
                "color-apps" | "color-apps-scroll" | "color-catalog" => 2,
                _ => 0,
            };
            // #27: итог перекраски — свой fastfetch, своя палитра starship, шаблоны с разным итогом
            if st.color_page == 2 {
                let tpl = |file: &str, output: &str, state: &str, keys: &[&str]| crate::restyle::Tpl { file: file.into(), output: output.into(), state: state.into(), keys: keys.iter().map(|k| k.to_string()).collect() };
                st.set.templates_off = vec!["dunst".into()];
                st.restyle = crate::restyle::Status {
                    fetch: Some("~/.config/fastfetch/yarro.jsonc".into()),
                    starship: Some("catppuccin_mocha".into()),
                    tpls: vec![
                        tpl("equibop.css", "~/.config/equibop/themes/yarro.css", "ok", &[]),
                        tpl("waybar.css", "~/.config/waybar/colors.css", "hand", &[]),
                        tpl("rofi.rasi", "~/.config/rofi/yarro.rasi", "unknown", &["acccent"]),
                        tpl("vesktop-a-very-long-template-name.css", "~/.config/vesktop/themes/a/very/deep/folder/with/a/long/name/yarro.theme.css", "ok", &[]),
                        tpl("dunst", "~/.config/dunst/dunstrc.d/yarro.conf", "off", &[]),
                        tpl("helix", "~/.config/helix/themes/yarro.toml", "ok", &[]),
                    ],
                };
            }
            if st.color_page == 1 {
                let card = |name: &str, accent: u32, light: bool, wall: bool| crate::bundle::Card { name: name.into(), accent, light, wall };
                st.themes = vec![card("ash-dark", 0xa8a29c, false, false), card("sakura dusk", 0xd9577c, false, true), card("paper", 0x3a9fd0, true, false), card("amber-light", 0xd98e1f, true, true), card("venom", 0x5fae34, false, false)];
                st.theme_note = crate::tf!("сохранена: {}", "saved: {}", "salvo: {}", "ash-dark");
            }
            // обои с skwd-wall: он стоит и включён, выбрано видео (здесь — его кадр)
            st.skwd_here = arg == "wall-skwd";
            if arg == "wall-skwd" {
                st.stab = "wall";
                st.set.wall_skwd = true;
                st.skwd.pick = Some(("/home/you/Videos/wallpapers/neon-rain.jpg".into(), "video".into()));
            } else if st.set.wall_skwd && st.skwd.pick.as_ref().is_some_and(|p| p.0.starts_with("/home/you")) {
                st.set.wall_skwd = false;
                st.skwd.pick = None;
            }
            if arg == "bar-look" {
                st.stab = "bar";
            }
            if arg == "bar-notch" {
                st.stab = "bar";
                st.set.bar_notch = true;
            }
            if arg == "bar-clock" {
                // раздел «вид», пролистанный до часов и календаря: 12-часовой формат, дата по-американски
                st.stab = "bar";
                st.set.clock12 = true;
                st.set.date_style = "md".into();
                st.set.week_start = "sun".into();
                st.sscroll = (480, "bar");
                st.sscroll_h.set(1200);
            }
            if arg == "bar-drag" {
                // фишка «часы» в руке над правым рядом, щель раскрыта
                st.stab = "bar";
                st.bar_ed.drag = Some(crate::settings::BDrag { from: None, name: "clock".into(), x: 430, y: 196, off: (20, 12), target: Some((2, 3)), at: Instant::now() - std::time::Duration::from_secs(1) });
            }
            if arg == "screens" {
                st.disp.outs = crate::displays::mock();
            }
            // the same page under syndr: one 5K2K ultrawide, finer scales, color depth
            if arg == "screens-syndr" {
                st.stab = "screens";
                st.disp.outs = crate::displays::mock_syndr();
                st.disp.orig = st.disp.outs.clone();
                st.disp.sel = 0;
            }
            if arg == "syndr" {
                st.syn = crate::syntab::mock();
            }
            if arg == "updates-software" {
                st.sys_upd.fam = Some((crate::sysupd::Family::Fedora, "Fedora Linux 45".to_string()));
                st.sys_upd.found = Some(crate::sysupd::Found { total: 383, safe: Some(357), held: vec![("the base of the system".into(), 9), ("graphics drivers".into(), 8), ("boot and kernel".into(), 7), ("our own session".into(), 1), ("major version 0 -> 1".into(), 1)], err: String::new(), fw: Some(2) });
            }
            // поиск виден только на своей картинке: иначе он тянется в каждую следующую (state общий на весь прогон) и вместо вкладки рисуются результаты
            st.search_scroll = 0;
            if arg == "search" || arg == "search-long" {
                // search-long: many results, the list scrolled down and the 9th row selected (the page behind keeps its own place)
                st.search_field.set(if arg == "search" { "caff" } else { "s" });
                st.field_focus = Some("set_search");
                if arg == "search-long" {
                    st.search_scroll = 260;
                    st.search_sel = ("s".to_string(), 8);
                    st.sscroll_h.set(1200);
                }
            } else {
                st.search_field.set("");
                if st.field_focus == Some("set_search") {
                    st.field_focus = None;
                }
            }
            if arg == "startup" {
                crate::startup::mock();
            }
            if arg == "bar-designs" {
                st.stab = "bar";
                st.bar_ed.designs = true;
                // свой дизайн для картинки: не читается с диска
                crate::barlib::set_mock(Some(vec![crate::barlib::BarDesign { id: "mine".into(), name: "Evening notch".into(), settings: crate::barlib::snapshot(&st.set), ..Default::default() }]));
                st.bar_name.set("Desk bar");
            }
            if arg == "widgets-gallery" || arg == "widgets-gallery-end" {
                st.stab = "widgets";
                st.widget_gallery = true;
                // -end: прокручена вниз, к «мои дизайны»
                if arg == "widgets-gallery-end" {
                    st.sscroll = (2700, "widgets");
                }
                // библиотека для картинки: пустая, а у -end один свой дизайн (не читается с диска)
                let mut mine = vec![];
                if arg == "widgets-gallery-end" {
                    let mut w = crate::config::Widget::new(0, "clock");
                    w.design = "washi".into();
                    w.seconds = false;
                    mine.push(crate::widgetlib::Design { id: "japanese-clock-my-version".into(), name: "Japanese clock — my version".into(), parent: "clock:washi".into(), widget: w, ..Default::default() }); // i18n-ok
                }
                crate::widgetlib::set_mock(Some(mine));
            }
            if arg == "widgets-panels" {
                st.stab = "widgets";
                st.widget_panels = true;
            }
            if arg == "widgets-layouts" {
                st.stab = "widgets";
                st.widget_layouts = true;
                st.layout_note = Some("aurora".into());
            }
            if arg == "widgets-scripts" {
                st.stab = "widgets";
                st.widget_scripts = true;
            }
            if arg == "widgets" {
                // все виды и источники в списке, чтобы --lang en видел каждую подпись
                let mut ws = vec![];
                for (i, (k, _)) in crate::widgetkind::kinds().enumerate() {
                    ws.push(crate::config::Widget::new(i as u32 + 1, k));
                }
                for (i, (src, _)) in crate::widgets::SOURCES.iter().enumerate() {
                    ws.push(crate::config::Widget { source: src.to_string(), ..crate::config::Widget::new(20 + i as u32, "graph") });
                }
                st.set.widgets = ws;
                st.sel_widget = 1;
            }
            if arg == "shots-scroll" {
                // the very bottom of the capture page: the key list must be reachable
                st.stab = "shots";
                st.sscroll = (540, "shots");
                st.sscroll_h.set(1300);
            }
            if arg == "color-apps-scroll" {
                // низ страницы «программы»: итог своих шаблонов (#27)
                st.stab = "color";
                st.sscroll = (400, "color");
                st.sscroll_h.set(1200);
            }
            if arg == "color-catalog" {
                // самый низ: готовые шаблоны (#31), helix уже добавлен
                st.stab = "color";
                st.sscroll = (960, "color");
                st.sscroll_h.set(1800);
            }
            if arg.starts_with("look") {
                // наборы значков и курсоров этой машины (как их соберёт нить), на образце — с прокруткой к ним
                let (ramp, pixel, tint) = (st.t.icon_ramp(), st.set.icon_pixel, st.set.icon_tint);
                st.sets = Some(crate::iconsets::build(ramp, pixel, tint));
                st.sets_note = crate::tf!("поставлено: {}", "installed: {}", "instalado: {}", "Bibata-Modern-Ice");
            }
            if arg == "look-sets" {
                st.stab = "look";
                st.sscroll = (330, "look");
                st.sscroll_h.set(1400);
            }
            if arg == "system-scroll" {
                // вкладка пролистана: шапка и полоса прокрутки на месте, зоны под шапкой обрезаны
                st.stab = "system";
                st.sscroll = (90, "system");
                st.sscroll_h.set(900);
            }
            if let Some(k) = arg.strip_prefix("login") {
                // образец: стоит и вошли / не поднялся / не установлен
                st.stab = "login";
                st.login_probe = crate::login::Probe {
                    installed: k != "-none",
                    look: k != "-none",
                    dm: Some(k != "-none"),
                    last: match k {
                        "-fail" => "2026-11-07 10:58:27 text it did not come up 2 times in a row".into(),
                        "-none" => String::new(),
                        _ => "2026-11-07 10:59:43 ok 412".into(),
                    },
                };
            }
            // страница «изменённое»: несколько отличий от заводского
            if arg == "changed-some" {
                st.stab = "changed";
                st.set.bar_pills = true;
                st.set.accent = "#c82828".into();
                st.set.dnd = true;
                st.set.notif_max = 5;
            }
            if arg.starts_with("updates") {
                // образец, а не то, что стоит на этой машине
                st.stab = "updates";
                st.upd = crate::update::Upd::mock(arg);
                // новая страница (updpage.rs): «updates» — всё свежее; «updates-software» — система, приложения, защита;
                // остальные образцы — про выпуски самого yarro: «дополнительно» раскрыто и страница прокручена к нему
                use yarro_updates::model::{summarize, Group, Item, Kind, UpdState};
                let it = |g: Group, n: &str, v: &str, k: Kind| Item { group: g, name: n.into(), version: v.into(), kind: k, from: "updates".into(), id: String::new() };
                let items = if arg == "updates-software" {
                    vec![it(Group::System, "kernel-core", "7.9.0", Kind::Normal), it(Group::System, "firefox", "151.0", Kind::Security), it(Group::System, "mesa-dri-drivers", "26.1", Kind::Bugfix), it(Group::System, "libtsm", "4.8.1", Kind::Normal), it(Group::Apps, "Discord", "0.0.90", Kind::Normal), it(Group::Apps, "Android Studio", "2026.2", Kind::Normal)]
                } else {
                    vec![]
                };
                let summary = summarize(&items);
                st.ups = crate::updpage::Ups { state: Some(UpdState { checked: yarro_px::time::unix_now() - 600, summary, items, ..Default::default() }), ..Default::default() };
                if arg == "updates-software" {
                    st.ups.open = Some(Group::System);
                } else if arg == "updates-prepared" || arg == "updates-scheduled" {
                    // UPD шаг 4: скачано и ждёт перезапуска / уже поставлено на перезапуск
                    let items = vec![it(Group::System, "kernel-core", "7.9.0", Kind::Normal), it(Group::System, "firefox", "151.0", Kind::Security)];
                    st.ups.state = Some(UpdState { checked: yarro_px::time::unix_now() - 60, summary: summarize(&items), items, prepared: true, scheduled: arg == "updates-scheduled", ..Default::default() });
                } else if arg != "updates" && !arg.starts_with("updates-main") {
                    st.ups.advanced = true;
                    st.sscroll = (230, "updates");
                }
            }
            if let Some(k) = arg.strip_prefix("keys-") {
                // запись сочетания в разгаре; свои команды с одной записью
                st.stab = "keys";
                if k == "rec" {
                    st.keys.capture = Some("launcher".into());
                } else if k == "layout" {
                    st.keys.cat = "layout";
                } else {
                    st.keys.cat = "custom";
                    st.set.custom_binds = vec![crate::keys::Custom { key: "Mod+Shift+B".into(), cmd: "kitty -e btop".into() }];
                    st.keys.new_key = "Mod+Alt+M".into();
                }
            }
            crate::settings::SIZE
        }
        "welcome" => {
            st.modal = Some(Modal::Settings);
            crate::welcome::mock(st, arg);
            crate::settings::SIZE
        }
        "launcher" | "clipboard" => {
            st.modal = Some(Modal::Launcher);
            st.launcher.open(kind == "clipboard", &st.apps, &st.niri.wins);
            if kind == "clipboard" {
                // свой буфер, не владельца: текст, картинка с миниатюрой и картинка, что ещё декодируется
                st.launcher.pins = vec![];
                st.launcher.clip_lines = ["13\t/home/user/Projects/yarro/README.md", "12\thttps://github.com/Trendorin/yami", "11\t[[ binary data 812 KiB png 1920x1080 ]]", "10\tcargo build --release", "9\t[[ binary data 40 KiB jpeg 640x480 ]]", "8\tniri msg focused-window"].map(String::from).to_vec();
                let px = (0..48 * 24).map(|i| { let (x, y) = (i % 48, i / 48); 0xff000000 | ((x * 5) as u32) << 16 | ((y * 8) as u32) << 8 | 0x60 }).collect();
                st.launcher.thumbs.insert("11".into(), Some(crate::gfx::Img { w: 48, h: 24, px }));
                st.launcher.refresh(&st.apps, &st.niri.wins);
            }
            // launcher:calc, :find (окна и настройки), :cmd, :all (Ctrl+A)
            let q = match arg {
                "calc" => "2+2*3",
                "find" => "vrr",
                "win" => "wiki",
                "cmd" => "> btop",
                "emoji" => ":fish",
                "setting" => "?caffeine",
                "all" => "firefox",
                "search" => "cargo rel",
                _ => "",
            };
            if !q.is_empty() {
                st.launcher.field.set(q);
                if arg == "all" {
                    st.launcher.field.select_all();
                }
                st.launcher.refresh(&st.apps, &st.niri.wins);
            }
            crate::launcher::SIZE
        }
        "reply" => {
            st.modal = Some(Modal::Reply);
            st.reply = crate::reply::Reply { id: 1, app: "Telegram".into(), summary: "Ann: are we still on for tonight?".into(), field: Default::default() };
            st.reply.field.set("yes, at 8");
            crate::reply::SIZE
        }
        "power" | "power-armed" => {
            // DH13: «выключить» нажато один раз — кнопка просит нажать ещё раз
            st.power_arm = (kind == "power-armed").then(|| ("poweroff".to_string(), Instant::now()));
            st.modal = Some(Modal::Power);
            crate::power::SIZE
        }
        "displays" => {
            st.modal = Some(Modal::Displays);
            st.dm = crate::displaymode::mock();
            crate::displaymode::SIZE
        }
        "gallery-window" => {
            st.modal = Some(Modal::Gallery);
            crate::gallery::SIZE
        }
        "cheat" => {
            st.modal = Some(Modal::Cheat);
            // nothing matches: the shared empty state
            if arg == "none" {
                st.cheat.field.set("zzzzqq");
            }
            crate::cheat::SIZE
        }
        "wall-transition" => {
            // DH2: на середине перехода — клетки прежних обоев (тёмные полосы) ещё не растаяли поверх новых (полосы акцента)
            let (w, h) = (960, 540);
            let img = |a: u32, b: u32| crate::gfx::Img { w, h, px: (0..w * h).map(|i| if (i / w / 60) % 2 == 0 { 0xff000000 | a } else { 0xff000000 | b }).collect() };
            let t = st.t;
            st.wall = Some(std::rc::Rc::new(img(t.red.0 & 0xffffff, t.ember.0 & 0xffffff)));
            st.wall_prev = Some(std::rc::Rc::new(img(t.bg.0 & 0xffffff, t.panel.0 & 0xffffff)));
            st.wall_changed = Instant::now() - std::time::Duration::from_millis(350);
            st.set.wall_kanji = false;
            (w, h)
        }
        "walls" | "walls-accent" | "walls-1080" => {
            st.modal = Some(Modal::Walls);
            if kind == "walls-accent" || kind == "walls-1080" {
                st.set.wall_accent = true;
            }
            crate::walls::mock(st);
            if kind == "walls-1080" {
                (1920, 1080)
            } else {
                crate::walls::SIZE
            }
        }
        "popup" => {
            // как у бара: бар с пиксельным стилем — панель сети рисуется тем же стилем
            if arg == "net-bar" {
                st.set.bar_panel = "pixel".into();
                st.set.bar_alpha = 0.7;
            }
            // история по программам: у Mail три уведомления (группа раскрыта), у Chat два (свёрнута), у Steam одно
            if arg == "cal-groups" {
                st.notifs.history.clear();
                for (i, (app, sum)) in [("Mail", "Weekly report"), ("Chat", "Anna: see you at 7"), ("Mail", "Invoice 1042"), ("Steam", "Download complete"), ("Chat", "Omar: ok"), ("Mail", "Meeting moved")].into_iter().enumerate() {
                    let mut n = mock_note();
                    n.id = i as u32 + 1;
                    n.app = app.into();
                    n.summary = sum.into();
                    n.body = String::new();
                    st.notifs.history.push(n);
                }
                st.notif_open = Some("mail".into());
            }
            if arg == "profile" {
                st.prof = crate::profile::Prof { present: true, active: "performance".into(), list: vec!["power-saver".into(), "balanced".into(), "performance".into()], degraded: String::new() };
            }
            if arg == "net" || arg == "wifi" || arg == "net-bar" {
                mock_net(st, arg == "wifi");
            }
            if arg == "bt" {
                mock_bt(st);
            }
            if arg == "privacy" {
                mock_privacy(st);
            }
            if arg.starts_with("control") {
                mock_net(st, true);
                mock_bt(st);
                st.audio.volume = 0.62;
                st.audio.ready = true;
                st.bright = Some(0.4);
                st.set.dnd = true;
                if arg == "control-failed" {
                    // Y4: Bluetooth нажали 6 с назад, а он так и не включился
                    st.tile_pending = Some(("bt", !st.bt.powered, Instant::now() - std::time::Duration::from_secs(6)));
                }
            }
            if arg == "sound" {
                // два выхода и два микрофона: видны оба списка выбора (#10); у выхода два разъёма
                use crate::audio::{AudioState, Dev, Port, Stream};
                let dev = |n: &str, d: &str| Dev { name: n.into(), desc: d.into(), vol: 0.6, ..Default::default() };
                let port = |n: &str, d: &str| Port { name: n.into(), desc: d.into() };
                let card = Dev { ports: vec![port("analog-output-lineout", "Line Out"), port("analog-output-headphones", "Headphones")], port: "analog-output-lineout".into(), ..dev("speakers", "Built-in Audio Analog Stereo") };
                st.audio = AudioState {
                    ready: true,
                    volume: 0.62,
                    sink: "speakers".into(),
                    sinks: vec![card, dev("hdmi", "HDMI / DisplayPort")],
                    source: "usb-mic".into(),
                    sources: vec![dev("built-in", "Built-in Audio Analog Stereo"), dev("usb-mic", "USB Microphone")],
                    mic: 0.8,
                    streams: vec![Stream { idx: 1, app: "mpv".into(), title: "Pixel Rain".into(), icon: "mpv".into(), vol: 1.0, muted: false }],
                    ..Default::default()
                };
            }
            if arg.starts_with("media") || arg == "sound" || arg == "control-media" {
                // играет: эквалайзер виден; за миг снимка позиция не сдвинется (во всплывашке звука
                // плеер виден, только когда модуля media в баре нет: --defaults)
                let at = std::time::Instant::now();
                st.media = crate::media::MediaState { inst: "mpv".into(), player: "mpv".into(), status: "Playing".into(), artist: "Ash Field".into(), title: "Pixel Rain".into(), art: String::new(), length: 245.0, pos: 83.0, at, played: Some(at), shuffle: Some(false), looping: "Playlist".into() };
                // второй плеер на паузе: в шапке всплывашки — переключатель «mpv 1/2» (#24)
                let other = crate::media::MediaState { inst: "spotify".into(), player: "spotify".into(), status: "Paused".into(), title: "Dust".into(), ..Default::default() };
                st.players = vec![st.media.clone(), other];
                st.viz = (0..32).map(|i| ((i * 7 % 11) as f32 / 11.0) * 0.8 + 0.1).collect();
            }
            // виды всплывашки музыки (#13): без эквалайзера, с текстом (с метками, простым), коротко, текста нет
            if arg.starts_with("weather") {
                mock_weather(st, arg != "weather-none");
            }
            let arg = if arg.starts_with("weather") { "weather" } else if arg == "cal-groups" { "cal" } else { arg };
            if let Some(v) = arg.strip_prefix("media-") {
                st.set.media_viz = if v == "flat" { "off" } else { "bars" }.into();
                st.set.media_view = match v {
                    "plain" => "lyrics",
                    "none" => "both",
                    "flat" => "cover",
                    v => v,
                }
                .into();
                let text = if v == "plain" { MOCK_LYRICS.lines().map(|l| l.get(10..).unwrap_or("")).collect::<Vec<_>>().join("\n") } else { MOCK_LYRICS.to_string() };
                let (lines, synced) = crate::lyrics::parse(if v == "none" { "" } else { &text });
                st.lyrics = crate::lyrics::Lyrics { key: crate::lyrics::key(&st.media), lines, synced, done: true, shown: None };
            }
            let arg = if arg.starts_with("media") { "media" } else if arg.starts_with("control") { "control" } else { arg };
            let k = crate::popups::KINDS.iter().copied().find(|k| *k == arg).unwrap_or(if arg == "wifi" || arg == "net-bar" { "net" } else { "cal" });
            st.popup = Some(Popup { kind: k, at: (String::new(), 0, 0) });
            crate::popups::size(k, st)
        }
        "tip" => {
            let key: &'static str = match arg {
                "night" => {
                    st.set.night = true;
                    "night"
                }
                "battery" => {
                    st.sys.bat = Some(crate::sys::Bat { watts: Some(11.8), health: Some(84), pct: 64, charging: false, plugged: false, mins: Some(215) });
                    "battery"
                }
                "profile" => {
                    st.prof = crate::profile::Prof { present: true, active: "balanced".into(), list: vec!["power-saver".into(), "balanced".into(), "performance".into()], degraded: String::new() };
                    "profile"
                }
                "net" => {
                    st.sys.online = true;
                    st.sys.wifi = true;
                    st.sys.ip = "192.168.1.24".into();
                    st.sys.rx = 1_250_000.0;
                    st.sys.tx = 84_000.0;
                    st.net.active = vec![("Home 5G".into(), "wifi".into(), "wlan0".into())];
                    "net"
                }
                "bt" => {
                    mock_bt(st);
                    "bt"
                }
                "vol" => {
                    st.audio.ready = true;
                    st.audio.volume = 0.62;
                    st.audio.sink = "speakers".into();
                    st.audio.sinks = vec![crate::audio::Dev { name: "speakers".into(), desc: "Built-in Audio Analog Stereo".into(), ..Default::default() }];
                    "vol"
                }
                "kb" => {
                    st.niri.kb_names = vec!["English (US)".into(), "Arabic".into()];
                    st.niri.kb_idx = 1;
                    "kb"
                }
                "clock" => {
                    st.set.hijri = true;
                    "clock"
                }
                "privacy" => {
                    st.mic = vec!["Firefox".into()];
                    st.camera = vec!["Zoom".into()];
                    "privacy"
                }
                _ => {
                    st.caffeine.on = true;
                    st.caffeine.until = Some(std::time::Instant::now() + std::time::Duration::from_secs(80 * 60 - 5));
                    "caffeine"
                }
            };
            let lines = crate::tips::text(st, key).unwrap_or_default();
            let size = crate::tips::measure(&mut res.fonts, &lines);
            st.tip = Some(crate::tips::Tip { key, lines, out: String::new(), at: (0, 0), since: std::time::Instant::now(), shown: true });
            size
        }
        "menu" => {
            let w = Widget::new(900, "graph");
            st.menu = Some(crate::menu::MenuState::new("", 0, 0, &crate::tf!("виджет: {}", "widget: {}", "widget: {}", crate::i18n::tr("график")), crate::widgets::widget_menu(&w)));
            crate::menu::size(st.menu.as_ref().unwrap(), &mut res.fonts)
        }
        "widget" => {
            st.set.widgets.retain(|w| w.id != 900);
            // погода и скрипт (#6): размер и «нет данных» — суффиксом (weather-s, script-none)
            let (k, var) = arg.split_once('-').unwrap_or((arg, ""));
            mock_weather(st, var != "none");
            if k == "bt" {
                mock_bt(st);
            }
            if k == "battery" {
                st.sys.bat = Some(crate::sys::Bat { pct: 64, charging: false, plugged: false, mins: Some(205), watts: Some(11.8), health: Some(84) });
            }
            if matches!(k, "vitals" | "sky") {
                st.sys.cpu = 0.34;
                st.sys.mem = 0.68;
                st.sys.temp = 82.0;
                st.sys.disk = 0.41;
            }
            let mut w = Widget { on: true, ..Widget::new(900, k) };
            if matches!(var, "s" | "m" | "l" | "sf" | "mf" | "lf" | "f") {
                if let Some(z) = var.get(..1).filter(|z| matches!(*z, "s" | "m" | "l")) {
                    w.size = z.into();
                }
                if var.ends_with('f') {
                    w.frame = true;
                }
            }
            // рифовый вид (#14): подложка с линией воды и пузырьками
            if var == "reef" || var == "reefbare" || var == "tide" {
                st.set.widget_look = if var == "tide" { "tide" } else { "reef" }.into();
                // reefbare: без подложки пузырьки остаются
                w.frame = var != "reefbare";
                w.size = if k == "clock" { "m".into() } else { "s".into() };
                w.date = true;
                if k == "graph" {
                    w.style = "wave".into();
                }
            }
            // дизайны часов (clockdesign.rs): clock-washi, clock-washi-s, clock-editorial-l …
            if k == "clock" {
                let (dv, zv) = var.split_once('-').unwrap_or((var, ""));
                if matches!(dv, "washi" | "editorial" | "koku") {
                    w.design = dv.into();
                    // у «двойного часа» подложки нет, как на образце; clock-koku-framed — с подложкой
                    if dv == "koku" {
                        w.frame = zv == "framed";
                        // высокая карточка, как при добавлении из галереи; -wide — широкая низкая, -sq — квадрат
                        (w.cw, w.ch) = match zv { "wide" => (360, 120), "sq" => (200, 200), _ => (168, 250) };
                    }
                    w.size = if matches!(zv, "s" | "l") { zv.into() } else { "m".into() };
                    w.date = true;
                    w.seconds = true;
                }
            }
            // музыка: ничего не играет (раньше этого состояния в эталонах не было)
            if k == "media" && var == "idle" {
                st.media.title.clear();
                st.media.artist.clear();
            }
            if k == "year" {
                crate::yearbar::set_mock(Some((2026, 12, 9)));
                if var.contains("washi") {
                    w.design = "washi".into();
                }
                if var.ends_with("-s") {
                    w.size = "s".into();
                } else if var.ends_with("-l") {
                    w.size = "l".into();
                }
            }
            if k == "note" {
                let text = if var.contains("empty") { "" } else if var.contains("long") { "Buy milk and bread\n\nCall the bank about the card before Friday, then send the signed forms to the office and ask about the room for the second week of January.\nBook the dentist\nWater the plants\nWrite the report summary and send it\nBack up the photos" } else { "Buy milk and bread\nCall the bank before Friday\nBook the dentist" };
                crate::note::set_mock(Some(text.to_string()));
                if var.contains("sticky") {
                    w.design = "sticky".into();
                }
                if var.ends_with("-s") {
                    w.size = "s".into();
                } else if var.ends_with("-l") {
                    w.size = "l".into();
                }
            }
            if var == "serif" {
                w.font = "Liberation Serif".into();
            }
            if var == "custom" {
                // свой размер карточки: широкий и низкий
                (w.cw, w.ch) = (320, 96);
            }
            // custom-ШИРИНАxВЫСОТА: любой прямоугольник (проверка, как виджеты подстраиваются под ручки размера)
            if let Some(dim) = var.strip_prefix("custom-") {
                if let Some((a, b)) = dim.split_once('x') {
                    if let (Ok(a), Ok(b)) = (a.parse::<i32>(), b.parse::<i32>()) {
                        (w.cw, w.ch) = (a, b);
                    }
                }
            }
            if k == "countdown" {
                // сегодня 2026-12-09; события: Новый год (23 дня), 14 марта, 4 июля; -today — событие сегодня; -empty — без своих дат
                let d = |y, m, dd| crate::widgets::days_from_civil(y, m, dd);
                let today = d(2026, 12, 9);
                let mut ev = vec![
                    crate::countdown::Event { day: d(2027, 1, 1), label: "2027-01-01".into() },
                    crate::countdown::Event { day: d(2027, 3, 14), label: "Pi day".into() },
                    crate::countdown::Event { day: d(2027, 7, 4), label: "Trip".into() },
                ];
                if var.contains("today") {
                    ev.insert(0, crate::countdown::Event { day: today, label: "Release".into() });
                }
                if var.contains("empty") {
                    ev.clear();
                }
                crate::countdown::set_mock(Some((today, 2026, ev)));
                if var.contains("washi") {
                    w.design = "washi".into();
                }
                if var.ends_with("-s") {
                    w.size = "s".into();
                } else if var.ends_with("-l") {
                    w.size = "l".into();
                }
            }
            if k == "moon" {
                // возраст задан: 9.2 — растущая, full — полная, wane — убывающая
                crate::moon::set_mock_age(Some(if var.contains("full") { 14.77 } else if var.contains("wane") { 21.0 } else { 9.2 }));
                if var.contains("washi") {
                    w.design = "washi".into();
                }
                if var.ends_with("-s") {
                    w.size = "s".into();
                } else if var.ends_with("-l") {
                    w.size = "l".into();
                }
            }
            if k == "quote" {
                // день фиксирован: 0 — самая короткая цитата, 9 — самая длинная (-long)
                crate::quotes::set_mock_day(Some(if var.contains("long") { 9 } else { 0 }));
                let var = var.replace("long-", "").replace("-long", "").replace("long", "");
                let var = var.as_str();
                let (dv, zv) = var.split_once('-').unwrap_or((var, ""));
                if matches!(dv, "washi" | "editorial") {
                    w.design = dv.into();
                }
                if matches!(zv, "s" | "l") {
                    w.size = zv.into();
                } else if matches!(dv, "s" | "l") {
                    w.size = dv.into();
                }
            }
            if k == "cal" && var.starts_with("washi") {
                w.design = "washi".into();
                w.size = match var { "washi-s" => "s", "washi-l" => "l", _ => "m" }.into();
            }
            if k == "script" {
                w.source = if var == "none" { String::new() } else { "btc".into() };
                st.plugins.shown.insert("x:btc".into(), crate::plugins::Plug { text: "BTC 68 420 $\n+2.4 % today\nhigh 69 010 $".into(), icon: "chart".into(), color: "ok".into(), click: String::new() });
            }
            let s = crate::widgets::size_of(&w);
            st.set.widgets.push(w);
            s
        }
        "notif" if arg != "shot" => {
            st.set.island = arg.starts_with("island");
            if st.notifs.history.is_empty() {
                st.notifs.history.push(mock_note());
                st.notifs.popups.push(1);
            }
            // много длинных кнопок: переносятся в несколько строк и не выходят за карточку
            if arg == "actions" {
                st.notifs.history.clear();
                st.notifs.popups.clear();
                let mut n = mock_note();
                n.app = "Mail".into();
                n.summary = "Invitation: quarterly planning".into();
                n.body = "Thursday 14:00, room 4".into();
                n.actions = vec![("a".into(), "accept invitation".into()), ("b".into(), "decline invitation".into()), ("c".into(), "propose another time".into()), ("d".into(), "open the calendar".into()), ("e".into(), "an extremely long label that is wider than the whole card for sure".into())];
                st.notifs.history.push(n);
                st.notifs.popups.push(1);
            }
            // ход дела: «value» в подсказке — полоса и число на карточке
            if arg == "progress" {
                st.notifs.history.clear();
                st.notifs.popups.clear();
                let mut n = mock_note();
                n.app = "Files".into();
                n.summary = "Copying 128 files".into();
                n.body = "to /run/media/usb".into();
                n.progress = Some(64);
                st.notifs.history.push(n);
                st.notifs.popups.push(1);
            }
            // остров: рядом короткая, длинная с кнопками и картинкой — как ведут себя разные размеры
            if arg == "island-mix" {
                let mut short = mock_note();
                short.id = 2;
                short.app = "yarro".into();
                short.summary = "Plugged in".into();
                short.body = String::new();
                short.count = 3;
                let mut big = mock_note();
                big.id = 3;
                big.app = "mail".into();
                big.summary = "Weekly report is ready for review".into();
                big.body = "The numbers for the last seven days are in the shared folder, please look at them before the meeting on Thursday.".into();
                big.actions = vec![("open".into(), "open".into()), ("later".into(), "later".into())];
                let img = image::RgbaImage::from_fn(160, 90, |x, y| image::Rgba([(x * 255 / 160) as u8, 90, (y * 255 / 90) as u8, 255]));
                big.image = Some(std::rc::Rc::new(crate::icons::fit_in(img, crate::notif::IMG_W, crate::notif::IMG_H)));
                st.notifs.history.extend([short, big]);
                st.notifs.popups.extend([2, 3]);
            }
            crate::notif::size(st, &mut res.fonts)
        }
        "notif" => {
            // превью скриншота: широкая, высокая и крошечная области
            st.notifs.history.clear();
            st.notifs.popups.clear();
            for (i, (w, h)) in [(1600u32, 300u32), (300, 1000), (40, 30)].into_iter().enumerate() {
                let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x * 255 / w) as u8, 40, (y * 255 / h) as u8, 255]));
                let mut n = mock_note();
                n.id = i as u32 + 1;
                n.app = "yarro-screenshot".into();
                n.summary = "скриншот сохранён и скопирован".into();
                n.body = "~/Pictures/Screenshots/shot-1200.png".into();
                n.actions = vec![("default".into(), "открыть".into()), ("folder".into(), "в папке".into())];
                n.image = Some(std::rc::Rc::new(crate::icons::fit_in(img, crate::notif::IMG_W, crate::notif::IMG_H)));
                st.notifs.history.push(n);
                st.notifs.popups.push(i as u32 + 1);
            }
            crate::notif::size(st, &mut res.fonts)
        }
        "grid" => {
            // расстановка виджетов: сетка, горит вертикаль креста, панель сверху
            st.editing = true;
            st.snap_cross = (true, false);
            (1280, 720)
        }
        "osd" => {
            let kind_arg = arg;
            st.osd = Some((match kind_arg { "curtain" => "curtain", "bright" => "bright", "layout" => "layout", _ => "volume" }, Instant::now()));
            st.bright = Some(0.65);
            if arg == "curtain" {
                st.curtain = Some(Default::default());
            }
            (308, 64)
        }
        "curtain" if arg == "badge" => (crate::curtain::badge_w(&mut res.fonts), 34),
        "curtain" => {
            // то, что увидят зрители: кадр — обои, в стиле шторки (как с настоящим экраном)
            let mut c = crate::curtain::Curtain::default();
            if let Some(i) = crate::wall::prepare(&crate::wall::Job::new(&st.set, &st.t, 1280, 720, crate::wall::source(st))).0 {
                c.imgs.insert("shot".into(), std::rc::Rc::new(crate::curtain::cover_of(&i, &st.set.curtain_style, st.set.curtain_cell / 2).unwrap_or(i)));
            }
            st.curtain = Some(c);
            (1280, 720)
        }
        "lock" => {
            st.locked = true;
            (1280, 720)
        }
        // значки программ во всех видах и размерах: как есть, пиксельные, в тонах палитры
        "icons" => (16 + 96 + ICON_APPS.len() as i32 * 56, 16 + 9 * 56),
        // every component in every state (gallery.rs)
        "gallery" => (crate::gallery::W, crate::gallery::H),
        "dock" => {
            st.set.dock_pins = vec!["org.kde.dolphin".into(), "kitty".into(), "firefox".into(), "steam".into()];
            if arg == "badges" {
                // числа и прогресс от программ, увеличенный рост значка
                st.set.dock_badges = true;
                st.set.dock_zoom = 16;
                let e = |count: i64, progress: Option<f64>| crate::launcher_entry::Entry { count, count_visible: count > 0, progress: progress.unwrap_or(0.0), progress_visible: progress.is_some(), urgent: false };
                st.launcher_entries.insert("kitty".into(), e(5, None));
                st.launcher_entries.insert("firefox".into(), e(142, Some(0.6)));
                st.launcher_entries.insert("steam".into(), e(0, Some(0.25)));
            }
            crate::dock::size(st)
        }
        _ => (300, 200),
    };
    let mut buf = vec![0u32; (w * h) as usize];
    {
        let mut ui = Ui {
            cv: Canvas::new(&mut buf, w, h),
            f: &mut res.fonts,
            ic: &mut res.icons,
            t: st.t,
            zones: vec![],
            ptr: None,
            down: false,
            anim: false,
            blink: true,
            tr: crate::i18n::tr,
        };
        // подложка — «рабочий стол»: стекло панелей видно, но снимок непрозрачный
        if !CLEAR.load(std::sync::atomic::Ordering::Relaxed) {
            ui.cv.clear(if st.t.light { C::hex(0xc4bdb8) } else { C::hex(0x2a2626) });
        }
        let st = &*st;
        // как в render.rs: интерфейс зеркалится в языках с письмом справа налево
        ui.cv.mirror = yarro_px::i18n::rtl() && !matches!(kind, "widget" | "wall" | "curtain" | "curtain-badge");
        match kind {
            "bar" => {
                // боковой — столбец уже обоев: под ним просто стол, без кандзи обоев
                if !crate::bar::vert(&st.set) {
                    crate::wall::draw(&mut ui, st, w, h);
                }
                yarro_px::gfx::text_layer();
                if crate::bar::vert(&st.set) {
                    let (m, side, th) = crate::bar::geo(&st.set, h);
                    ui.cv.ox = if st.set.bar_pos == "right" { w - m - th } else { m };
                    ui.cv.oy = side;
                    crate::bar::draw(&mut ui, st, "", th, h - 2 * side);
                } else {
                    let (top, side, sh) = crate::bar::geo(&st.set, w);
                    ui.cv.ox = side;
                    ui.cv.oy = top;
                    crate::bar::draw(&mut ui, st, "", w - 2 * side, sh);
                }
                ui.cv.ox = 0;
                ui.cv.oy = 0;
            }
            "settings" | "welcome" => crate::settings::draw(&mut ui, st, w, h),
            "launcher" | "clipboard" => crate::launcher::draw(&mut ui, st, w, h),
            "reply" => crate::reply::draw(&mut ui, st, w, h),
            "power" | "power-armed" => crate::power::draw(&mut ui, st, w, h),
            "displays" => crate::displaymode::draw(&mut ui, st, w, h),
            "walls" | "walls-accent" | "walls-1080" => {
                // показ на своих обоях: сначала слой обоев (передняя карта), потом колода поверх
                if std::env::var_os("XCY_SHOT_WALLDIR").is_some() {
                    crate::wall::draw(&mut ui, st, w, h);
                }
                crate::walls::draw(&mut ui, st, w, h)
            }
            "wall-transition" => crate::wall::draw(&mut ui, st, w, h),
            "cheat" => crate::cheat::draw(&mut ui, st, w, h),
            "gallery-window" => crate::gallery::window(&mut ui, st, w, h),
            "popup" => crate::popups::draw(&mut ui, st, w, h),
            "tip" => crate::tips::draw(&mut ui, st, w, h),
            "menu" => crate::menu::draw(&mut ui, st, w, h),
            "widget" => {
                // как в живом окне: сверху запас под всплытие, карточка ниже
                ui.cv.oy = crate::widgets::RISE;
                crate::widgets::draw(&mut ui, st, 900, w, h - crate::widgets::RISE)
            }
            "grid" => {
                crate::wall::draw(&mut ui, st, w, h);
                yarro_px::gfx::text_layer();
                crate::widgets::draw_grid(&mut ui, st, w, h);
                ui.cv.ox = (w - crate::widgets::EDITBAR_W) / 2;
                ui.cv.oy = 40;
                crate::widgets::draw_editbar(&mut ui, st, crate::widgets::EDITBAR_W, 52);
                ui.cv.ox = 0;
                ui.cv.oy = 0;
            }
            "notif" => crate::notif::draw(&mut ui, st, w, h),
            "osd" => crate::notif::draw_osd(&mut ui, st, w, h),
            "lock" => crate::lock::draw(&mut ui, st, w, h, true),
            "curtain" if arg == "badge" => crate::curtain::draw_badge(&mut ui, w, h),
            "curtain" => crate::curtain::draw(&mut ui, st, "shot", w, h),
            "dock" => crate::dock::draw(&mut ui, st, w, h),
            "icons" => icons_grid(&mut ui, st),
            "gallery" => crate::gallery::draw(&mut ui, st, arg, w, h),
            _ => {}
        }
    }
    save_png(&buf, w, h, path);
}

const ICON_APPS: &[&str] = &["librewolf", "firefox", "kitty", "org.telegram.desktop", "steam", "discord", "chromium", "spotify", "obs", "code", "gimp", "vlc", "xcy-files", "xcy-view", "xcy-play", "no-such-app"];

/// сетка `shot icons`: ряды — вид (как есть / пиксельные / в тонах палитры) × размер (48, 40, 24)
fn icons_grid(ui: &mut Ui, st: &State) {
    let t = ui.t;
    let mut y = 16;
    for (style, pixel, tint) in [("smooth", false, false), ("pixel", true, false), ("tint", true, true)] {
        let mut ic = crate::icons::Icons::new(&st.set.icon_theme);
        ic.set_style(t.icon_ramp(), pixel, tint);
        for size in [48, 40, 24] {
            ui.cv.text(ui.f, crate::font::PX, 16, y + 20, &format!("{style} {size}"), t.text_dim);
            for (i, a) in ICON_APPS.iter().enumerate() {
                if let Some(img) = ic.app(a, size) {
                    ui.cv.image(&img, 112 + i as i32 * 56 + (48 - size) / 2, y + (48 - size) / 2, 1.0);
                }
            }
            y += 56;
        }
    }
}


fn save_png(buf: &[u32], w: i32, h: i32, path: &Path) {
    let mut rgba = Vec::with_capacity(buf.len() * 4);
    for &p in buf {
        // холст — premultiplied ARGB; в PNG альфа прямая
        let a = p >> 24;
        let un = |c: u32| if a == 0 { 0 } else { (c * 255 / a).min(255) as u8 };
        if CLEAR.load(std::sync::atomic::Ordering::Relaxed) {
            rgba.extend_from_slice(&[un((p >> 16) & 255), un((p >> 8) & 255), un(p & 255), a as u8]);
        } else {
            rgba.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8, 255]);
        }
    }
    if let Err(e) = image::save_buffer(path, &rgba, w as u32, h as u32, image::ColorType::Rgba8) {
        eprintln!("shot: {}: {e}", path.display());
    }
}

fn mock_niri() -> Niri {
    let mut n = Niri::default();
    for i in 1..=3u64 {
        n.ws.push(Ws { id: i, idx: i as u32, output: String::new(), active: i == 1, focused: i == 1, ..Default::default() });
    }
    for (id, app, title) in [(1u64, "kitty", "~/projects/yarro"), (2, "firefox", "niri wiki — Firefox")] {
        n.wins.push(Win { id, app_id: app.into(), title: title.into(), ws: Some(1), focused: id == 1, ..Default::default() });
    }
    n.kb_names = vec!["English (US)".into()];
    n
}

/// сети образца; ask — сеть попросила пароль (поле под ней, подсказка)
fn mock_net(st: &mut State, ask: bool) {
    use crate::net::WifiNet;
    let net = |ssid: &str, signal: u8, sec: &str, active: bool, known: bool| WifiNet { ssid: ssid.into(), signal, secure: !sec.is_empty(), active, known, sec: sec.into(), uuid: if known { "u".into() } else { String::new() }, mgmt: if known { "wpa-psk".into() } else { String::new() } };
    st.net = crate::net::NetState { loaded: true, wifi_present: true, wifi_on: true, active: vec![("home".into(), "wi-fi".into(), "wlan0".into())], ..Default::default() };
    st.net.nets = vec![net("home", 82, "WPA2", !ask, true), net("cafe-guest", 64, "", false, false), net("neighbour 5G", 41, "WPA2 WPA3", false, false), net("office", 27, "WPA2 802.1X", false, false)];
    if ask {
        st.net.active.clear();
        st.net.msg = "нужен пароль".into();
        st.wifi_target = "home".into();
        st.wifi_pass.text = "secret".into();
        st.wifi_pass.cur = 6;
        st.field_focus = Some("wifi");
    }
}

/// три программы в трее: значки — клетки в тонах темы, одна зовёт (NeedsAttention)
fn mock_tray(st: &mut State) {
    let t = st.t;
    for (i, (name, status)) in [("Telegram", "Active"), ("Steam", "NeedsAttention"), ("nm-applet", "Active")].into_iter().enumerate() {
        let c = [t.red, t.ok, t.text_dim][i];
        let px = (0..256).map(|k| { let (x, y) = (k % 16, k / 16); if (2..14).contains(&x) && (2..14).contains(&y) && (x + y + i) % 5 != 0 { c.0 | 0xff000000 } else { 0 } }).collect();
        let pixmap = Some(crate::gfx::Img { w: 16, h: 16, px });
        crate::dbus::apply(&mut st.tray, crate::dbus::TrayEv::Upsert { service: format!(":1.{i}"), bus: format!(":1.{i}"), path: "/StatusNotifierItem".into(), id: name.to_lowercase(), title: name.into(), status: status.into(), icon: String::new(), file: None, pixmap, menu: String::new(), is_menu: false });
    }
}

fn mock_bt(st: &mut State) {
    use crate::net::BtDev;
    let dev = |n: &str, icon: &str, c: bool, p: bool, b: Option<u8>| BtDev { path: format!("/org/bluez/hci0/{n}"), name: n.into(), icon: icon.into(), connected: c, paired: p, trusted: p, battery: b };
    st.bt = crate::net::BtState { present: true, powered: true, adapter: "/org/bluez/hci0".into(), devices: vec![dev("headphones", "audio-headset", true, true, Some(80)), dev("keyboard", "input-keyboard", true, true, Some(12)), dev("mouse", "input-mouse", false, true, None), dev("speaker", "audio-card", false, false, None)], msg: crate::net::bt_reason("AuthenticationFailed").unwrap_or_default().into(), busy: "/org/bluez/hci0/speaker".into(), ..Default::default() };
}

/// датчики образца, а не этой машины: снимки одинаковы везде и не выдают железо
fn mock_sys(s: &mut crate::sys::Sys) {
    let wave = |i: usize, k: f32, b: f32| (b + 0.18 * ((i as f32 * k).sin() + 0.5 * (i as f32 * k * 2.7).cos())).clamp(0.02, 0.98);
    // sample() above read the real machine: its one reading must not stay in the graphs
    for h in [&mut s.h_cpu, &mut s.h_mem, &mut s.h_temp, &mut s.h_gpu, &mut s.h_rx, &mut s.h_tx] {
        h.v.clear();
    }
    for i in 0..120 {
        s.h_cpu.push(wave(i, 0.21, 0.32));
        s.h_mem.push(wave(i, 0.05, 0.41));
        s.h_temp.push(wave(i, 0.08, 0.48) * 100.0);
        s.h_gpu.push(wave(i, 0.13, 0.41) * 100.0);
        s.h_rx.push(wave(i, 0.37, 0.3) * 2.0e6);
        s.h_tx.push(wave(i, 0.29, 0.15) * 4.0e5);
    }
    (s.cpu, s.mem, s.mem_used, s.mem_total, s.swap, s.temp, s.gpu_temp, s.disk) = (0.32, 0.41, 6.6, 16.0, 0.0, 48.0, 41.0, 0.37);
    s.iface = "wlan0".into();
    // the pictures must not depend on the machine they are made on: Wi-Fi, online and the rest are fixed here
    s.wifi = true;
    s.online = true;
    s.at = None; // the graphs scroll by the time since the last reading: pictures need a fixed phase
    s.bat = Some(crate::sys::Bat { pct: 73, charging: true, plugged: false, mins: Some(48), watts: Some(38.0), health: Some(84) });
    s.ip = "192.0.2.10".into();
    (s.rx, s.tx) = (6.1e5, 1.2e5);
}

fn mock_apps() -> Vec<crate::icons::App> {
    [("kitty", "kitty", "Terminal emulator", "kitty"), ("firefox", "Firefox", "Web browser", "firefox"), ("org.kde.dolphin", "Dolphin", "File manager", "system-file-manager"), ("steam", "Steam", "Game library", "steam")]
        .into_iter()
        .map(|(id, name, generic, icon)| crate::icons::App {
            id: id.into(),
            name: name.into(),
            generic: generic.into(),
            comment: String::new(),
            keywords: String::new(),
            icon: icon.into(),
            exec: id.into(),
            terminal: false,
            wm_class: id.into(),
            ..Default::default()
        })
        .collect()
}

fn mock_note() -> crate::notif::Note {
    crate::notif::Note {
        id: 1,
        app: "Steam".into(),
        icon: String::new(),
        summary: "Download complete".into(),
        body: "Cyberpunk 2077 is ready to play".into(),
        actions: vec![],
        critical: false,
        image: None,
        // уже показано целиком (не в начале появления)
        born: Instant::now() - std::time::Duration::from_secs(2),
        time: "12:00".into(),
        life: 7.0,
        left: 7.0,
        count: 1,
        progress: None,
    }
}

/// текст песни для снимков всплывашки музыки: метки вокруг позиции макета (83 с)
const MOCK_LYRICS: &str = "[01:02.00]grey morning on the glass
[01:08.00]the street below is quiet
[01:14.00]i count the drops in eights and fours
[01:20.00]and every one lands on a whole pixel, never between two of them
[01:24.00]
[01:27.00]the kettle hums along — it’s “café” time
[01:33.00]a single line of amber
[01:39.00]stays lit across the dark
[01:45.00]rain, rain, pixel rain
[01:51.00]fall in squares again";

/// погода для снимков: Берлин, дождь, пять дней; city = false — город не задан
fn mock_weather(st: &mut State, city: bool) {
    st.set.weather_city = if city { "Berlin".into() } else { String::new() };
    let at = crate::clock::unix_now() - 300;
    let day = |date: &str, code: i32, hi: f32, lo: f32| crate::weather::Day { date: date.into(), code, hi, lo };
    st.weather = crate::weather::Weather {
        key: crate::weather::key(&st.set),
        place: "Berlin".into(),
        temp: 7.4,
        feels: 4.1,
        hum: 81.0,
        wind: 14.0,
        code: 61,
        day: true,
        days: vec![day("2026-11-06", 61, 9.0, 4.0), day("2026-11-07", 3, 8.0, 3.0), day("2026-11-08", 2, 11.0, 2.0), day("2026-11-09", 0, 12.0, -1.0), day("2026-11-10", 73, 2.0, -3.0)],
        at,
        ..Default::default()
    };
}


/// образец индикатора приватности: браузер пишет микрофон, OBS держит камеру и показывает экран,
/// вторая трансляция (окно) на паузе
fn mock_privacy(st: &mut State) {
    use crate::niri::Cast;
    st.mic = vec!["Firefox".into()];
    st.camera = vec!["obs".into()];
    st.audio.ready = true;
    st.niri.cast_only = true;
    st.niri.wins.push(Win { id: 77, app_id: "kitty".into(), title: "~/src/yarro".into(), ws: Some(1), ..Default::default() });
    st.niri.casts = vec![
        Cast { stream: 1, session: 1, pipewire: true, active: true, output: "DP-2".into(), pw_node: Some(90), who: "OBS Studio".into(), ..Default::default() },
        Cast { stream: 2, session: 2, pipewire: true, active: false, window: Some(77), ..Default::default() },
    ];
}
