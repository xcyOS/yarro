// Что тик в покое заметил бы только через минуту, сообщает ядро: inotify (файл настроек правят руками, свои шаблоны,
// метка записи экрана xcy-shot), netlink маршрутов (сеть пропала или вернулась) и uevent питания (зарядку вставили).
// Одна нить спит в poll и будит шелл сообщением, только когда есть что сказать (app.rs: Msg::Watch → tick.rs: on_watch).

use crate::app::Msg;
use calloop::channel::Sender;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// настройки, шаблоны или метка записи
    Files,
    /// маршрут по умолчанию или адрес
    Net,
    /// источник питания (зарядка, батарея)
    Power,
}

static POWER: AtomicBool = AtomicBool::new(false);

/// ядро сообщает о питании: опрашивать батарею раз в 5 с не нужно (tick.rs)
pub fn power_events() -> bool {
    POWER.load(Ordering::Relaxed)
}

const RECORD: &str = "yarro-record.pid";
/// $XDG_RUNTIME_DIR под inotify: начало записи придёт событием, тик не читает метку (recording_polled)
static RUNTIME_WATCHED: AtomicBool = AtomicBool::new(false);

/// каталог настроек под inotify: правку файла настроек приносит событие (on_watch), тик его не проверяет
static SETTINGS_WATCHED: AtomicBool = AtomicBool::new(false);

/// проверять ли файл настроек на тике: только когда его каталог не под inotify
pub fn settings_polled() -> bool {
    !SETTINGS_WATCHED.load(Ordering::Relaxed)
}

/// читать ли метку записи на тике: пока запись идёт (её процесс может умереть, не стерев метку) или
/// когда каталог не под inotify. Иначе на cx метку читали на каждом тике, до восьми раз в секунду
pub fn recording_polled(recording: bool) -> bool {
    recording || !RUNTIME_WATCHED.load(Ordering::Relaxed)
}
// rtnetlink.h: маршруты и адреса IPv4 (по ним /proc/net/route и local_ip); не RTMGRP_LINK — у Wi-Fi он сыплет при каждом скане
const RTMGRP_IPV4_IFADDR: u32 = 0x10;
const RTMGRP_IPV4_ROUTE: u32 = 0x40;

/// что значит событие inotify: каталог (по его wd) и имя файла в нём
#[derive(Clone, PartialEq, Eq, Debug)]
enum Dir {
    /// каталог настроек: сам файл настроек и появление папки шаблонов
    Settings(String),
    Templates,
    /// $XDG_RUNTIME_DIR: только метка записи
    Runtime,
}

fn file_event(dir: &Dir, name: &str) -> bool {
    match dir {
        // «имя\0» — шаблоны лежат не здесь (старый файл настроек прямо в ~/.config): папка «templates» тут чужая
        Dir::Settings(f) => match f.strip_suffix('\0') {
            Some(f) => name == f,
            None => name == f || name == "templates",
        },
        Dir::Templates => true,
        Dir::Runtime => name == RECORD,
    }
}

/// uevent ядра о питании: «change@/…/power_supply/AC\0ACTION=change\0SUBSYSTEM=power_supply\0…»
pub(crate) fn power_uevent(msg: &[u8]) -> bool {
    msg.split(|b| *b == 0).any(|f| f == b"SUBSYSTEM=power_supply")
}

/// имена из буфера read(inotify): (wd, имя)
fn inotify_names(buf: &[u8]) -> Vec<(i32, String)> {
    let head = std::mem::size_of::<libc::inotify_event>();
    let mut out = vec![];
    let mut i = 0;
    while i + head <= buf.len() {
        // SAFETY: в буфере целые записи inotify_event подряд; read_unaligned — буфер не выровнен под структуру
        let ev: libc::inotify_event = unsafe { std::ptr::read_unaligned(buf[i..].as_ptr() as *const libc::inotify_event) };
        let end = (i + head + ev.len as usize).min(buf.len());
        let name = &buf[i + head..end];
        let name = &name[..name.iter().position(|b| *b == 0).unwrap_or(name.len())];
        out.push((ev.wd, String::from_utf8_lossy(name).into_owned()));
        i = end;
    }
    out
}

