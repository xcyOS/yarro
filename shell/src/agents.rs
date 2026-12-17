// Службы: что из D-Bus и порталов делает сам шелл (сервер уведомлений, трей, обложки музыки из сети)
// и модули: окно пароля polkit, выбор экрана, автоподключение (yarro-agents, его файл agents.json),
// диалог файлов (xcy-files). Каждую можно выключить и отдать другой программе (mako, waybar,
// polkit-gnome, GTK-портал).
// Порталы пишутся в ~/.config/xdg-desktop-portal/niri-portals.conf (только если файл наш).

use crate::app::{App, State};
use crate::config::Settings;
use crate::gfx::R;
use crate::settings::{step_in, title};
use crate::ui::{Act, Tone, Ui};

const PORTALS_HEAD: &str = "# yarro: written by yarrod (settings → services); edit it there or in ~/.config/yarro/shell.json";

/// niri-portals.conf: файлы и показ экрана — yarro или GTK/GNOME, остальное — как в niri
pub fn portals_conf(s: &Settings) -> String {
    let fc = if s.portal_files && crate::proc::have("xcy-files") { "xcy-files;gtk;" } else { "gtk;" };
    let sc = if AgentsCfg::load().screencast && crate::proc::have("yarro-agents") { "yarro-agents;gnome;" } else { "gnome;" };
    format!(
        "{PORTALS_HEAD}\n# file dialogs come from xcy-files, the screen-share picker from yarro-agents;\n# the rest as niri ships it\n[preferred]\ndefault=gnome;gtk;\norg.freedesktop.impl.portal.Access=gtk;\norg.freedesktop.impl.portal.Notification=gtk;\norg.freedesktop.impl.portal.Secret=gnome-keyring;\norg.freedesktop.impl.portal.FileChooser={fc}\norg.freedesktop.impl.portal.ScreenCast={sc}\n"
    )
}

/// syndr's portals: a user file replaces syndr's /etc one whole, so it repeats it and changes only the file dialogs.
/// The screen share stays wlr: yarro-agents records through org.gnome.Mutter.ScreenCast, which syndr does not offer
pub fn syndr_portals_conf(s: &Settings) -> String {
    let fc = if s.portal_files && crate::proc::have("xcy-files") { "xcy-files;gtk;" } else { "gtk;" };
    format!(
        "{PORTALS_HEAD}\n# file dialogs come from xcy-files; the rest as syndr ships it\n[preferred]\ndefault=gtk\norg.freedesktop.impl.portal.FileChooser={fc}\norg.freedesktop.impl.portal.ScreenCast=wlr;cosmic\norg.freedesktop.impl.portal.Screenshot=wlr\norg.freedesktop.impl.portal.Secret=gnome-keyring\norg.freedesktop.impl.portal.Inhibit=none\n"
    )
}

/// syndr's own file (xcyOS /etc, else the package's /usr/share) already says what yarro wants:
/// then a user copy only shadows it and goes stale when the system file changes
fn syndr_system_suffices(system: Option<&str>, fc: &str) -> bool {
    let Some(text) = system else { return false };
    let line = text.lines().map(str::trim).find_map(|l| l.strip_prefix("org.freedesktop.impl.portal.FileChooser="));
    match line {
        Some(v) => v == fc,
        None => fc == "gtk;" && text.lines().any(|l| l.trim() == "default=gtk"),
    }
}

fn syndr_system_conf() -> Option<String> {
    ["/etc/xdg/xdg-desktop-portal/syndr-portals.conf", "/usr/share/xdg-desktop-portal/syndr-portals.conf"]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
}

/// переписать, если файла нет или он наш; свой (без «# yarro:») — не трогаем
pub fn write_portals(s: &Settings) {
    // xdg-desktop-portal reads <desktop>-portals.conf for XDG_CURRENT_DESKTOP: under syndr the niri file is never read
    let syndr = crate::syndr::active();
    let name = if syndr { "syndr-portals.conf" } else { "niri-portals.conf" };
    let p = crate::config::config_dir().join("xdg-desktop-portal").join(name);
    // файл без нашей метки — свой у человека, не трогаем; тот же текст write_atomic не пишет (а зовут
    // сюда каждое изменение настроек, каждый шаг ползунка)
    // без наших бэкендов свой файл не заводим (порталы — как их отдаёт niri)
    let mine = match std::fs::read_to_string(&p) {
        // до переименования метка была «# yami:»
        Ok(t) => t.starts_with("# yarro:") || t.starts_with("# yami:"),
        Err(_) => crate::proc::have("xcy-files") || (!syndr && crate::proc::have("yarro-agents")),
    };
    if !mine {
        return;
    }
    if syndr {
        let fc = if s.portal_files && crate::proc::have("xcy-files") { "xcy-files;gtk;" } else { "gtk;" };
        if syndr_system_suffices(syndr_system_conf().as_deref(), fc) {
            // наш старый файл заслонял бы системный: убрать
            let _ = std::fs::remove_file(&p);
            return;
        }
    }
    let _ = crate::config::write_atomic(&p, &if syndr { syndr_portals_conf(s) } else { portals_conf(s) });
}

