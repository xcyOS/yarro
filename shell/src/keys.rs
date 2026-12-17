// Клавиши: все сочетания niri и шелла. Шелл — их хозяин: таблица по умолчанию здесь,
// переопределения — в настройках (`binds`: id → "Mod+X", "" — выключено) и свои команды
// (`customBinds`), итог пишется в ~/.config/yarro/niri/binds.kdl. Руками поверх — свой config.kdl niri:
// он подключён позже, его сочетания перекрывают наши. Под syndr те же сочетания уходят в его settings.toml
// (`syndr msg settings apply keybindings.<combo>=…`): действия niri — их подобия на холсте (syndr_action),
// без подобия (столы, колонки) сочетание остаётся за syndr.
//
// i18n: inline pairs — у каждого бинда русское и английское название рядом.
//
// Вкладка «клавиши»: щелчок по сочетанию — запись (niri на это время отдаёт все клавиши
// шеллу через keyboard-shortcuts-inhibit), Backspace — снять, Esc — отмена.

use crate::app::{App, SKind, State};
use crate::font::PX;
use crate::gfx::{BoxStyle, R};
use crate::ui::{Act, Cur, Tone, Ui};
use serde::{Deserialize, Serialize};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym, Modifiers};
use std::path::Path;

pub struct Bind {
    pub id: &'static str,
    pub cat: &'static str,
    pub key: &'static str,
    /// флаги niri перед действием: repeat=false, allow-when-locked=true…
    pub opts: &'static str,
    pub act: &'static str,
    pub ru: &'static str,
    pub en: &'static str,
    /// показывать в подсказке niri (Mod+Shift+/)
    pub overlay: bool,
}

const fn b(id: &'static str, cat: &'static str, key: &'static str, opts: &'static str, act: &'static str, ru: &'static str, en: &'static str, overlay: bool) -> Bind {
    Bind { id, cat, key, opts, act, ru, en, overlay }
}

const NR: &str = "repeat=false";
const LK: &str = "allow-when-locked=true";

pub const CATS: &[(&str, &str, &str)] = &[
    ("shell", "оболочка", "shell"),
    ("windows", "окна", "windows"),
    ("focus", "фокус", "focus"),
    ("move", "перемещение", "moving"),
    ("ws", "столы", "workspaces"),
    ("dock", "док", "dock"),
    ("shots", "скриншоты", "screenshots"),
    ("media", "система", "media, system"),
    ("custom", "свои", "custom"),
    ("layout", "раскладка", "layout"),
];

/// сочетания переключения раскладки (опции xkb); Super+Space занят меню программ
pub const SWITCHES: &[(&str, &str)] = &[
    ("grp:alt_shift_toggle", "Alt+Shift"),
    ("grp:ctrl_shift_toggle", "Ctrl+Shift"),
    ("grp:caps_toggle", "Caps Lock"),
    ("grp:alt_space_toggle", "Alt+Space"),
    ("", "нет"),
];

/// раскладка и вариант из настроек клавиатуры самой системы (то, что ставят localectl, установщик
/// дистрибутива или GNOME): «us,ara» и «,». Формат /etc/vconsole.conf (XKBLAYOUT=us,ara) или
/// /etc/X11/xorg.conf.d/00-keyboard.conf (Option "XkbLayout" "us,ara"), или keyboard.conf xcyOS, которую пишет установщик
/// (XKB_DEFAULT_LAYOUT=us,ru)
pub fn parse_xkb(text: &str) -> Option<(String, String)> {
    let grab = |keys: [&str; 3]| -> Option<String> {
        text.lines().find_map(|l| {
            let l = l.trim();
            if let Some(v) = [keys[0], keys[2]].iter().find_map(|k| l.strip_prefix(k).and_then(|r| r.strip_prefix('='))) {
                return Some(v.trim().trim_matches('"').trim_matches('\'').to_string());
            }
            let mut q = l.split('"').filter(|p| !p.trim().is_empty());
            (q.next()?.trim() == "Option" && q.next()? == keys[1]).then(|| q.next().unwrap_or("").to_string())
        })
    };
    let clean = |s: String, extra: &str| s.chars().filter(|c| c.is_ascii_alphanumeric() || extra.contains(*c)).collect::<String>();
    let layout = clean(grab(["XKBLAYOUT", "XkbLayout", "XKB_DEFAULT_LAYOUT"])?, "_-(),");
    let variant = clean(grab(["XKBVARIANT", "XkbVariant", "XKB_DEFAULT_VARIANT"]).unwrap_or_default(), "_-,");
    (!layout.trim_matches(',').is_empty()).then_some((layout, variant))
}

fn system_xkb() -> Option<(String, String)> {
    if std::env::var_os("YARRO_FROZEN_NOW").is_some() {
        return None; // pictures do not depend on the keyboard layout of the machine
    }
    // xcyOS: the installer's pick (keyboard.conf), which xcyos-session also hands every desktop as XKB_DEFAULT_*
    if let Ok(l) = std::env::var("XKB_DEFAULT_LAYOUT") {
        if let Some(x) = parse_xkb(&format!("XKB_DEFAULT_LAYOUT={l}\nXKB_DEFAULT_VARIANT={}\n", std::env::var("XKB_DEFAULT_VARIANT").unwrap_or_default())) {
            return Some(x);
        }
    }
    let home = yarro_px::paths::home().join(".config/xcyos/keyboard.conf");
    [home.as_path(), Path::new("/etc/xcyos/keyboard.conf"), Path::new("/etc/vconsole.conf"), Path::new("/etc/X11/xorg.conf.d/00-keyboard.conf")].iter().find_map(|p| parse_xkb(&std::fs::read_to_string(p).ok()?))
}

