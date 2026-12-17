// The health service: what is wrong on this machine, what it means, what to do. One list of findings that the command line
// (`yarro health`), the diagnostics page and, later, the bar indicator and the persistent alerts all read. A finding says
// what happened, why, and what to do (project rule 1). `evaluate` is pure (a probe in, findings out) so every rule is tested;
// `probe` is the only part that reads the machine.
// i18n: tf! (ru, en, pt)

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Sev {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub id: &'static str,
    pub sev: Sev,
    pub what: String,
    pub why: String,
    pub fix: String,
}

/// everything the rules look at; filled from the machine by `probe`, written by hand in the tests
#[derive(Default, Clone)]
pub struct Probe {
    pub gpu: Option<crate::gpu::Verdict>,
    pub asusctl: bool,
    pub gpu_eco_ok: bool,
    /// components of another release than the shell: (name, found)
    pub mismatched: Vec<(String, String)>,
    /// user units that failed
    pub failed_units: Vec<String>,
    /// the emptiest of / and $HOME, percent free
    pub disk_free: Option<u8>,
    /// battery capacity now against its design, percent
    pub battery_health: Option<u8>,
    /// the last update check said this (empty: fine)
    pub update_error: String,
    /// crashes of yarrod in the last day
    pub shell_crashes: u32,
    /// the shell started in safe mode (repeated panics): scripts are left out
    pub safe_mode: bool,
    /// a settings file the shell could not read was kept aside (cfgsnap): where
    pub broken_config: Option<String>,
    /// no sound output device is known to the audio server
    pub no_sound: bool,
    /// no network interface is up
    pub offline: bool,
    /// the compositor reports no active screen
    pub no_screen: bool,
    /// the background services (polkit agent, automount, portals) are not running
    pub agents_down: bool,
    /// scripts that were switched off after crashing (safe mode of the script modules)
    pub script_hits: Vec<String>,
    /// system units that failed
    pub system_failed: Vec<String>,
    /// the compositor is not neri-niri (tearing and the privacy curtain need it)
    pub plain_niri: bool,
}