/// переключатели вкладки; true — ключ наш
pub fn toggle(s: &mut Settings, k: &str) -> bool {
    let v = match k {
        "agent_notif" => &mut s.agent_notif,
        "agent_tray" => &mut s.agent_tray,
        "notif_images" => &mut s.notif_images,
        "notif_cast" => &mut s.notif_cast,
        "media_art_net" => &mut s.media_art_net,
        "lyrics_net" => &mut s.lyrics_net,
        "bt_reconnect" => &mut s.bt_reconnect,
        "portal_files" => &mut s.portal_files,
        _ => return false,
    };
    *v = !*v;
    true
}

impl App {
    pub fn agents_cycle(&mut self, k: &str) -> bool {
        let s = &mut self.st.set;
        match k {
            "notif_max" => s.notif_max = step_in(&[1, 2, 3, 4, 5, 6], s.notif_max as i32) as u32,
            "notif_history" => s.notif_history = step_in(&[20, 50, 100, 200], s.notif_history as i32) as u32,
            "restart_shell" => {
                self.save_now();
                self.restart = true;
                return true;
            }
            _ => return false,
        }
        self.settings_changed();
        true
    }
}

/// служба жива: её замок (flock в XDG_RUNTIME_DIR) держит процесс. Нет файла или замок свободен — службы нет
pub fn alive() -> bool {
    use std::os::fd::AsRawFd;
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else { return true };
    let Ok(f) = std::fs::File::open(std::path::PathBuf::from(dir).join("yarro-agents.lock")) else { return false };
    // замок общий и без ожидания: получили — значит, исключительного держателя нет; не получили — держит служба
    let got = unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) } == 0;
    !got
}

/// файл настроек yarro-agents: шелл только правит его и просит службу перечитать
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentsCfg {
    pub polkit: bool,
    pub screencast: bool,
    pub automount: bool,
    pub automount_open: bool,
}

impl Default for AgentsCfg {
    fn default() -> AgentsCfg {
        AgentsCfg { polkit: true, screencast: true, automount: true, automount_open: false }
    }
}

impl AgentsCfg {
    fn path() -> std::path::PathBuf {
        crate::config::config_dir().join("yarro/agents.json")
    }