fn netlink(proto: i32, kind: i32, groups: u32) -> Option<OwnedFd> {
    // SAFETY: обычный сокет; fd сразу во владении OwnedFd
    let fd = unsafe { libc::socket(libc::AF_NETLINK, kind | libc::SOCK_CLOEXEC, proto) };
    if fd < 0 {
        return None;
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut a: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    a.nl_family = libc::AF_NETLINK as u16;
    a.nl_groups = groups;
    let ok = unsafe { libc::bind(fd.as_raw_fd(), &a as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_nl>() as u32) } == 0;
    ok.then_some(fd)
}

fn add_watch(fd: &OwnedFd, dir: &Path) -> Option<i32> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mask = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_CREATE | libc::IN_DELETE | libc::IN_MOVED_FROM;
    // SAFETY: fd — наш inotify, путь — C-строка
    let wd = unsafe { libc::inotify_add_watch(fd.as_raw_fd(), c.as_ptr(), mask) };
    (wd >= 0).then_some(wd)
}

/// запустить нить; ничего не вышло (нет inotify, netlink) — тик в покое опрашивает сам, как раньше
pub fn spawn(tx: Sender<Msg>) {
    let settings = crate::config::settings_path();
    let (Some(sdir), Some(sname)) = (settings.parent().map(Path::to_path_buf), settings.file_name().map(|n| n.to_string_lossy().into_owned())) else { return };
    // свои шаблоны (restyle.rs); файл настроек — обычно рядом (~/.config/yarro), у старого имени — в ~/.config
    let templates = crate::config::config_dir().join("yarro/templates");
    let beside = templates.parent() == Some(sdir.as_path());
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let route = netlink(libc::NETLINK_ROUTE, libc::SOCK_RAW, RTMGRP_IPV4_ROUTE | RTMGRP_IPV4_IFADDR);
    let power = netlink(libc::NETLINK_KOBJECT_UEVENT, libc::SOCK_DGRAM, 1);
    POWER.store(power.is_some(), Ordering::Relaxed);
    let _ = std::thread::Builder::new().name("watch".into()).spawn(move || {
        // SAFETY: inotify — обычный fd этой нити
        let ino = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
        let ino = (ino >= 0).then(|| unsafe { OwnedFd::from_raw_fd(ino) });
        let mut dirs: Vec<(i32, Dir)> = vec![];
        if let Some(i) = &ino {
            let _ = std::fs::create_dir_all(&sdir);
            let sw = add_watch(i, &sdir);
            SETTINGS_WATCHED.store(sw.is_some(), Ordering::Relaxed);
            dirs.extend(sw.map(|w| (w, Dir::Settings(if beside { sname.clone() } else { format!("{sname}\0") }))));
            dirs.extend(add_watch(i, &templates).map(|w| (w, Dir::Templates)));
            let rw = runtime.as_deref().and_then(|r| add_watch(i, r));
            RUNTIME_WATCHED.store(rw.is_some(), Ordering::Relaxed);
            dirs.extend(rw.map(|w| (w, Dir::Runtime)));
        }
        let fds: Vec<(i32, u8)> = [(ino.as_ref(), 0u8), (route.as_ref(), 1), (power.as_ref(), 2)].into_iter().filter_map(|(f, k)| f.map(|f| (f.as_raw_fd(), k))).collect();
        if fds.is_empty() {
            return;
        }
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            let mut got = [false; 3];
            // первое событие ждём сколько угодно, потом 150 мс собираем ещё: сохранение файла — несколько событий, смена сети — десяток
            let mut timeout = -1;
            loop {
                let mut pfd: Vec<libc::pollfd> = fds.iter().map(|(fd, _)| libc::pollfd { fd: *fd, events: libc::POLLIN, revents: 0 }).collect();
                // SAFETY: массив pollfd живёт до конца вызова
                let n = unsafe { libc::poll(pfd.as_mut_ptr(), pfd.len() as libc::nfds_t, timeout) };
                if n < 0 {
                    if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    return;
                }
                if n == 0 {
                    break;
                }
                for (p, (fd, k)) in pfd.iter().zip(&fds) {
                    if p.revents & libc::POLLIN == 0 {
                        continue;
                    }
                    // SAFETY: буфер наш, длина его
                    let r = unsafe { libc::read(*fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
                    if r <= 0 {
                        continue;
                    }
                    let b = &buf[..r as usize];
                    match k {
                        0 => {
                            for (wd, name) in inotify_names(b) {
                                let Some((_, d)) = dirs.iter().find(|(w, _)| *w == wd) else { continue };
                                if file_event(d, &name) {
                                    got[0] = true;
                                }
                                // папку шаблонов создали после старта: следить и за ней
                                if beside && matches!(d, Dir::Settings(_)) && name == "templates" && !dirs.iter().any(|(_, d)| *d == Dir::Templates) {
                                    if let Some(w) = ino.as_ref().and_then(|i| add_watch(i, &templates)) {
                                        dirs.push((w, Dir::Templates));
                                    }
                                }
                            }
                        }
                        1 => got[1] = true,
                        _ => got[2] |= power_uevent(b),
                    }
                }
                if got.iter().any(|g| *g) {
                    timeout = 150;
                }
            }
            for (g, e) in got.iter().zip([Event::Files, Event::Net, Event::Power]) {
                if *g && tx.send(Msg::Watch(e)).is_err() {
                    return;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_power_supply_uevents_count() {
        assert!(power_uevent(b"change@/devices/LNXSYSTM:00/ACPI0003:00/power_supply/AC\0ACTION=change\0DEVPATH=/x\0SUBSYSTEM=power_supply\0POWER_SUPPLY_ONLINE=1\0"));
        assert!(!power_uevent(b"add@/devices/pci0000:00/usb1/1-1\0ACTION=add\0SUBSYSTEM=usb\0"));
        assert!(!power_uevent(b"SUBSYSTEM=power_supply_x\0"), "the whole field, not a prefix");
    }

    #[test]
    fn only_the_files_the_shell_reads_wake_it() {
        let s = Dir::Settings("settings.json".into());
        assert!(file_event(&s, "settings.json") && file_event(&s, "templates"));
        assert!(!file_event(&s, "settings.json.tmp") && !file_event(&s, "palette.json"));
        assert!(file_event(&Dir::Runtime, RECORD) && !file_event(&Dir::Runtime, "pipewire-0.lock"));
        // метку читает тик, только пока запись идёт или каталог не под inotify
        RUNTIME_WATCHED.store(true, Ordering::Relaxed);
        assert!(!recording_polled(false) && recording_polled(true));
        RUNTIME_WATCHED.store(false, Ordering::Relaxed);
        assert!(recording_polled(false));
        SETTINGS_WATCHED.store(true, Ordering::Relaxed);
        assert!(!settings_polled());
        SETTINGS_WATCHED.store(false, Ordering::Relaxed);
        assert!(settings_polled());
        assert!(file_event(&Dir::Templates, "foot.ini"));
        let old = Dir::Settings("yami-shell.json\0".into());
        assert!(file_event(&old, "yami-shell.json") && !file_event(&old, "templates"), "~/.config/templates is not ours");
    }

    #[test]
    fn inotify_records_are_split_with_their_names() {
        let head = std::mem::size_of::<libc::inotify_event>();
        let mut b = vec![];
        for (wd, name, len) in [(3, "settings.json", 16usize), (5, "", 0)] {
            let mut ev: libc::inotify_event = unsafe { std::mem::zeroed() };
            ev.wd = wd;
            ev.len = len as u32;
            let raw = unsafe { std::slice::from_raw_parts(&ev as *const _ as *const u8, head) };
            b.extend_from_slice(raw);
            let mut n = name.as_bytes().to_vec();
            n.resize(len, 0);
            b.extend(n);
        }
        assert_eq!(inotify_names(&b), vec![(3, "settings.json".to_string()), (5, String::new())]);
    }

    /// настоящий inotify: запись файла в каталоге будит нить, чужое имя — нет
    #[test]
    fn a_real_write_is_seen() {
        let d = std::env::temp_dir().join(format!("yarro-watch-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let ino = unsafe { OwnedFd::from_raw_fd(libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK)) };
        let wd = add_watch(&ino, &d).unwrap();
        std::fs::write(d.join("settings.json"), "{}").unwrap();
        let mut buf = vec![0u8; 4096];
        let r = unsafe { libc::read(ino.as_raw_fd(), buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        assert!(r > 0);
        let names = inotify_names(&buf[..r as usize]);
        assert!(names.iter().any(|(w, n)| *w == wd && file_event(&Dir::Settings("settings.json".into()), n)));
        let _ = std::fs::remove_dir_all(&d);
    }
}