pub fn evaluate(p: &Probe) -> Vec<Finding> {
    let mut v = vec![];
    if let Some(g) = &p.gpu {
        if let Some((bad, text)) = crate::gpu::message(g, p.asusctl, p.gpu_eco_ok) {
            if bad {
                v.push(Finding { id: "gpu", sev: Sev::Warning, what: crate::tf!("Видеокарта: есть проблема", "Graphics: there is a problem", "Placa de vídeo: há um problema"), why: text, fix: crate::tf!("yarro doctor games покажет, что делать", "yarro doctor games shows what to do", "yarro doctor games mostra o que fazer") });
            }
        }
    }
    if !p.mismatched.is_empty() {
        let names: Vec<String> = p.mismatched.iter().map(|(n, f)| format!("{n} {f}")).collect();
        v.push(Finding {
            id: "versions",
            sev: Sev::Warning,
            what: crate::tf!("Части yarro разных выпусков", "Parts of yarro are of different releases", "Partes do yarro de versões diferentes"),
            why: crate::tf!("Обновление, видимо, не дошло до конца: {}", "An update seems not to have finished: {}", "Parece que uma atualização não terminou: {}", names.join(", ")),
            fix: "yarro update".into(),
        });
    }
    if !p.failed_units.is_empty() {
        v.push(Finding {
            id: "units",
            sev: Sev::Warning,
            what: crate::tf!("Сломались службы сеанса", "Session services failed", "Serviços da sessão falharam"),
            why: p.failed_units.join(", "),
            fix: crate::initsys::session_fix_hint(crate::initsys::init()),
        });
    }
    if let Some(f) = p.disk_free {
        if f < 5 {
            v.push(Finding { id: "disk", sev: Sev::Error, what: crate::tf!("Почти нет места на диске", "The disk is almost full", "O disco está quase cheio"), why: crate::tf!("Свободно {}%: обновления и игры не поместятся", "{}% is free: updates and games will not fit", "{}% livre: atualizações e jogos não cabem", f), fix: crate::tf!("Освободите место: yarro clean", "Free some space: yarro clean", "Libere espaço: yarro clean") });
        } else if f < 10 {
            v.push(Finding { id: "disk", sev: Sev::Warning, what: crate::tf!("Мало места на диске", "The disk is getting full", "O disco está ficando cheio"), why: crate::tf!("Свободно {}%", "{}% is free", "{}% livre", f), fix: crate::tf!("Освободите место: yarro clean", "Free some space: yarro clean", "Libere espaço: yarro clean") });
        }
    }
    if let Some(h) = p.battery_health {
        if h < 60 {
            v.push(Finding { id: "battery", sev: Sev::Info, what: crate::tf!("Батарея изношена", "The battery is worn", "A bateria está desgastada"), why: crate::tf!("Ёмкость {}% от новой", "Capacity is {}% of new", "Capacidade é {}% da nova", h), fix: crate::tf!("Ограничение заряда до 80% замедляет износ", "A charge limit of 80% slows the wear", "Um limite de carga de 80% reduz o desgaste") });
        }
    }
    if !p.update_error.is_empty() {
        v.push(Finding { id: "update", sev: Sev::Warning, what: crate::tf!("Проверка обновлений не прошла", "The update check failed", "A verificação de atualizações falhou"), why: p.update_error.clone(), fix: "yarro update check".into() });
    }
    if p.shell_crashes > 0 {
        v.push(Finding {
            id: "crashes",
            sev: if p.shell_crashes >= 3 { Sev::Error } else { Sev::Warning },
            what: crate::tf!("Шелл падал за последние сутки", "The shell crashed in the last day", "O shell travou no último dia"),
            why: crate::tf!("Раз: {}", "Times: {}", "Vezes: {}", p.shell_crashes),
            fix: crate::tf!("yarro report соберёт всё для issue", "yarro report gathers everything for an issue", "yarro report reúne tudo para uma issue"),
        });
    }
    if p.safe_mode {
        v.push(Finding {
            id: "safe",
            sev: Sev::Error,
            what: crate::tf!("Шелл запущен в безопасном режиме", "The shell started in safe mode", "O shell iniciou em modo seguro"),
            why: crate::tf!("Он несколько раз подряд падал, поэтому ваши скрипты в баре и виджетах не запущены", "It crashed several times in a row, so your scripts in the bar and widgets are not running", "Ele travou várias vezes seguidas, então seus scripts na barra e nos widgets não estão rodando"),
            fix: crate::tf!("Найдите, что падает (yarro report), поправьте и перезапустите: yarro restart", "Find what crashes (yarro report), fix it and restart: yarro restart", "Descubra o que trava (yarro report), corrija e reinicie: yarro restart"),
        });
    }
    if p.no_screen {
        v.push(Finding {
            id: "screen",
            sev: Sev::Error,
            what: crate::tf!("Нет ни одного включённого экрана", "No screen is active", "Nenhuma tela está ativa"),
            why: crate::tf!("niri не видит включённого выхода: картинки не будет", "niri sees no enabled output: there will be no picture", "O niri não vê nenhuma saída ativa: não haverá imagem"),
            fix: crate::tf!("Mod+P и «Только экран компьютера», или подключите экран", "Press Mod+P and choose PC screen only, or plug a screen in", "Pressione Mod+P e escolha só a tela do computador, ou conecte uma tela"),
        });
    }
    if p.no_sound {
        v.push(Finding { id: "sound", sev: Sev::Warning, what: crate::tf!("Нет устройства вывода звука", "No sound output device", "Nenhum dispositivo de saída de som"), why: crate::tf!("Звуковой сервер не знает ни одного выхода", "The sound server knows no output", "O servidor de som não conhece nenhuma saída"), fix: crate::initsys::sound_fix_hint(crate::initsys::init()) });
    }
    if p.agents_down {
        v.push(Finding { id: "agents", sev: Sev::Warning, what: crate::tf!("Службы yarro не запущены", "yarro's background services are not running", "Os serviços de segundo plano do yarro não estão rodando"), why: crate::tf!("Без них не работают окна паролей (polkit), автомонтирование и порталы", "Without them password windows (polkit), automount and the portals do not work", "Sem eles, janelas de senha (polkit), automontagem e portais não funcionam"), fix: "yarro restart".into() });
    }
    if !p.script_hits.is_empty() {
        v.push(Finding {
            id: "scripts",
            sev: Sev::Warning,
            what: crate::tf!("Скрипты выключены после сбоев", "Scripts were switched off after crashing", "Scripts foram desligados após falhas"),
            why: p.script_hits.join(", "),
            fix: crate::tf!("Поправьте или уберите скрипт в ~/.config/yarro/scripts", "Fix or remove the script in ~/.config/yarro/scripts", "Corrija ou remova o script em ~/.config/yarro/scripts"),
        });
    }
    if !p.system_failed.is_empty() {
        v.push(Finding { id: "sysunits", sev: Sev::Info, what: crate::tf!("Сломались системные службы", "System services failed", "Serviços do sistema falharam"), why: p.system_failed.join(", "), fix: if crate::initsys::init() == crate::initsys::Init::Systemd { "systemctl --failed".into() } else { "sudo sv status /var/service/*".into() } });
    }
    if p.offline {
        v.push(Finding { id: "offline", sev: Sev::Info, what: crate::tf!("Нет сети", "No network connection", "Sem conexão de rede"), why: crate::tf!("Ни один сетевой интерфейс не поднят", "No network interface is up", "Nenhuma interface de rede está ativa"), fix: crate::tf!("Значок сети в баре: выберите Wi-Fi", "The network icon on the bar: choose a Wi-Fi", "O ícone de rede na barra: escolha um Wi-Fi") });
    }
    if let Some(path) = &p.broken_config {
        v.push(Finding {
            id: "config",
            sev: Sev::Warning,
            what: crate::tf!("Файл настроек был повреждён", "The settings file was damaged", "O arquivo de configurações estava danificado"),
            why: crate::tf!("Шелл не смог его прочитать, взял настройки по умолчанию, а повреждённый файл сохранил: {}", "The shell could not read it, used the defaults, and kept the damaged file: {}", "O shell não conseguiu lê-lo, usou os padrões e guardou o arquivo danificado: {}", path),
            fix: crate::tf!("Поправьте файл или вернитесь к снимку: yarro config restore last-good", "Repair the file or go back to a snapshot: yarro config restore last-good", "Corrija o arquivo ou volte a um snapshot: yarro config restore last-good"),
        });
    }
    if p.plain_niri {
        v.push(Finding { id: "niri", sev: Sev::Info, what: crate::tf!("niri не от yarro", "niri is not the yarro build", "O niri não é o do yarro"), why: crate::tf!("Без neri-niri не работают тиринг и занавес приватности", "Without neri-niri tearing and the privacy curtain do not work", "Sem o neri-niri, tearing e a cortina de privacidade não funcionam"), fix: "yarro niri".into() });
    }
    v.sort_by(|a, b| b.sev.cmp(&a.sev).then(a.id.cmp(b.id)));
    v
}