    pub fn load() -> AgentsCfg {
        std::fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// переключить часть; служба перечитает настройки, когда освободится
    pub fn flip(k: &str) {
        let mut c = AgentsCfg::load();
        match k {
            "agent_polkit" => c.polkit = !c.polkit,
            "agent_cast" => c.screencast = !c.screencast,
            "automount" => c.automount = !c.automount,
            "automount_open" => c.automount_open = !c.automount_open,
            _ => return,
        }
        let _ = crate::config::write_atomic(&Self::path(), &(serde_json::to_string_pretty(&c).unwrap_or_default() + "\n"));
        App::spawn(&["yarro-agents".to_string(), "--reload".to_string()]);
    }
}

pub fn tab(ui: &mut Ui, st: &State, b: R) {
    let s = &st.set;
    let ag = AgentsCfg::load();
    let t = ui.t;
    let half = (b.w - 20) / 2;
    let x2 = b.x + half + 20;
    // части модулей (yarro-agents, xcy-files) — только если модуль стоит
    let here = st.mods_here;
    let mut y = title(ui, b.x, b.y, b.w, if here.agents { "трей и пароли" } else { "трей" });
    ui.toggle(R::new(b.x, y, half, 40), "трей", "значки программ в баре", s.agent_tray, Act::SBool("agent_tray"));
    if here.agents {
        ui.toggle(R::new(x2, y, half, 40), "окно пароля polkit", "выкл — другой агент", ag.polkit, Act::SBool("agent_polkit"));
    }
    y += 46;
    if here.agents {
        y = title(ui, b.x, y, b.w, "флешки и телефоны");
        ui.toggle(R::new(b.x, y, half, 40), "подключать сами", "флешки, телефоны, камеры", ag.automount, Act::SBool("automount"));
        ui.toggle(R::new(x2, y, half, 40), "сразу открывать в файлах", "иначе — карточка «открыть»", ag.automount_open, Act::SBool("automount_open"));
        y += 46;
    }
    if here.files || here.agents {
        y = title(ui, b.x, y, b.w, "порталы");
        let mut x = b.x;
        if here.files {
            ui.toggle(R::new(x, y, half, 40), "диалог файлов xcy-files", "выкл — диалог GTK", s.portal_files, Act::SBool("portal_files"));
            x = x2;
        }
        if here.agents {
            ui.toggle(R::new(x, y, half, 40), "выбор экрана для трансляций", "выкл — окно GNOME", ag.screencast, Act::SBool("agent_cast"));
        }
        y += 46;
    }
    y = title(ui, b.x, y, b.w, "сеть");
    ui.toggle(R::new(b.x, y, half, 40), "обложки музыки из сети", "ссылки плеера; выкл — с диска", s.media_art_net, Act::SBool("media_art_net"));
    ui.toggle(R::new(x2, y, half, 40), "тексты песен из сети", "lrclib.net; выкл — плеер и .lrc", s.lyrics_net, Act::SBool("lyrics_net"));
    y += 46;
    // погода (#6): город или координаты для open-meteo.com, единицы
    let gf = st.field_focus == Some("weather_city");
    ui.field(R::new(b.x, y, half, 26), &st.weather_field, if s.weather_city.is_empty() { "погода: город, координаты, auto" } else { &s.weather_city }, gf, false, Act::SField("weather_city"));
    let units = if s.weather_units == "f" { "°F, mph" } else { "°C, км/ч" };
    crate::settings::opt_btn(ui, R::new(x2, y, half, 26), "погода", units, Act::SCycle("weather_units"));
    y += 44;
    ui.text_in(crate::font::PX, R::new(b.x, y, b.w, 20), "трей и пароли — после перезапуска; порталы — после входа", t.text_faint);
    y += 26;
    ui.button(R::new(b.x, y, 220, 28), "перезапустить шелл", "reboot", Tone::Plain, false, true, Act::SCycle("restart_shell"));
}

#[cfg(test)]
mod alive_tests {
    use std::os::fd::AsRawFd;

    #[test]
    fn a_held_lock_means_the_service_is_alive_and_a_free_one_means_it_is_gone() {
        let dir = yarro_px::paths::private_tmp("agents-alive").unwrap();
        let old = std::env::var_os("XDG_RUNTIME_DIR");
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        assert!(!super::alive(), "no lock file: not running");
        let f = std::fs::File::create(dir.join("yarro-agents.lock")).unwrap();
        assert!(!super::alive(), "a file nobody holds: not running (a crashed service leaves one behind)");
        assert_eq!(unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0);
        assert!(super::alive(), "held exclusively: running");
        drop(f);
        assert!(!super::alive(), "released when the process dies");
        match old {
            Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn syndr_needs_no_user_portals_when_the_system_file_agrees() {
        let xcyos = "[preferred]\ndefault=gtk\norg.freedesktop.impl.portal.FileChooser=xcy-files;gtk;\n";
        let package = "[preferred]\ndefault=gtk\norg.freedesktop.impl.portal.ScreenCast=wlr;cosmic\n";
        assert!(super::syndr_system_suffices(Some(xcyos), "xcy-files;gtk;"));
        assert!(!super::syndr_system_suffices(Some(xcyos), "gtk;"), "files dialog turned off: yarro's own file says so");
        assert!(super::syndr_system_suffices(Some(package), "gtk;"));
        assert!(!super::syndr_system_suffices(Some(package), "xcy-files;gtk;"));
        assert!(!super::syndr_system_suffices(None, "gtk;"));
    }

    #[test]
    fn syndr_portals_keep_wlr_screencast_and_never_pick_yarro_agents() {
        let c = super::syndr_portals_conf(&super::Settings::default());
        assert!(c.starts_with(super::PORTALS_HEAD), "marked as ours, so later writes may replace it");
        assert!(c.contains("ScreenCast=wlr;cosmic") && c.contains("Screenshot=wlr"));
        assert!(!c.contains("yarro-agents") && !c.contains("gnome;"), "syndr has no Mutter ScreenCast for yarro-agents or gnome");
        assert!(c.contains("FileChooser="));
    }
}