/// раскладки по языкам системы: LANG и все LC_* (из окружения и /etc/locale.conf). Английский —
/// us (en_GB — gb), любой другой язык добавляет свою; нелатинские идут после us, чтобы сочетания
/// и пароли набирались. Американец получит «us», русский — «us,ru», немец — «de»
pub fn auto_layout() -> String {
    // клавиатура, которую настроила система: arabic-ноутбук с «us,ara» получит обе раскладки, а не
    // одну «us» по английскому LANG
    if let Some((layout, _)) = system_xkb() {
        return layout;
    }
    let mut locs: Vec<String> = ["LC_ALL", "LANG", "LC_MESSAGES", "LC_TIME", "LC_ADDRESS", "LC_NAME", "LC_TELEPHONE", "LC_MONETARY", "LC_PAPER", "LC_MEASUREMENT", "LC_NUMERIC"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .collect();
    if let Ok(t) = std::fs::read_to_string("/etc/locale.conf") {
        locs.extend(t.lines().filter_map(|l| l.split_once('=')).map(|(_, v)| v.trim().trim_matches('"').to_string()));
    }
    let mut out: Vec<&str> = vec![];
    for l in &locs {
        let base = l.split(['.', '@']).next().unwrap_or("");
        let (lang, cc) = base.split_once('_').unwrap_or((base, ""));
        let lay = match (lang, cc) {
            ("" | "C" | "POSIX", _) => continue,
            ("en", "GB") => "gb",
            ("en", _) | ("nl", _) | ("zh", _) | ("vi", _) | ("id", _) | ("ms", _) => "us",
            ("de", "CH") | ("fr", "CH") => "ch",
            ("fr", "CA") => "ca",
            ("fr", "BE") => "be",
            ("pt", "BR") => "br",
            ("es", "ES") | ("es", "") => "es",
            ("es", _) => "latam",
            ("uk", _) => "ua",
            ("be", _) => "by",
            ("kk", _) => "kz",
            ("sr", _) => "rs",
            ("el", _) => "gr",
            ("he", _) => "il",
            ("ar", _) => "ara",
            ("fa", _) => "ir",
            ("hi", _) => "in",
            ("ka", _) => "ge",
            ("hy", _) => "am",
            ("cs", _) => "cz",
            ("sl", _) => "si",
            ("sv", _) => "se",
            ("da", _) => "dk",
            ("nb" | "nn" | "no", _) => "no",
            ("et", _) => "ee",
            ("ja", _) => "jp",
            ("ko", _) => "kr",
            ("ru" | "de" | "fr" | "it" | "pt" | "pl" | "sk" | "hr" | "hu" | "ro" | "fi" | "lv" | "lt" | "tr" | "bg" | "th", _) => lang,
            _ => continue,
        };
        if !out.contains(&lay) {
            out.push(lay);
        }
    }
    const NON_LATIN: &[&str] = &["ru", "ua", "by", "kz", "bg", "rs", "gr", "il", "ara", "ir", "in", "th", "ge", "am", "jp", "kr"];
    if out.iter().any(|l| NON_LATIN.contains(l)) && !out.iter().any(|l| !NON_LATIN.contains(l)) {
        out.insert(0, "us");
    }
    // латинская раскладка — первой (по ней набираются пароли и сочетания)
    out.sort_by_key(|l| NON_LATIN.contains(l));
    if out.is_empty() {
        "us".into()
    } else {
        out.join(",")
    }
}

/// варианты раскладок («,» — у всех основной): свои раскладки — без вариантов, системные — как в системе
pub fn variants(set: &crate::config::Settings) -> String {
    if !layouts_own(set).is_empty() {
        return String::new();
    }
    let v = system_xkb().map(|(_, v)| v).unwrap_or_default();
    if v.trim_matches(',').is_empty() {
        String::new()
    } else {
        v
    }
}

fn layouts_own(set: &crate::config::Settings) -> String {
    let own: String = set.kb_layout.chars().filter(|c| c.is_ascii_alphanumeric() || "_-(),".contains(*c)).collect();
    own.split(',').filter(|s| !s.is_empty()).collect::<Vec<_>>().join(",")
}

/// раскладки, которые уйдут в niri: своё значение (только буквы, цифры, _ - ( ) и запятые) или авто
pub fn layouts(set: &crate::config::Settings) -> String {
    let own: String = set.kb_layout.chars().filter(|c| c.is_ascii_alphanumeric() || "_-(),".contains(*c)).collect();
    let own = own.split(',').filter(|s| !s.is_empty()).collect::<Vec<_>>().join(",");
    if own.is_empty() {
        auto_layout()
    } else {
        own
    }
}

#[rustfmt::skip]
pub const BINDS: &[Bind] = &[
    b("dock-1", "dock", "Mod+Alt+1", NR, r#"spawn "yarrod" "msg" "dock 1";"#, "программа 1 из дока: открыть или показать", "Dock app 1: open or show", false),
    b("dock-2", "dock", "Mod+Alt+2", NR, r#"spawn "yarrod" "msg" "dock 2";"#, "программа 2 из дока: открыть или показать", "Dock app 2: open or show", false),
    b("dock-3", "dock", "Mod+Alt+3", NR, r#"spawn "yarrod" "msg" "dock 3";"#, "программа 3 из дока: открыть или показать", "Dock app 3: open or show", false),
    b("dock-4", "dock", "Mod+Alt+4", NR, r#"spawn "yarrod" "msg" "dock 4";"#, "программа 4 из дока: открыть или показать", "Dock app 4: open or show", false),
    b("dock-5", "dock", "Mod+Alt+5", NR, r#"spawn "yarrod" "msg" "dock 5";"#, "программа 5 из дока: открыть или показать", "Dock app 5: open or show", false),
    b("dock-6", "dock", "Mod+Alt+6", NR, r#"spawn "yarrod" "msg" "dock 6";"#, "программа 6 из дока: открыть или показать", "Dock app 6: open or show", false),
    b("dock-7", "dock", "Mod+Alt+7", NR, r#"spawn "yarrod" "msg" "dock 7";"#, "программа 7 из дока: открыть или показать", "Dock app 7: open or show", false),
    b("dock-8", "dock", "Mod+Alt+8", NR, r#"spawn "yarrod" "msg" "dock 8";"#, "программа 8 из дока: открыть или показать", "Dock app 8: open or show", false),
    b("dock-9", "dock", "Mod+Alt+9", NR, r#"spawn "yarrod" "msg" "dock 9";"#, "программа 9 из дока: открыть или показать", "Dock app 9: open or show", false),
    b("terminal", "shell", "Mod+T", "", r#"spawn "kitty";"#, "терминал", "Terminal", true),
    b("launcher", "shell", "Mod+Space", NR, r#"spawn "yarrod" "msg" "launcher";"#, "меню программ", "App launcher", true),
    b("launcher-2", "shell", "Mod+D", NR, r#"spawn "yarrod" "msg" "launcher";"#, "меню программ (второе)", "App launcher (second)", false),
    // без xcy-files — файловый менеджер по умолчанию (kdl подменяет действие)
    b("files", "shell", "Mod+E", "", r#"spawn "xcy-files";"#, "файлы", "Files", true),
    b("clipboard", "shell", "Mod+V", NR, r#"spawn "yarrod" "msg" "clipboard";"#, "буфер обмена", "Clipboard", true),
    b("settings", "shell", "Mod+S", NR, r#"spawn "yarrod" "msg" "settings";"#, "настройки шелла", "Shell settings", true),
    // без клавиши по умолчанию: назначается в настройках → клавиши, ничьё сочетание не занимает
    b("walls", "shell", "", NR, r#"spawn "yarrod" "msg" "walls";"#, "выбор обоев", "Wallpaper picker", true),
    b("lock", "shell", "Mod+Escape", "repeat=false allow-when-locked=false", r#"spawn "yarrod" "msg" "lock";"#, "заблокировать", "Lock screen", true),
    b("power", "shell", "Mod+Shift+E", NR, r#"spawn "yarrod" "msg" "power";"#, "меню питания", "Power menu", true),
    b("power-2", "shell", "Ctrl+Alt+Delete", NR, r#"spawn "yarrod" "msg" "power";"#, "меню питания (второе)", "Power menu (second)", false),
    b("notif-dismiss", "shell", "Mod+Backspace", NR, r#"spawn "yarrod" "msg" "notif" "dismiss";"#, "убрать уведомление", "Dismiss notification", true),
    b("notif-open", "shell", "Mod+Alt+N", NR, r#"spawn "yarrod" "msg" "notif" "open";"#, "открыть уведомление", "Open notification", true),
    b("notif-clear", "shell", "Mod+Shift+Backspace", NR, r#"spawn "yarrod" "msg" "notif" "clear";"#, "очистить уведомления", "Clear notifications", true),
    b("undo", "shell", "Mod+Z", NR, r#"spawn "yarrod" "msg" "undo";"#, "отменить изменение стола", "Undo desktop change", true),
    b("displays", "shell", "Mod+P", NR, r#"spawn "yarrod" "msg" "displays";"#, "режимы экранов", "Display modes", true),
    b("bar", "shell", "Mod+B", NR, r#"spawn "yarrod" "msg" "bar";"#, "спрятать бар", "Toggle bar", true),
    b("stacking", "shell", "Mod+Shift+Space", NR, r#"spawn "yarrod" "msg" "stacking";"#, "режим: стол / лента", "Mode: desk / tiling", true),
    b("minimize", "shell", "Mod+N", NR, r#"spawn "yarrod" "msg" "minimize";"#, "свернуть окно", "Minimize window", true),
    b("restore", "shell", "Mod+Shift+N", NR, r#"spawn "yarrod" "msg" "restore";"#, "вернуть свёрнутое", "Restore last minimized", true),
    b("overview", "shell", "Mod+Tab", NR, "toggle-overview;", "обзор столов", "Overview", true),
    b("cheat", "shell", "Mod+F1", NR, r#"spawn "yarrod" "msg" "cheat";"#, "шпаргалка по клавишам", "Key cheat sheet", true),
    b("hotkeys", "shell", "Mod+Shift+Slash", "", "show-hotkey-overlay;", "подсказка клавиш", "Show hotkeys", false),

    b("close", "windows", "Mod+Q", NR, "close-window;", "закрыть окно", "Close window", true),
    b("close-2", "windows", "Alt+F4", NR, "close-window;", "закрыть окно (второе)", "Close window (second)", false),
    b("maximize", "windows", "Mod+F", "", "maximize-column;", "развернуть колонку", "Maximize column", true),
    b("fullscreen", "windows", "Mod+Shift+F", "", "fullscreen-window;", "на весь экран", "Fullscreen", true),
    b("windowed-fs", "windows", "Mod+Ctrl+F", "", "toggle-windowed-fullscreen;", "полноэкранное в окне", "Windowed fullscreen", false),
    b("float", "windows", "Mod+G", "", "toggle-window-floating;", "плавающее / в ленте", "Toggle floating", true),
    b("float-focus", "windows", "Mod+Shift+T", "", "switch-focus-between-floating-and-tiling;", "фокус: плавающие / лента", "Focus floating / tiling", false),
    b("tabbed", "windows", "Mod+W", "", "toggle-column-tabbed-display;", "колонка вкладками", "Tabbed column", false),
    b("center", "windows", "Mod+C", "", "center-column;", "колонку в центр", "Center column", false),
    b("width-preset", "windows", "Mod+R", "", "switch-preset-column-width;", "ширина: следующая", "Next column width", false),
    b("height-preset", "windows", "Mod+Shift+R", "", "switch-preset-window-height;", "высота: следующая", "Next window height", false),
    b("height-reset", "windows", "Mod+Ctrl+R", "", "reset-window-height;", "высота: сбросить", "Reset window height", false),
    b("width-less", "windows", "Mod+Minus", "", r#"set-column-width "-10%";"#, "уже на 10%", "Narrower by 10%", false),
    b("width-more", "windows", "Mod+Equal", "", r#"set-column-width "+10%";"#, "шире на 10%", "Wider by 10%", false),
    b("height-less", "windows", "Mod+Shift+Minus", "", r#"set-window-height "-10%";"#, "ниже на 10%", "Shorter by 10%", false),
    b("height-more", "windows", "Mod+Shift+Equal", "", r#"set-window-height "+10%";"#, "выше на 10%", "Taller by 10%", false),
    b("consume-left", "windows", "Mod+BracketLeft", "", "consume-or-expel-window-left;", "в колонку слева / из неё", "Into / out of the left column", false),
    b("consume-right", "windows", "Mod+BracketRight", "", "consume-or-expel-window-right;", "в колонку справа / из неё", "Into / out of the right column", false),
    b("consume", "windows", "Mod+Comma", "", "consume-window-into-column;", "забрать окно в колонку", "Consume window into column", false),
    b("expel", "windows", "Mod+Period", "", "expel-window-from-column;", "вынуть окно из колонки", "Expel window from column", false),

    b("focus-left", "focus", "Mod+Left", "", "focus-column-left;", "колонка слева", "Column on the left", false),
    b("focus-right", "focus", "Mod+Right", "", "focus-column-right;", "колонка справа", "Column on the right", false),
    b("focus-up", "focus", "Mod+Up", "", "focus-window-or-workspace-up;", "окно / стол выше", "Window / workspace above", false),
    b("focus-down", "focus", "Mod+Down", "", "focus-window-or-workspace-down;", "окно / стол ниже", "Window / workspace below", false),
    b("focus-left-2", "focus", "Mod+H", "", "focus-column-left;", "колонка слева (vim)", "Column on the left (vim)", false),
    b("focus-right-2", "focus", "Mod+L", "", "focus-column-right;", "колонка справа (vim)", "Column on the right (vim)", false),
    b("focus-up-2", "focus", "Mod+K", "", "focus-window-or-workspace-up;", "окно / стол выше (vim)", "Window / workspace above (vim)", false),
    b("focus-down-2", "focus", "Mod+J", "", "focus-window-or-workspace-down;", "окно / стол ниже (vim)", "Window / workspace below (vim)", false),
    b("focus-first", "focus", "Mod+Home", "", "focus-column-first;", "первая колонка", "First column", false),
    b("focus-last", "focus", "Mod+End", "", "focus-column-last;", "последняя колонка", "Last column", false),
    b("wheel-right", "focus", "Mod+Shift+WheelScrollDown", "", "focus-column-right;", "колёсико: колонка справа", "Wheel: column on the right", false),
    b("wheel-left", "focus", "Mod+Shift+WheelScrollUp", "", "focus-column-left;", "колёсико: колонка слева", "Wheel: column on the left", false),

    b("move-left", "move", "Mod+Ctrl+Left", "", "move-column-left;", "колонку влево", "Move column left", false),
    b("move-right", "move", "Mod+Ctrl+Right", "", "move-column-right;", "колонку вправо", "Move column right", false),
    b("move-up", "move", "Mod+Ctrl+Up", "", "move-window-up-or-to-workspace-up;", "окно выше / на стол выше", "Window up / to workspace above", false),
    b("move-down", "move", "Mod+Ctrl+Down", "", "move-window-down-or-to-workspace-down;", "окно ниже / на стол ниже", "Window down / to workspace below", false),
    b("move-left-2", "move", "Mod+Ctrl+H", "", "move-column-left;", "колонку влево (vim)", "Move column left (vim)", false),
    b("move-right-2", "move", "Mod+Ctrl+L", "", "move-column-right;", "колонку вправо (vim)", "Move column right (vim)", false),
    b("move-up-2", "move", "Mod+Ctrl+K", "", "move-window-up-or-to-workspace-up;", "окно выше (vim)", "Window up (vim)", false),
    b("move-down-2", "move", "Mod+Ctrl+J", "", "move-window-down-or-to-workspace-down;", "окно ниже (vim)", "Window down (vim)", false),

    b("ws-1", "ws", "Mod+1", "", "focus-workspace 1;", "стол 1", "Workspace 1", false),
    b("ws-2", "ws", "Mod+2", "", "focus-workspace 2;", "стол 2", "Workspace 2", false),
    b("ws-3", "ws", "Mod+3", "", "focus-workspace 3;", "стол 3", "Workspace 3", false),
    b("ws-4", "ws", "Mod+4", "", "focus-workspace 4;", "стол 4", "Workspace 4", false),
    b("ws-5", "ws", "Mod+5", "", "focus-workspace 5;", "стол 5", "Workspace 5", false),
    b("ws-6", "ws", "Mod+6", "", "focus-workspace 6;", "стол 6", "Workspace 6", false),
    b("ws-7", "ws", "Mod+7", "", "focus-workspace 7;", "стол 7", "Workspace 7", false),
    b("ws-8", "ws", "Mod+8", "", "focus-workspace 8;", "стол 8", "Workspace 8", false),
    b("ws-9", "ws", "Mod+9", "", "focus-workspace 9;", "стол 9", "Workspace 9", false),
    b("to-ws-1", "ws", "Mod+Shift+1", "", "move-column-to-workspace 1;", "колонку на стол 1", "Column to workspace 1", false),
    b("to-ws-2", "ws", "Mod+Shift+2", "", "move-column-to-workspace 2;", "колонку на стол 2", "Column to workspace 2", false),
    b("to-ws-3", "ws", "Mod+Shift+3", "", "move-column-to-workspace 3;", "колонку на стол 3", "Column to workspace 3", false),
    b("to-ws-4", "ws", "Mod+Shift+4", "", "move-column-to-workspace 4;", "колонку на стол 4", "Column to workspace 4", false),
    b("to-ws-5", "ws", "Mod+Shift+5", "", "move-column-to-workspace 5;", "колонку на стол 5", "Column to workspace 5", false),
    b("to-ws-6", "ws", "Mod+Shift+6", "", "move-column-to-workspace 6;", "колонку на стол 6", "Column to workspace 6", false),
    b("to-ws-7", "ws", "Mod+Shift+7", "", "move-column-to-workspace 7;", "колонку на стол 7", "Column to workspace 7", false),
    b("to-ws-8", "ws", "Mod+Shift+8", "", "move-column-to-workspace 8;", "колонку на стол 8", "Column to workspace 8", false),
    b("to-ws-9", "ws", "Mod+Shift+9", "", "move-column-to-workspace 9;", "колонку на стол 9", "Column to workspace 9", false),
    b("ws-up", "ws", "Mod+Page_Up", "", "focus-workspace-up;", "стол выше", "Workspace above", false),
    b("ws-down", "ws", "Mod+Page_Down", "", "focus-workspace-down;", "стол ниже", "Workspace below", false),
    b("to-ws-up", "ws", "Mod+Shift+Page_Up", "", "move-column-to-workspace-up;", "колонку на стол выше", "Column to workspace above", false),
    b("to-ws-down", "ws", "Mod+Shift+Page_Down", "", "move-column-to-workspace-down;", "колонку на стол ниже", "Column to workspace below", false),
    b("wheel-ws-down", "ws", "Mod+WheelScrollDown", "cooldown-ms=150", "focus-workspace-down;", "колёсико: стол ниже", "Wheel: workspace below", false),
    b("wheel-ws-up", "ws", "Mod+WheelScrollUp", "cooldown-ms=150", "focus-workspace-up;", "колёсико: стол выше", "Wheel: workspace above", false),

    b("curtain", "shots", "Mod+Shift+H", NR, r#"spawn "yarrod" "msg" "curtain";"#, "скрыть экран в трансляции", "Hide the screen from streams", true),
    b("shot", "shots", "Print", NR, r#"spawn "yarrod" "msg" "screenshot";"#, "скриншот", "Screenshot", true),
    b("shot-2", "shots", "Mod+Shift+S", NR, r#"spawn "yarrod" "msg" "screenshot";"#, "скриншот (второе)", "Screenshot (second)", false),
    b("shot-screen", "shots", "Ctrl+Print", NR, r#"spawn "yarrod" "msg" "screenshot" "screen";"#, "скриншот монитора", "Screenshot: monitor", true),
    b("colorpick", "shots", "Mod+Slash", NR, r#"spawn "yarrod" "msg" "screenshot" "pick";"#, "пипетка: цвет с экрана", "Colour picker: take a colour from the screen", true),
    b("shot-record", "shots", "Shift+Print", NR, r#"spawn "yarrod" "msg" "screenshot" "record";"#, "запись экрана (повторно — стоп)", "Record the screen (again to stop)", true),
    b("replay-save", "shots", "Mod+Alt+R", NR, r#"spawn "yarro-game" "record" "save";"#, "мгновенный повтор: сохранить последние секунды", "Instant replay: save the last seconds", true),
    b("replay-toggle", "shots", "Mod+Alt+Shift+R", NR, r#"spawn "yarro-game" "record" "toggle";"#, "мгновенный повтор: включить / выключить", "Instant replay: start / stop", true),
    b("shot-window", "shots", "Alt+Print", NR, r#"spawn "yarrod" "msg" "screenshot" "window";"#, "скриншот окна", "Screenshot: window", true),

    b("vol-up", "media", "XF86AudioRaiseVolume", LK, r#"spawn-sh "wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+";"#, "громче", "Volume up", false),
    b("vol-down", "media", "XF86AudioLowerVolume", LK, r#"spawn-sh "wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-";"#, "тише", "Volume down", false),
    b("mute", "media", "XF86AudioMute", LK, r#"spawn-sh "wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle";"#, "без звука", "Mute", false),
    b("mic-mute", "media", "XF86AudioMicMute", LK, r#"spawn-sh "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle";"#, "микрофон выкл / вкл", "Mute microphone", false),
    b("play", "media", "XF86AudioPlay", LK, r#"spawn-sh "yarrod msg media play-pause || playerctl play-pause";"#, "пауза / играть", "Play / pause", false),
    b("next", "media", "XF86AudioNext", LK, r#"spawn-sh "yarrod msg media next || playerctl next";"#, "следующий трек", "Next track", false),
    b("prev", "media", "XF86AudioPrev", LK, r#"spawn-sh "yarrod msg media previous || playerctl previous";"#, "предыдущий трек", "Previous track", false),
    b("bright-up", "media", "XF86MonBrightnessUp", LK, r#"spawn "brightnessctl" "set" "5%+";"#, "ярче", "Brightness up", false),
    b("bright-down", "media", "XF86MonBrightnessDown", LK, r#"spawn "brightnessctl" "set" "5%-";"#, "темнее", "Brightness down", false),
    b("monitors-off", "media", "Mod+Shift+P", "", "power-off-monitors;", "погасить мониторы", "Power off monitors", false),
    b("inhibit", "media", "Mod+Ctrl+Escape", "allow-inhibiting=false", "toggle-keyboard-shortcuts-inhibit;", "отдать все клавиши окну", "Pass all keys to the window", false),
    b("quit", "media", "Mod+Shift+Ctrl+Q", "", "quit;", "выйти из niri", "Quit niri", false),
];

/// своя команда на сочетание: spawn-sh
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Custom {
    pub key: String,
    pub cmd: String,
}

/// состояние вкладки: категория, прокрутка, запись сочетания, поле новой команды
#[derive(Default)]
pub struct KeysUi {
    pub cat: &'static str,
    pub scroll: i32,
    /// что сейчас записываем: id бинда, "custom:N" или "new" (новая своя команда)
    pub capture: Option<String>,
    /// снятое из-за конфликта — показать, с чего
    pub note: String,
    pub new_key: String,
    pub cmd: crate::ui::Field,
    /// поле раскладок (раздел «раскладка»)
    pub lay: crate::ui::Field,
    /// поиск по сочетаниям: по названию, самому сочетанию и номеру; пока в нём есть текст — список по всем разделам
    pub q: crate::ui::Field,
}

/// строка подходит под запрос: каждое слово есть в названии (на языке интерфейса и по-английски), в сочетании или в номере
pub fn key_matches(b: &Bind, key: &str, q: &str) -> bool {
    let hay = crate::searchfold::fold(&format!("{} {} {} {}", crate::i18n::tr(b.ru), b.en, key, b.id));
    q.split_whitespace().all(|w| hay.contains(&crate::searchfold::fold(w)))
}

pub fn title_of(b: &Bind) -> &'static str {
    crate::i18n::select(b.ru, b.en)
}

/// текущее сочетание бинда: переопределение или по умолчанию
pub fn key_of(set: &crate::config::Settings, b: &Bind) -> String {
    set.binds.get(b.id).cloned().unwrap_or_else(|| b.key.to_string())
}

/// сочетание годится в KDL как есть: только буквы, цифры, «+» и «_» (Mod+Shift+Return,
/// XF86AudioRaiseVolume). Из файла настроек или чужого импорта может прийти что угодно — с
/// кавычками и скобками строка дописала бы в binds свои команды
pub fn key_ok(k: &str) -> bool {
    !k.is_empty() && k.len() <= 64 && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '_') && !k.starts_with('+') && !k.ends_with('+')
}

/// строка KDL: кавычки и обратная косая экранируются, переводы строк — \n (в строке KDL 2 их
/// быть не может: команда со строкой из правленого руками JSON сломала бы весь конфиг niri)
pub fn kdl_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            c if c.is_control() => {}
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// binds.kdl целиком
pub fn kdl(set: &crate::config::Settings) -> String {
    let mut l = vec![
        "// yarro: keybindings and keyboard layouts, written by the shell (settings → keys). Rewritten on every change:".to_string(),
        "// add your own in your niri config.kdl, after yarro's include line: its keys win.".to_string(),
        "binds {".to_string(),
    ];
    let mut used: Vec<String> = vec![];
    for b in BINDS {
        let key = key_of(set, b);
        if !key_ok(&key) || used.iter().any(|u| same_key(u, &key)) {
            continue;
        }
        used.push(key.clone());
        let mut line = format!("    {key}");
        if !b.opts.is_empty() {
            line += &format!(" {}", b.opts);
        }
        // на «столе» все окна плавают, а maximize-column их не трогает: там Mod+F разворачивает
        // само окно до краёв (niri ≥ 25.11; ниже 26.04 yarro не ставится)
        let desk_max = set.stacking && b.id == "maximize";
        if b.overlay {
            let title = if desk_max { crate::tf!("развернуть окно", "Maximize window", "Maximizar janela") } else { title_of(b).to_string() };
            line += &format!(" hotkey-overlay-title={}", kdl_str(&title));
        }
        // xcy-files не выбран при установке: домашняя папка в файловом менеджере по умолчанию
        let term = terminal_act(&crate::launcher::term());
        let act = match b.id {
            _ if desk_max => "maximize-window-to-edges;",
            "files" if !crate::proc::have("xcy-files") => r#"spawn-sh "xdg-open ~";"#,
            "terminal" => term.as_str(),
            _ => b.act,
        };
        line += &format!(" {{ {act} }}");
        l.push(line);
    }
    for c in &set.custom_binds {
        if !key_ok(&c.key) || c.cmd.trim().is_empty() || used.iter().any(|u| same_key(u, &c.key)) {
            continue;
        }
        used.push(c.key.clone());
        l.push(format!("    {} hotkey-overlay-title={} {{ spawn-sh {}; }}", c.key, kdl_str(c.cmd.trim()), kdl_str(c.cmd.trim())));
    }
    l.push("}".into());
    // раскладки (settings → keys → layout); input сливается с config.kdl, user.kdl — позже и главнее
    l.push(String::new());
    l.push("input {".into());
    l.push("    keyboard {".into());
    l.push("        xkb {".into());
    l.push(format!("            layout {}", kdl_str(&layouts(set))));
    let v = variants(set);
    if !v.is_empty() {
        l.push(format!("            variant {}", kdl_str(&v)));
    }
    if !set.kb_switch.is_empty() {
        l.push(format!("            options {}", kdl_str(&set.kb_switch)));
    }
    l.push("        }".into());
    l.push("    }".into());
    // фокус за мышью — только в ленте. На «столе» niri по наведению делает окно активным, но
    // не поднимает: клавиатура уходит окну, которое под другим, а заголовки (они по порядку
    // фокуса) лезли поверх переднего окна. На столе — как в DE: щелчок фокусирует и поднимает
    if !set.stacking {
        l.push("    focus-follows-mouse max-scroll-amount=\"0%\"".into());
    }
    l.push("}".into());
    l.join("\n") + "\n"
}

/// a niri key name as syndr's combo: modifiers in lower case, the key as XKB names it (syndr reads any case); wheel
/// «keys» are niri's own
pub fn syndr_combo(key: &str) -> Option<String> {
    if !key_ok(key) || key.contains("Wheel") {
        return None;
    }
    let parts: Vec<&str> = key.split('+').collect();
    let (k, mods) = parts.split_last()?;
    let mut out: Vec<String> = mods.iter().map(|m| m.to_lowercase()).map(|m| if m == "control" { "ctrl".into() } else { m }).collect();
    out.push(if k.chars().count() == 1 { k.to_lowercase() } else { k.to_string() });
    Some(out.join("+"))
}

/// a command for `sh -c` (syndr's spawn): arguments with anything but safe characters in single quotes
fn sh_quote(a: &str) -> String {
    if !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:@%+=,".contains(c)) {
        a.to_string()
    } else {
        format!("'{}'", a.replace('\'', "'\\''"))
    }
}

/// the shell's socket as syndr's `send` names it: under $XDG_RUNTIME_DIR, like crate::ipc::path
const SOCKET: &str = "yarrod.sock";

/// a syndr older than 0.22.1.11 has no `send`: the same command through `yarrod msg`
fn without_send(act: &str) -> String {
    match act.strip_prefix(&format!("send {SOCKET} ")) {
        Some(line) => format!("spawn yarrod msg {}", sh_quote(line)),
        None => act.to_string(),
    }
}

/// niri's action in a bind as syndr's: spawn stays spawn (spawn-sh is already a shell line), window actions take their
/// canvas counterparts; workspaces, columns and the rest have none
pub fn syndr_action(act: &str) -> Option<String> {
    let act = act.trim().trim_end_matches(';').trim();
    if let Some(line) = act.strip_prefix("spawn-sh ") {
        return Some(format!("spawn {}", serde_json::from_str::<String>(line.trim()).ok()?));
    }
    if let Some(args) = act.strip_prefix("spawn ") {
        let argv: Vec<String> = args.split('"').skip(1).step_by(2).map(String::from).collect();
        // a shell command goes straight to the shell's socket: no sh and no `yarrod msg` process per press
        let words: Vec<&str> = argv.iter().map(String::as_str).collect();
        if let ["yarrod", "msg", line @ ..] = words.as_slice() {
            if !line.is_empty() {
                return Some(format!("send {SOCKET} {}", line.join(" ")));
            }
        }
        return (!argv.is_empty()).then(|| format!("spawn {}", argv.iter().map(|a| sh_quote(a)).collect::<Vec<_>>().join(" ")));
    }
    let same = match act {
        "close-window" => "close-window",
        "fullscreen-window" | "toggle-windowed-fullscreen" => "toggle-fullscreen",
        "maximize-column" | "maximize-window-to-edges" => "fit-window",
        "center-column" | "center-window" => "center-window",
        "power-off-monitors" => "power-off-monitors",
        "quit" => "quit",
        "focus-column-left" => "focus-nearest left",
        "focus-column-right" => "focus-nearest right",
        "focus-window-or-workspace-up" => "focus-nearest up",
        "focus-window-or-workspace-down" => "focus-nearest down",
        "move-column-left" => "move-to-snap left",
        "move-column-right" => "move-to-snap right",
        "move-window-up-or-to-workspace-up" => "move-to-snap up",
        "move-window-down-or-to-workspace-down" => "move-to-snap down",
        _ => return None,
    };
    Some(same.to_string())
}

/// the terminal key's action: the terminal this system has (kitty first). A fixed `spawn "kitty"` did nothing on the
/// first real xcyOS install, which ships foot
pub fn terminal_act(term: &str) -> String {
    format!("spawn {};", kdl_str(term))
}

/// the shell's bindings as syndr keybindings: the same table, keys and custom commands as for niri
pub fn syndr_binds(set: &crate::config::Settings) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut push = |combo: Option<String>, act: Option<String>| {
        if let (Some(c), Some(a)) = (combo, act) {
            if !out.iter().any(|(k, _)| k.eq_ignore_ascii_case(&c)) {
                out.push((c, a));
            }
        }
    };
    let term = terminal_act(&crate::launcher::term());
    for b in BINDS {
        let act = match b.id {
            "files" if !crate::proc::have("xcy-files") => r#"spawn-sh "xdg-open ~";"#,
            "terminal" => term.as_str(),
            _ => b.act,
        };
        push(syndr_combo(&key_of(set, b)), syndr_action(act));
    }
    for c in &set.custom_binds {
        let cmd = c.cmd.trim();
        push(syndr_combo(&c.key), (!cmd.is_empty()).then(|| format!("spawn {cmd}")));
    }
    out
}

/// what to send so syndr holds `now` where the shell last wrote `before`: changed and new keys set, dropped keys reset
/// (pure; keys are settings keys, `keybindings.<combo>` and `input.keyboard.*`)
pub fn syndr_changes(before: &[(String, String)], now: &[(String, String)]) -> Vec<(String, Option<serde_json::Value>)> {
    let mut ch: Vec<(String, Option<serde_json::Value>)> = before.iter().filter(|(k, _)| !now.iter().any(|(n, _)| n == k)).map(|(k, _)| (k.clone(), None)).collect();
    ch.extend(now.iter().filter(|kv| !before.contains(kv)).map(|(k, v)| (k.clone(), Some(serde_json::Value::String(v.clone())))));
    ch
}

/// every setting the shell keeps in syndr: its keybindings, and the keyboard layouts when they are the person's own
/// (otherwise syndr keeps what the system set up)
pub fn syndr_settings(set: &crate::config::Settings) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = syndr_binds(set).into_iter().map(|(c, a)| (format!("keybindings.{c}"), a)).collect();
    if !layouts_own(set).is_empty() {
        v.push(("input.keyboard.layout".into(), layouts(set)));
        v.push(("input.keyboard.variant".into(), variants(set)));
    }
    if !set.kb_switch.is_empty() {
        v.push(("input.keyboard.options".into(), set.kb_switch.clone()));
    }
    v
}

/// under syndr: hand it the shell's keys through its settings layer, only what changed since the last time (the record
/// sits in the shell's state folder, so a key the person moves in syndr's own file is not fought over every start)
fn write_syndr(set: &crate::config::Settings) {
    let rec = crate::config::state_dir().join("syndr-settings.json");
    let before: Vec<(String, String)> = std::fs::read_to_string(&rec).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let now = syndr_settings(set);
    let ch = syndr_changes(&before, &now);
    if ch.is_empty() {
        return;
    }
    let applied = crate::syndr::apply(&ch).map(|_| now.clone()).or_else(|e| {
        let old: Vec<(String, String)> = now.iter().map(|(k, a)| (k.clone(), without_send(a))).collect();
        if old == now {
            return Err(e);
        }
        crate::syndr::apply(&syndr_changes(&before, &old)).map(|_| old)
    });
    match applied {
        Ok(held) => {
            let _ = crate::config::write_atomic(&rec, &serde_json::to_string(&held).unwrap_or_default());
        }
        Err(e) => eprintln!("yarrod: syndr did not take the keys: {e}"),
    }
}

pub fn write(set: &crate::config::Settings) {
    if crate::syndr::active() {
        write_syndr(set);
        return;
    }
    let path = crate::dirs::niri_dir().join("binds.kdl");
    let text = kdl(set);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        let _ = crate::config::write_atomic(&path, &text);
    }
}

// ── запись сочетания ────────────────────────────────────────────────────────

/// имя клавиши для niri: по положению (evdev) для букв, цифр и знаков — так сочетание
/// одинаково в русской и английской раскладке; остальное — по keysym.
/// raw_code в SCTK — уже код evdev (xkb-код — это он + 8)
pub fn key_name(e: &KeyEvent) -> Option<String> {
    let code = e.raw_code;
    const ROW: [(u32, &str); 47] = [
        (2, "1"), (3, "2"), (4, "3"), (5, "4"), (6, "5"), (7, "6"), (8, "7"), (9, "8"), (10, "9"), (11, "0"),
        (12, "Minus"), (13, "Equal"), (16, "Q"), (17, "W"), (18, "E"), (19, "R"), (20, "T"), (21, "Y"), (22, "U"),
        (23, "I"), (24, "O"), (25, "P"), (26, "BracketLeft"), (27, "BracketRight"), (30, "A"), (31, "S"), (32, "D"),
        (33, "F"), (34, "G"), (35, "H"), (36, "J"), (37, "K"), (38, "L"), (39, "Semicolon"), (40, "Apostrophe"),
        (41, "Grave"), (43, "Backslash"), (44, "Z"), (45, "X"), (46, "C"), (47, "V"), (48, "B"), (49, "N"), (50, "M"),
        (51, "Comma"), (52, "Period"), (53, "Slash"),
    ];
    if let Some((_, n)) = ROW.iter().find(|(c, _)| *c == code) {
        return Some(n.to_string());
    }
    // Shift+Tab xkb отдаёт как ISO_Left_Tab, а niri ждёт Tab с модификатором Shift
    if e.keysym == Keysym::ISO_Left_Tab {
        return Some("Tab".into());
    }
    let n = e.keysym.name()?;
    let n = n.strip_prefix("XK_").map(String::from).or_else(|| n.strip_prefix("XF86XK_").map(|x| format!("XF86{x}")))?;
    Some(n)
}

/// буква клавиши для сочетаний шелла (Ctrl+A/C/V/U/P в полях, буквы меню питания): в латинской
/// раскладке — та, что подписана на клавише (AZERTY, Dvorak, Colemak), в другой (русская) — по
/// положению, как у QWERTY
pub fn latin_letter(e: &KeyEvent) -> Option<char> {
    let k = e.keysym.raw();
    if (0x41..=0x5a).contains(&k) || (0x61..=0x7a).contains(&k) {
        return Some((k as u8 as char).to_ascii_uppercase());
    }
    key_name(e).filter(|n| n.len() == 1).and_then(|n| n.chars().next()).filter(char::is_ascii_uppercase)
}

fn is_modifier(k: Keysym) -> bool {
    matches!(
        k,
        Keysym::Shift_L | Keysym::Shift_R | Keysym::Control_L | Keysym::Control_R | Keysym::Alt_L | Keysym::Alt_R | Keysym::Super_L | Keysym::Super_R | Keysym::Meta_L | Keysym::Meta_R | Keysym::ISO_Level3_Shift | Keysym::Caps_Lock | Keysym::Num_Lock
    )
}

/// одно сочетание в разных записях («Mod+Shift+Ctrl+Q» и «Super+Control+Shift+q») — одно и то же:
/// niri не различает порядок модификаторов и регистр, а два одинаковых бинда в конфиге — ошибка
pub fn same_key(a: &str, b: &str) -> bool {
    !a.is_empty() && canon(a) == canon(b)
}

fn canon(k: &str) -> (u8, String) {
    let parts: Vec<&str> = k.split('+').collect();
    let (key, mods) = parts.split_last().unwrap_or((&"", &[]));
    let mut m = 0u8;
    for x in mods {
        m |= match x.to_ascii_lowercase().as_str() {
            "mod" | "super" | "win" | "mod4" => 1,
            "ctrl" | "control" => 2,
            "alt" | "mod1" => 4,
            "shift" => 8,
            "iso_level3_shift" | "mod5" => 16,
            _ => 0,
        };
    }
    (m, key.to_ascii_lowercase())
}

pub fn combo(m: &Modifiers, key: &str) -> String {
    let mut s = String::new();
    for (on, n) in [(m.logo, "Mod+"), (m.ctrl, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
        if on {
            s += n;
        }
    }
    s + key
}

// ── вкладка ─────────────────────────────────────────────────────────────────

const ROW_H: i32 = 30;

/// раздел «раскладка»: коды xkb и сочетание переключения
pub(crate) fn layout_rows(ui: &mut Ui, st: &State, list: R, mut ry: i32) -> i32 {
    let t = ui.t;
    let s = &st.set;
    let focused = st.field_focus == Some("kb_layout");
    let ph = if s.kb_layout.trim().is_empty() {
        crate::tf!("авто по языкам системы: {}", "automatic from the system languages: {}", "automático pelos idiomas do sistema: {}", auto_layout())
    } else {
        crate::tf!("свои: {}", "your own: {}", "personalizado: {}", layouts(s))
    };
    ui.text_in(PX, R::new(list.x, ry, list.w, 20), "раскладки — коды xkb через запятую, первая по умолчанию", t.text_dim);
    ry += 24;
    ui.field(R::new(list.x, ry, list.w - 130, 26), &st.keys.lay, &ph, focused, false, Act::SField("kb_layout"));
    ui.button(R::new(list.right() - 120, ry, 120, 26), "применить", "check", Tone::Plain, false, true, Act::SCycle("kb_apply"));
    ry += 36;
    let sw = SWITCHES.iter().find(|x| x.0 == s.kb_switch).map(|x| x.1).unwrap_or("свои");
    crate::settings::opt_btn(ui, R::new(list.x, ry, list.w, 26), "переключать раскладку", sw, Act::SCycle("kb_switch"));
    ry += 36;
    ui.wrap(PX, R::new(list.x, ry, list.w, 60), "us, gb, de, fr, es, it, pl, ru, ua… Пустое поле — авто. Свой блок input в конфиге niri главнее.", t.text_faint, 3);
    ry + 60
}

pub fn tab(ui: &mut Ui, st: &State, b: R) {
    let t = ui.t;
    let k = &st.keys;
    let cat = if k.cat.is_empty() { "shell" } else { k.cat };
    let b0 = b;
    // поиск сверху; пока в нём что-то есть — список по всем разделам
    ui.field(R::new(b.x, b.y, b.w, 26), &k.q, "поиск по сочетаниям", st.field_focus == Some("keys_q"), false, Act::SField("keys_q"));
    let b = R::new(b.x, b.y + 34, b.w, b.h - 34);
    let query = k.q.text.trim().to_string();
    // категории: две строки кнопок
    // в ряд столько кнопок, сколько позволяет самое длинное название на языке интерфейса (5, 4 или 3)
    let longest = CATS.iter().map(|(_, ru, en)| ui.f.width(PX, crate::i18n::select(ru, en))).max().unwrap_or(0);
    let per = (3..=5).rev().find(|p| (b.w - (p - 1) * 6) / p >= longest + 16).unwrap_or(3);
    let cw = (b.w - (per - 1) * 6) / per;
    for (i, (id, ru, en)) in CATS.iter().enumerate() {
        let r = R::new(b.x + (i as i32 % per) * (cw + 6), b.y + (i as i32 / per) * 32, cw, 26);
        let name = crate::i18n::select(ru, en);
        ui.button(r, name, "", Tone::Plain, cat == *id, true, Act::KeyCat(id));
    }
    let mut y = b.y + ((CATS.len() as i32 + per - 1) / per) * 32 + 8;
    let hint = if k.capture.is_some() {
        "нажми сочетание… Esc — отмена, Backspace — снять"
    } else if !k.note.is_empty() {
        k.note.as_str()
    } else {
        "щелчок по сочетанию — записать новое, стрелка справа — как было"
    };
    if cat != "layout" {
        ui.text_in(PX, R::new(b.x, y, b.w, 20), hint, if k.capture.is_some() { t.red } else { t.text_faint });
        y += 28;
    }
    let _ = b0;
    let list = R::new(b.x, y, b.w, b.bottom() - y);
    // колёсико над списком; строки — поверх (зоны рисуются позже)
    ui.zone(list, Act::KeyScroll, Cur::Default);
    let mut ry = list.y - k.scroll;
    if !query.is_empty() {
        let mut any = false;
        for bind in BINDS.iter().filter(|x| key_matches(x, &key_of(&st.set, x), &query)) {
            any = true;
            let r = R::new(list.x, ry, list.w, ROW_H - 4);
            ry += ROW_H;
            if r.y < list.y || r.bottom() > list.bottom() {
                continue;
            }
            let key = key_of(&st.set, bind);
            let changed = key != bind.key;
            row(ui, st, r, title_of(bind), &key, bind.id, changed);
        }
        if !any {
            yarro_px::states::empty_lines(ui, list, "ничего не нашлось", None);
        }
    } else if cat == "custom" {
        ry = custom_rows(ui, st, list, ry);
    } else if cat == "layout" {
        ry = layout_rows(ui, st, list, ry);
    } else {
        for bind in BINDS.iter().filter(|x| x.cat == cat) {
            let r = R::new(list.x, ry, list.w, ROW_H - 4);
            ry += ROW_H;
            if r.y < list.y || r.bottom() > list.bottom() {
                continue;
            }
            let key = key_of(&st.set, bind);
            let changed = key != bind.key;
            row(ui, st, r, title_of(bind), &key, bind.id, changed);
        }
    }
    let total = ry + k.scroll - list.y;
    if total > list.h {
        // полоса прокрутки
        let th = (list.h * list.h / total).max(16);
        let ty = list.y + (list.h - th) * k.scroll / (total - list.h).max(1);
        ui.cv.fill(R::new(list.right() - 2, ty, 2, th), t.border);
    }
}

fn key_chip(ui: &mut Ui, st: &State, r: R, key: &str, id: &str) {
    let t = ui.t;
    let rec = st.keys.capture.as_deref() == Some(id);
    let hov = ui.hover(r);
    let fill = if rec { t.red.alpha(0.25) } else if hov { t.surface_hi } else { t.surface };
    ui.cv.pxbox(r, &BoxStyle::new(fill, if rec || hov { t.red } else { t.border }).bevel(true));
    let s = if rec {
        "…".to_string()
    } else if key.is_empty() {
        crate::i18n::tr("нет").to_string()
    } else {
        key.to_string()
    };
    // сочетание — не перевод: рисуем как есть
    ui.cv.text_center(ui.f, PX, r, &s, if key.is_empty() && !rec { t.text_faint } else { t.text });
    ui.zone(r, Act::KeyRec(id.to_string()), Cur::Pointer);
}

fn row(ui: &mut Ui, st: &State, r: R, name: &str, key: &str, id: &str, changed: bool) {
    let t = ui.t;
    if ui.hover(r) {
        ui.cv.fill(r, t.surface.alpha(0.5));
    }
    let kw = 210;
    ui.text_in(PX, R::new(r.x + 6, r.y, r.w - kw - 40, r.h), name, if changed { t.text } else { t.text_dim });
    key_chip(ui, st, R::new(r.right() - kw - 34, r.y, kw, r.h), key, id);
    if changed {
        ui.ghost(R::new(r.right() - 28, r.y + 1, 24, r.h - 2), "reboot", Act::KeyReset(id.to_string()));
    }
}

fn custom_rows(ui: &mut Ui, st: &State, list: R, mut ry: i32) -> i32 {
    let t = ui.t;
    let inside = |r: R| r.y >= list.y && r.bottom() <= list.bottom();
    for (i, c) in st.set.custom_binds.iter().enumerate() {
        let r = R::new(list.x, ry, list.w, ROW_H - 4);
        ry += ROW_H;
        if !inside(r) {
            continue;
        }
        let kw = 210;
        // команда — текст пользователя, не перевод
        let cmd = ui.f.elide(PX, &c.cmd, r.w - kw - 50);
        ui.cv.text_in(ui.f, PX, R::new(r.x + 6, r.y, r.w - kw - 50, r.h), &cmd, t.text);
        key_chip(ui, st, R::new(r.right() - kw - 34, r.y, kw, r.h), &c.key, &format!("custom:{i}"));
        ui.ghost(R::new(r.right() - 28, r.y + 1, 24, r.h - 2), "close", Act::KeyDel(i));
    }
    ry += 8;
    let k = &st.keys;
    let fr = R::new(list.x, ry, list.w - 210 - 40, 26);
    if inside(fr) {
        let focused = st.field_focus == Some("key_cmd");
        ui.field(fr, &k.cmd, "команда, например: kitty -e btop", focused, false, Act::SField("key_cmd"));
        key_chip(ui, st, R::new(list.right() - 210 - 34, ry, 210, 26), &k.new_key, "new");
    }
    ry += 32;
    let br = R::new(list.x, ry, 160, 26);
    if inside(br) {
        ui.button(br, "добавить", "plus", Tone::Plain, false, !k.new_key.is_empty() && !k.cmd.text.trim().is_empty(), Act::KeyAdd);
    }
    ry + 32
}

impl App {
    pub fn keys_click(&mut self, a: &Act) -> bool {
        match a {
            Act::KeyCat(c) => {
                self.st.keys.cat = c;
                self.st.keys.scroll = 0;
                self.st.keys.note.clear();
                self.keys_capture(None);
            }
            Act::KeyRec(id) => {
                let same = self.st.keys.capture.as_deref() == Some(id.as_str());
                self.st.field_focus = None;
                self.keys_capture(if same { None } else { Some(id.clone()) });
            }
            Act::KeyReset(id) => {
                self.st.set.binds.remove(id.as_str());
                self.binds_changed();
            }
            Act::KeyDel(i) => {
                if *i < self.st.set.custom_binds.len() {
                    self.st.set.custom_binds.remove(*i);
                    self.binds_changed();
                }
            }
            Act::KeyAdd => {
                let cmd = self.st.keys.cmd.text.trim().to_string();
                let key = std::mem::take(&mut self.st.keys.new_key);
                if !cmd.is_empty() && !key.is_empty() {
                    self.free_key(&key, "");
                    self.st.set.custom_binds.push(Custom { key, cmd });
                    self.st.keys.cmd.clear();
                    self.st.field_focus = None;
                    self.binds_changed();
                }
            }
            Act::KeyScroll => {}
            _ => return false,
        }
        self.dirty(&SKind::Modal);
        true
    }

    pub fn keys_wheel(&mut self, d: i32) {
        self.st.keys.scroll = (self.st.keys.scroll + d * ROW_H).clamp(0, 2000);
        let cat = if self.st.keys.cat.is_empty() { "shell" } else { self.st.keys.cat };
        let n = if cat == "custom" { self.st.set.custom_binds.len() + 3 } else { BINDS.iter().filter(|b| b.cat == cat).count() };
        // видно строк: высота окна минус шапка, категории и подсказка
        let seen = (crate::settings::SIZE.1 - 64 - 100) / ROW_H;
        let max = (n as i32 - seen).max(0) * ROW_H;
        self.st.keys.scroll = self.st.keys.scroll.min(max);
        self.dirty(&SKind::Modal);
    }

    /// запись: niri отдаёт шеллу все клавиши, пока она идёт
    pub fn keys_capture(&mut self, id: Option<String>) {
        self.st.keys.capture = id;
        let on = self.st.keys.capture.is_some();
        self.inhibit_shortcuts(on);
    }

    /// клавиша во время записи; true — съедена
    pub fn keys_key(&mut self, e: &KeyEvent) -> bool {
        let Some(id) = self.st.keys.capture.clone() else { return false };
        if is_modifier(e.keysym) {
            return true;
        }
        let m = self.mods;
        let bare = !(m.ctrl || m.alt || m.logo || m.shift);
        let key = if bare && e.keysym == Keysym::Escape {
            None
        } else if bare && e.keysym == Keysym::BackSpace {
            Some(String::new())
        } else {
            key_name(e).map(|k| combo(&m, &k))
        };
        self.keys_capture(None);
        if let Some(key) = key {
            self.assign(&id, key);
        }
        self.dirty(&SKind::Modal);
        true
    }

    fn assign(&mut self, id: &str, key: String) {
        if id == "new" {
            self.st.keys.new_key = key;
            return;
        }
        if !key.is_empty() {
            self.free_key(&key, id);
        }
        if let Some(i) = id.strip_prefix("custom:").and_then(|n| n.parse::<usize>().ok()) {
            if let Some(c) = self.st.set.custom_binds.get_mut(i) {
                c.key = key;
            }
        } else if let Some(b) = BINDS.iter().find(|b| b.id == id) {
            if same_key(&key, b.key) {
                self.st.set.binds.remove(id);
            } else {
                self.st.set.binds.insert(id.to_string(), key);
            }
        }
        self.binds_changed();
    }

    /// сочетание занято другим — снять его там и сказать, откуда
    fn free_key(&mut self, key: &str, except: &str) {
        let mut freed = vec![];
        for b in BINDS {
            if b.id != except && same_key(&key_of(&self.st.set, b), key) {
                self.st.set.binds.insert(b.id.to_string(), String::new());
                freed.push(title_of(b).to_string());
            }
        }
        for (i, c) in self.st.set.custom_binds.iter_mut().enumerate() {
            if format!("custom:{i}") != except && same_key(&c.key, key) {
                c.key.clear();
                freed.push(c.cmd.clone());
            }
        }
        self.st.keys.note = if freed.is_empty() { String::new() } else { crate::tf!("{key} снято с: {}", "{key} taken from: {}", "{key} removido de: {}", freed.join(", ")) };
    }

    /// settings_changed перепишет binds.kdl
    pub fn binds_changed(&mut self) {
        self.settings_changed();
    }
}

#[cfg(test)]
mod tests {

    // under syndr the shell's keys become syndr keybindings: the launcher, the dock and the media keys must reach it
    #[test]
    fn niri_binds_become_syndr_keybindings() {
        use super::{syndr_action, syndr_changes, syndr_combo};
        assert_eq!(syndr_combo("Mod+Space").as_deref(), Some("mod+Space"));
        assert_eq!(syndr_combo("Mod+Shift+E").as_deref(), Some("mod+shift+e"));
        assert_eq!(syndr_combo("Ctrl+Alt+Delete").as_deref(), Some("ctrl+alt+Delete"));
        assert_eq!(syndr_combo("XF86AudioRaiseVolume").as_deref(), Some("XF86AudioRaiseVolume"));
        assert_eq!(syndr_combo("Mod+WheelScrollDown"), None);
        assert_eq!(syndr_combo("Mod+T { spawn \"sh\"; }"), None);
        assert_eq!(syndr_action(r#"spawn "yarrod" "msg" "launcher";"#).as_deref(), Some("send yarrod.sock launcher"));
        assert_eq!(syndr_action(r#"spawn "yarrod" "msg" "dock 1";"#).as_deref(), Some("send yarrod.sock dock 1"));
        assert_eq!(super::without_send("send yarrod.sock dock 1"), "spawn yarrod msg 'dock 1'");
        assert_eq!(super::without_send("close-window"), "close-window");
        assert_eq!(syndr_action(r#"spawn-sh "yarrod msg media next || playerctl next";"#).as_deref(), Some("spawn yarrod msg media next || playerctl next"), "a fallback chain stays a shell line");
        assert_eq!(syndr_action(r#"spawn-sh "wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-";"#).as_deref(), Some("spawn wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-"));
        assert_eq!(syndr_action("close-window;").as_deref(), Some("close-window"));
        assert_eq!(syndr_action("maximize-column;").as_deref(), Some("fit-window"));
        assert_eq!(syndr_action("focus-workspace 3;"), None);
        let set = crate::config::Settings::default();
        let binds = super::syndr_binds(&set);
        assert!(binds.contains(&("mod+Space".into(), "send yarrod.sock launcher".into())), "{binds:?}");
        assert!(binds.iter().all(|(_, a)| !a.contains("workspace")), "no niri-only action reaches syndr");
        let c: Vec<_> = binds.iter().map(|(k, _)| k.to_lowercase()).collect();
        assert!(c.iter().enumerate().all(|(i, k)| !c[..i].contains(k)), "one action per combo");
        let before = vec![("keybindings.mod+a".to_string(), "spawn a".to_string()), ("keybindings.mod+b".to_string(), "spawn b".to_string())];
        let now = vec![("keybindings.mod+b".to_string(), "spawn b".to_string()), ("keybindings.mod+c".to_string(), "spawn c".to_string())];
        assert_eq!(syndr_changes(&before, &now), vec![("keybindings.mod+a".to_string(), None), ("keybindings.mod+c".to_string(), Some(serde_json::json!("spawn c")))]);
        assert!(syndr_changes(&now, &now).is_empty(), "nothing changed: nothing sent, syndr does not reload");
    }
    /// раскладки системы: оба формата, с вариантами; мусор отбрасывается
    #[test]
    fn the_system_keyboard_is_read() {
        let vconsole = "KEYMAP=ara\nFONT=eurlatgr\nXKBLAYOUT=us,ara\nXKBVARIANT=,\n";
        assert_eq!(super::parse_xkb(vconsole), Some(("us,ara".to_string(), ",".to_string())));
        let xorg = "Section \"InputClass\"\n        Option \"XkbLayout\" \"us,ara\"\n        Option \"XkbVariant\" \",intl\"\nEndSection\n";
        assert_eq!(super::parse_xkb(xorg), Some(("us,ara".to_string(), ",intl".to_string())));
        assert_eq!(super::parse_xkb("KEYMAP=us\n"), None);
        // xcyOS's keyboard.conf (the installer's pick)
        assert_eq!(super::parse_xkb("XKB_DEFAULT_LAYOUT=us,bg\nXKB_DEFAULT_VARIANT=',phonetic'\n"), Some(("us,bg".to_string(), ",phonetic".to_string())));
        assert_eq!(super::parse_xkb("XKBLAYOUT=\"us;rm -rf\"\n").map(|p| p.0), Some("usrm-rf".to_string()));
        assert_eq!(super::parse_xkb("XKBLAYOUT=,\n"), None);
    }

    /// Ctrl+буква: QWERTY и русская — по положению, AZERTY и Dvorak — по подписи на клавише
    #[test]
    fn latin_letters_in_any_layout() {
        use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym};
        let ev = |code: u32, sym: Keysym| KeyEvent { time: 0, raw_code: code, keysym: sym, utf8: None };
        // evdev 30 — место «A» в QWERTY; 16 — место «Q»; 47 — «V»; 52 — «.»
        assert_eq!(super::latin_letter(&ev(30, Keysym::a)), Some('A'));
        assert_eq!(super::latin_letter(&ev(30, Keysym::Cyrillic_ef)), Some('A'));
        assert_eq!(super::latin_letter(&ev(47, Keysym::Cyrillic_em)), Some('V'));
        assert_eq!(super::latin_letter(&ev(16, Keysym::a)), Some('A'), "AZERTY: A where QWERTY has Q");
        assert_eq!(super::latin_letter(&ev(30, Keysym::q)), Some('Q'), "AZERTY: Q where QWERTY has A");
        assert_eq!(super::latin_letter(&ev(52, Keysym::v)), Some('V'), "Dvorak: V where QWERTY has the period");
        assert_eq!(super::latin_letter(&ev(30, Keysym::A)), Some('A'), "Caps Lock");
        assert_eq!(super::latin_letter(&ev(2, Keysym::_1)), None);
    }

    #[test]
    fn keys_cannot_inject() {
        assert!(super::key_ok("Mod+Shift+Return") && super::key_ok("XF86AudioRaiseVolume"));
        assert!(!super::key_ok("Mod+T { spawn \"sh\"; }\nMod+Y") && !super::key_ok("") && !super::key_ok("Mod+"));
        let mut s = crate::config::Settings::default();
        s.binds.insert(super::BINDS[0].id.into(), "Mod+X { spawn \"evil\"; }".into());
        s.custom_binds.push(super::Custom { key: "Mod+Q\"".into(), cmd: "evil".into() });
        let k = super::kdl(&s);
        assert!(!k.contains("evil"));
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn the_key_search_finds_by_name_key_or_id() {
        let b = BINDS.iter().find(|b| b.id == "lock").unwrap();
        assert!(key_matches(b, "Mod+Escape", "lock"), "english name");
        assert!(key_matches(b, "Mod+Escape", "escape"), "the key itself");
        assert!(key_matches(b, "Mod+Escape", "LOCK screen"), "several words, any case");
        assert!(!key_matches(b, "Mod+Escape", "volume"));
    }

    #[test]
    fn the_terminal_key_runs_the_installed_terminal() {
        assert_eq!(terminal_act("foot"), r#"spawn "foot";"#);
        assert_eq!(syndr_action(&terminal_act("foot")).as_deref(), Some("spawn foot"));
    }
}