/// niri is not the yarro build (or missing): worth a note only where niri is the compositor, never in a syndr session
fn plain_niri(niri_session: bool, version: Option<&str>) -> bool {
    niri_session && !version.is_some_and(|v| v.contains("yarro"))
}

/// systemd writes «-» inside a name as \x2d: show the name the person knows
pub fn unit_name(raw: &str) -> String {
    let mut out = String::new();
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() + 0 && b[i + 1] == b'x' {
            if let Ok(n) = u8::from_str_radix(&raw[i + 2..i + 4], 16) {
                out.push(n as char);
                i += 4;
                continue;
            }
        }
        out.push(b[i] as char);
        i += 1;
    }
    out
}

fn percent_free(path: &str) -> Option<u8> {
    // statvfs through libc: no program is run for this
    let c = std::ffi::CString::new(path).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 || s.f_blocks == 0 {
        return None;
    }
    Some((s.f_bavail as f64 * 100.0 / s.f_blocks as f64).round().clamp(0.0, 100.0) as u8)
}

/// reads the machine: nothing here changes anything
pub fn probe() -> Probe {
    let mut p = Probe::default();
    // только видеокарта и asusctl: gameboost::probe читал бы ещё modules.dep (мегабайт) и проверял драйверы — раз в пять минут зря
    p.gpu = Some(crate::gpu::verdict(&crate::gpu::scan(std::path::Path::new("/")), None));
    p.asusctl = crate::doctor::which("asusctl");
    p.gpu_eco_ok = crate::config::Settings::load().game_gpu_eco_ok;
    for b in ["xcy-files", "xcy-view", "xcy-play", "xcy-shot", "yarro-agents", "xcy-login"] {
        if let Some(v) = version_out(b, "--version").map(|o| o.split_whitespace().last().unwrap_or("").to_string()) {
            if !crate::cmd::same_release(&v, env!("CARGO_PKG_VERSION")) {
                p.mismatched.push((b.to_string(), v));
            }
        }
    }
    let init = crate::initsys::init();
    if init == crate::initsys::Init::Systemd {
        if let Ok(o) = std::process::Command::new("systemctl").args(["--user", "--failed", "--no-legend", "--plain"]).output() {
            p.failed_units = String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.split_whitespace().next()).map(unit_name).collect();
        }
    } else {
        // runit (xcyOS, Void): Turnstile's user services; the system ones (/var/service) need root to read
        p.failed_units = crate::initsys::runit_failed(&crate::initsys::user_service_dir());
    }
    let home = yarro_px::paths::home();
    p.disk_free = [percent_free("/"), percent_free(&home.to_string_lossy())].into_iter().flatten().min();
    p.battery_health = crate::sys::battery().and_then(|b| b.health);
    p.update_error = crate::update::last().map(|i| i.err).unwrap_or_default();
    p.shell_crashes = crashes_last_day().max(crate::crashlog::last_day());
    p.no_sound = std::process::Command::new("pactl").args(["list", "short", "sinks"]).env("LC_ALL", "C").output().map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim().is_empty()).unwrap_or(false);
    p.offline = !interface_up();
    // the niri checks only where niri can be the compositor: syndr's outputs are on its own screens page
    let niri = !crate::syndr::active();
    p.no_screen = niri && std::process::Command::new("niri").args(["msg", "--json", "outputs"]).output().ok().filter(|o| o.status.success()).and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok()).map(|v| v.as_object().map(|m| m.is_empty()).unwrap_or(false)).unwrap_or(false);
    p.agents_down = yarro_px::paths::pids("yarro-agents", "").is_empty();
    p.script_hits = crate::plugins::disabled();
    if let Some(o) = (init == crate::initsys::Init::Systemd).then(|| std::process::Command::new("systemctl").args(["--failed", "--no-legend", "--plain"]).output().ok()).flatten() {
        p.system_failed = String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.split_whitespace().next()).map(unit_name).collect();
    }
    p.safe_mode = crate::crashlog::safe() || crate::crashlog::safe_marker();
    p.broken_config = crate::cfgsnap::broken_files().first().map(|f| f.display().to_string());
    p.plain_niri = plain_niri(niri, version_out("niri", "--version").as_deref());
    p
}

