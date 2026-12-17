// YARRO // шелл для niri на Rust: бар, лаунчер, буфер, питание, настройки, уведомления,
// трей, всплывашки (календарь, звук, сеть, bluetooth, система), виджеты рабочего стола,
// заголовки окон в режиме «стол», блокировка. Рисует сам, пикселями, в shm — без тулкитов.
//
//   yarrod                запустить (так зовёт niri)
//   yarro <команда>            то же, что yarrod <команда>: справка — `yarro help` (cmd.rs)

pub use yarro_px::{font, gfx, icons, theme};

mod a11y;
mod watch;
mod initsys;
mod agents;
mod barmods;
mod why;
mod setchanged;
mod displaymode;
mod hw;
mod integrations;
mod recording;
mod animtab;
mod app;
mod profile;
mod iconsets;
mod restyle;
mod displays;
mod audio;
mod bar;
mod bartab;
mod bright;
mod bttab;
mod sleep;
mod camera;
mod privacy;
mod caffeine;
mod catalog;
mod startup;
mod locate;
mod scriptlib;
mod bundle;
mod calc;
mod cli;
mod clean;
mod click;
mod barlib;
mod caldesign;
mod note;
mod yearbar;
mod countdown;
mod moon;
mod mousetab;
mod quotes;
mod clock;
mod clockdesign;
mod cmd;
mod dbus;
mod dirs;
mod doctor;
mod dock;
mod fonttab;
mod gameboost;
mod cfgsnap;
mod resilience;
mod crashlog;
mod schema;
mod sdnotify;
mod svcunits;
mod gallery;
mod gpu;
mod health;
mod games;
mod i18n;
mod config;
mod control;
mod curtain;
mod ipc;
mod keys;
mod launcher;
mod lite;
mod lyrics;
mod lock;
mod login;
mod media;
mod menu;
mod msgs;
mod net;
mod niri;
mod syndr;
mod syndrwin;
mod syntab;
mod niricfg;
mod notif;
mod need;
mod night;
mod pam;
mod panels;
mod input;
mod prefs;
mod proc;
mod pulsesub;
mod render;
mod wayland;
mod plugins;
mod recolor;
mod recolor_apps;
mod diagtab;
mod widgetkind;
mod widgetlib;
mod layouts;
mod widgetpanel;
mod kbdlight;
mod testdrive;
mod distro_logo;
mod recolor_art;
mod recolor_data;
mod recolor_math;
mod recolor_tpl;
mod reply;
mod report;
mod personality;
mod hijri;
mod emoji;
mod island;
mod launcher_entry;
mod cheat;
mod popups;
mod searchfold;
mod updpage;
mod setindex;
mod units;
mod phone;
mod tips;
mod power;
mod session;
mod setclick;
mod settabs;
mod skwd;
mod screenmap;
mod settings;
mod shot;
mod shotcfg;
mod sys;
mod tick;
mod titles;
mod ui;
mod stability;
mod update;
mod updtab;
mod upinstall;
mod wall;
mod walls;
mod themetab;
mod weather;
mod welcome;
mod widgets;
mod wizinst;
mod wizpages;

/// версия для надписи, которую видно на снимках: в прогонах со снимками (YARRO_FROZEN_NOW — замороженные часы) постоянная, иначе каждый выпуск
/// менял бы картинку «о системе» и сравнение снимков падало бы на самом выпуске
pub fn version_for_pictures() -> &'static str {
    if std::env::var_os("YARRO_FROZEN_NOW").is_some() { "x.y.z" } else { env!("CARGO_PKG_VERSION") }
}

/// переменные, которые прежний yarro положил в сеанс и которые ломают старые программы (SDL2 старых игр не понимает список
/// драйверов «wayland,x11»): только если значение ровно наше прежнее, чужое не трогаем
fn legacy_env_to_remove(get: impl Fn(&str) -> Option<String>) -> Vec<&'static str> {
    [("SDL_VIDEODRIVER", "wayland,x11")].into_iter().filter(|(k, v)| get(k).as_deref() == Some(*v)).map(|(k, _)| k).collect()
}

pub static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn main() {
    let _ = STARTED.set(std::time::Instant::now());
    // сеанс, начатый до исправления, ещё несёт эти переменные (niri кладёт их в окружение при входе, а перезапуск шелла на месте
    // окружение сохраняет): дети шелла (игры из лаунчера и файлов) не должны их получать
    for k in legacy_env_to_remove(|k| std::env::var(k).ok()) {
        // SAFETY: первая строка main, потоков ещё нет
        unsafe { std::env::remove_var(k) };
    }
    yarro_px::paths::migrate_legacy();
    // sudo спрашивает пароль для установки модулей из первой настройки (wizinst.rs)
    if wizinst::askpass() {
        return;
    }
    // большие буферы (обои, скриншоты, обложки) — сразу через mmap и обратно системе при
    // освобождении: иначе glibc поднимает порог и держит их в куче нитей после каждого декода
    // (musl так не делает, и настроек этих у него нет)
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 256 << 10);
        libc::mallopt(libc::M_ARENA_MAX, 2);
    }
    let args: Vec<String> = std::env::args().collect();
    // `yarro` (ссылка на этот бинарь) без команды — справка; `yarrod` без команды — шелл
    let me = args.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_string()).unwrap_or_default();
    if args.len() == 1 && me != "yarro" && me != "yarro" {
        crashlog::start(); // only the running shell: a command line that panics is not the desktop crashing
        app::run();
        return;
    }
    std::process::exit(cmd::run(&args[1..], &me))
}

#[cfg(test)]
mod legacy_env_tests {
    #[test]
    fn only_our_old_value_is_removed() {
        let with = |v: &'static str| move |k: &str| (k == "SDL_VIDEODRIVER").then(|| v.to_string());
        assert_eq!(super::legacy_env_to_remove(with("wayland,x11")), vec!["SDL_VIDEODRIVER"]);
        assert!(super::legacy_env_to_remove(with("x11")).is_empty(), "a value the user chose stays");
        assert!(super::legacy_env_to_remove(with("wayland")).is_empty());
        assert!(super::legacy_env_to_remove(|_| None).is_empty());
    }
}