/// вывод `prog --version` (успешный): тот же файл программы — тот же ответ, без запуска. Проба здоровья раз в пять минут
/// запускала семь программ ради версий, которые меняются только с обновлением
fn version_out(prog: &str, arg: &str) -> Option<String> {
    version_at(&yarro_px::paths::find_exe(prog)?, arg)
}

fn version_at(exe: &std::path::Path, arg: &str) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    type Seen = (Option<std::time::SystemTime>, u64);
    static CACHE: Mutex<Option<HashMap<std::path::PathBuf, (Seen, Option<String>)>>> = Mutex::new(None);
    let m = std::fs::metadata(exe).ok()?;
    let key: Seen = (m.modified().ok(), m.len());
    if let Some((k, out)) = CACHE.lock().ok()?.get_or_insert_with(HashMap::new).get(exe) {
        if *k == key {
            return out.clone();
        }
    }
    let out = std::process::Command::new(exe).arg(arg).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    CACHE.lock().ok()?.get_or_insert_with(HashMap::new).insert(exe.to_path_buf(), (key, out.clone()));
    out
}

/// is any real network interface up? (loopback, containers and virtual bridges do not count)
fn interface_up() -> bool {
    let Ok(rd) = std::fs::read_dir("/sys/class/net") else { return true };
    let mut any = false;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n == "lo" || ["docker", "veth", "virbr", "br-", "tun", "tap"].iter().any(|p| n.starts_with(p)) {
            continue;
        }
        any = true;
        if std::fs::read_to_string(e.path().join("operstate")).map(|s| s.trim() == "up").unwrap_or(false) {
            return true;
        }
    }
    !any // no interface at all (a container, a minimal machine) is not "offline"
}

fn crashes_last_day() -> u32 {
    // only systemd collects cores; elsewhere the shell's own crash log (crashlog::last_day) is the count
    if crate::initsys::init() != crate::initsys::Init::Systemd {
        return 0;
    }
    let Ok(o) = std::process::Command::new("coredumpctl").args(["list", "--no-legend", "--since", "-1d", "yarrod"]).output() else { return 0 };
    // JUSTIFICATION: coredumpctl list exits 1 when there are no cores; that is the zero this counts
    String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.trim().is_empty() && !l.contains("No coredumps")).count() as u32
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// the JSON of `yarro health --json` (schema 1): an envelope, so that a reader can tell the version and the time
pub fn to_json(findings: &[Finding], at: u64, lang: &str) -> serde_json::Value {
    serde_json::json!({
        "schema": 1,
        "at": at,
        "lang": lang,
        "findings": findings.iter().map(|f| serde_json::json!({ "id": f.id, "severity": format!("{:?}", f.sev).to_lowercase(), "what": f.what, "why": f.why, "fix": f.fix })).collect::<Vec<_>>(),
    })
}

pub fn cli(args: &[&str]) -> i32 {
    let findings = evaluate(&probe());
    if args.contains(&"--json") {
        println!("{}", serde_json::to_string_pretty(&to_json(&findings, now_secs(), &crate::i18n::code())).unwrap_or_default());
    } else if findings.is_empty() {
        println!("{}", crate::tf!("Всё в порядке: замечаний нет.", "All good: nothing to report.", "Tudo certo: nada a relatar."));
    } else {
        for f in &findings {
            let mark = match f.sev {
                Sev::Error => "✕",
                Sev::Warning => "!",
                Sev::Info => "·",
            };
            println!("{mark} {}", f.what);
            if !f.why.is_empty() {
                println!("    {}", f.why);
            }
            if !f.fix.is_empty() {
                println!("    → {}", f.fix);
            }
        }
    }
    if findings.iter().any(|f| f.sev >= Sev::Warning) {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    /// версия программы спрашивается один раз на файл: тот же файл — ответ из памяти, обновлённый — спросить снова
    #[test]
    fn a_version_is_asked_once_per_binary() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("yarro-health-ver-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let (exe, runs) = (d.join("prog"), d.join("runs"));
        let script = |v: &str| format!("#!/bin/sh\necho x >> '{}'\necho prog {v}\n", runs.display());
        std::fs::write(&exe, script("1.0")).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let count = || std::fs::read_to_string(&runs).map(|t| t.lines().count()).unwrap_or(0);
        assert_eq!(super::version_at(&exe, "--version").as_deref(), Some("prog 1.0\n"));
        assert_eq!(super::version_at(&exe, "--version").as_deref(), Some("prog 1.0\n"));
        assert_eq!(count(), 1, "the second probe ran nothing");
        std::fs::write(&exe, script("1.10")).unwrap();
        assert_eq!(super::version_at(&exe, "--version").as_deref(), Some("prog 1.10\n"), "an updated binary is asked again");
        assert_eq!(count(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    use super::*;

    // a syndr session has no niri at all: «niri is not the yarro build» there was noise on every xcyOS desktop
    #[test]
    fn the_niri_note_stays_out_of_a_syndr_session() {
        assert!(!plain_niri(false, None));
        assert!(!plain_niri(false, Some("niri 25.08 (stock)")));
        assert!(plain_niri(true, Some("niri 25.08 (stock)")));
        assert!(plain_niri(true, None), "niri session with no niri binary to ask: the note stays");
        assert!(!plain_niri(true, Some("niri 25.08 (yarro 3.4)")));
    }

    fn ids(p: &Probe) -> Vec<&'static str> {
        evaluate(p).iter().map(|f| f.id).collect()
    }

    #[test]
    fn unit_names_are_shown_as_people_know_them() {
        assert_eq!(unit_name("app-picom@autostart.service"), "app-picom@autostart.service");
        assert_eq!(unit_name("app-light\\x2dlocker@autostart.service"), "app-light-locker@autostart.service");
    }

    #[test]
    fn a_healthy_machine_has_nothing_to_report() {
        assert!(evaluate(&Probe::default()).is_empty());
        assert!(evaluate(&Probe { disk_free: Some(60), battery_health: Some(95), ..Default::default() }).is_empty());
    }

    #[test]
    fn every_rule_fires_and_says_what_why_and_what_to_do() {
        let p = Probe {
            gpu: Some(crate::gpu::Verdict::NoDriver("nvidia")),
            mismatched: vec![("xcy-files".into(), "3.2.0".into())],
            failed_units: vec!["x.service".into()],
            disk_free: Some(3),
            battery_health: Some(40),
            update_error: "no route to host".into(),
            shell_crashes: 4,
            safe_mode: true,
            broken_config: Some("/x/broken-1.json".into()),
            no_screen: true,
            no_sound: true,
            agents_down: true,
            script_hits: vec!["x.sh".into()],
            system_failed: vec!["y.service".into()],
            offline: true,
            plain_niri: true,
            ..Default::default()
        };
        let f = evaluate(&p);
        let got: Vec<&str> = f.iter().map(|x| x.id).collect();
        for id in ["gpu", "versions", "units", "disk", "battery", "update", "crashes", "niri", "safe", "config", "screen", "sound", "agents", "scripts", "sysunits", "offline"] {
            assert!(got.contains(&id), "{id} missing in {got:?}");
        }
        for x in &f {
            assert!(!x.what.is_empty() && !x.fix.is_empty(), "{} needs a what and a fix", x.id);
        }
        // the worst first
        assert!(f[0].sev >= f[f.len() - 1].sev);
        assert_eq!(f.iter().find(|x| x.id == "disk").unwrap().sev, Sev::Error);
        assert_eq!(f.iter().find(|x| x.id == "crashes").unwrap().sev, Sev::Error);
    }

    #[test]
    fn no_screen_is_the_worst_thing_and_comes_first() {
        let f = evaluate(&Probe { no_screen: true, disk_free: Some(8), ..Default::default() });
        assert_eq!(f[0].id, "screen");
        assert_eq!(f[0].sev, Sev::Error);
    }

    #[test]
    fn thresholds_are_where_they_say() {
        assert_eq!(ids(&Probe { disk_free: Some(9), ..Default::default() }), vec!["disk"]);
        assert!(ids(&Probe { disk_free: Some(10), ..Default::default() }).is_empty());
        assert!(ids(&Probe { battery_health: Some(60), ..Default::default() }).is_empty());
        assert_eq!(evaluate(&Probe { shell_crashes: 1, ..Default::default() })[0].sev, Sev::Warning);
    }

    #[test]
    fn a_graphics_choice_the_person_made_is_not_a_problem() {
        let p = Probe { gpu: Some(crate::gpu::Verdict::OffByFirmware), asusctl: true, gpu_eco_ok: true, ..Default::default() };
        assert!(evaluate(&p).is_empty(), "Eco on purpose is a calm note, not a finding");
        let p = Probe { gpu_eco_ok: false, ..p };
        assert_eq!(ids(&p), vec!["gpu"]);
    }
}

#[cfg(test)]
mod json_tests {
    use super::*;

    #[test]
    fn the_json_of_health_is_an_envelope_with_every_finding() {
        let f = vec![Finding { id: "disk", sev: Sev::Warning, what: "The disk is getting full".into(), why: "8 % free".into(), fix: "free some space".into() }];
        let j = to_json(&f, 99, "en");
        assert_eq!((j["schema"].as_u64(), j["at"].as_u64(), j["lang"].as_str()), (Some(1), Some(99), Some("en")));
        assert_eq!(j["findings"][0]["id"], "disk");
        assert_eq!(j["findings"][0]["severity"], "warning");
        assert_eq!(j["findings"][0]["fix"], "free some space");
        assert!(to_json(&[], 1, "en")["findings"].as_array().unwrap().is_empty(), "nothing wrong: an empty list, not a missing field");
    }
}
