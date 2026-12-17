// Музыка: смена трека и пауза каждого плеера — его сигналы MPRIS на шине (PropertiesChanged, Seeked), список
// живых плееров — сигналы шины (NameOwnerChanged имён org.mpris.MediaPlayer2.*), без опроса и без дочерних процессов.
// Показан и управляется один (`App::media_pick_sync`): выбранный в шапке всплывашки, пока жив, иначе
// заигравший последним (#24: вкладка YouTube на паузе не заслоняет Spotify). Обложка скачивается
// один раз и пикселизуется под стиль. Кнопки — playerctl -p <плеер> play-pause / next / previous.

use crate::app::{App, Msg, SKind};
use calloop::channel::Sender;
use std::process::{Command, Stdio};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct MediaState {
    /// имя на шине без «org.mpris.MediaPlayer2.» (firefox.instance_1_61): для `playerctl -p`
    pub inst: String,
    pub player: String,
    pub status: String,
    pub artist: String,
    pub title: String,
    pub art: String,
    pub length: f64,
    pub pos: f64,
    pub at: Instant,
    /// с каких пор играет: из играющих показан заигравший последним
    pub played: Option<Instant>,
    /// перемешивание (None — плеер не умеет)
    pub shuffle: Option<bool>,
    /// повтор: None, Track, Playlist; пусто — плеер не умеет
    pub looping: String,
}

impl Default for MediaState {
    fn default() -> Self {
        MediaState { inst: String::new(), player: String::new(), status: String::new(), artist: String::new(), title: String::new(), art: String::new(), length: 0.0, pos: 0.0, at: Instant::now(), played: None, shuffle: None, looping: String::new() }
    }
}

impl MediaState {
    pub fn playing(&self) -> bool {
        self.status == "Playing"
    }
    /// позиция сейчас, с; пока играет — идёт сама
    pub fn now_pos(&self) -> f64 {
        let p = if self.playing() { self.pos + self.at.elapsed().as_secs_f64() } else { self.pos };
        if self.length > 0.0 {
            p.min(self.length)
        } else {
            p
        }
    }
}

pub fn viz_wanted(on: bool) {
    crate::audio::viz_wanted(on);
}

/// команда плееру inst (play-pause, next, position 12.5…) в своей нити; пустой — тому, кого выберет playerctl
fn playerctl(inst: &str, args: Vec<String>) {
    let mut c = Command::new("playerctl");
    if !inst.is_empty() {
        c.args(["-p", inst]);
    }
    c.args(args).stdout(Stdio::null()).stderr(Stdio::null());
    std::thread::spawn(move || {
        let _ = c.status();
    });
}

pub fn ctl(inst: &str, cmd: &str) {
    playerctl(inst, vec![cmd.into()]);
}

/// перемотать на позицию, с (плеер без CanSeek просто не послушается)
pub fn seek(inst: &str, secs: f64) {
    playerctl(inst, vec!["position".into(), format!("{:.2}", secs.max(0.0))]);
}

const MPRIS: &str = "org.mpris.MediaPlayer2.";

/// повтор по кругу: нет → весь список → один трек → нет
pub fn next_loop(cur: &str) -> &'static str {
    match cur {
        "None" => "Playlist",
        "Playlist" => "Track",
        _ => "None",
    }
}

/// живые плееры по шине: сразу и при каждом приходе или уходе (NameOwnerChanged их имён); соединение
/// своё, нить спит на сокете — простоя не стоит. Шины нет — список ведёт сам playerctl (пустая строка)
fn watch_players(tx: Sender<Msg>) {
    use zbus::blocking::{fdo::DBusProxy, Connection, MessageIterator};
    let Ok(c) = Connection::session() else { return };
    let list = |c: &Connection| -> Vec<String> {
        DBusProxy::new(c).ok().and_then(|p| p.list_names().ok()).unwrap_or_default().iter().filter_map(|n| n.as_str().strip_prefix(MPRIS).map(String::from)).collect()
    };
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")
        .and_then(|b| b.interface("org.freedesktop.DBus"))
        .and_then(|b| b.member("NameOwnerChanged"))
        .and_then(|b| b.arg0ns(MPRIS.trim_end_matches('.')));
    let Ok(rule) = rule.map(|b| b.build()) else { return };
    let Ok(it) = MessageIterator::for_match_rule(rule, &c, Some(16)) else { return };
    let mut known = list(&c);
    let _ = tx.send(Msg::Players(known.clone()));
    for m in it {
        if m.is_err() {
            continue;
        }
        let now = list(&c);
        // пришедший плеер показан сразу, даже на паузе и без единого сигнала
        for inst in now.iter().filter(|n| !known.contains(n)) {
            if let Some(st) = read_state(&c, inst) {
                let _ = tx.send(Msg::Media(st));
            }
        }
        if tx.send(Msg::Players(now.clone())).is_err() {
            return;
        }
        known = now;
    }
}

const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";

/// строка плеера из его свойств (Properties.GetAll интерфейса Player), как раньше её печатал playerctl
fn state_from(inst: &str, props: &std::collections::HashMap<String, zbus::zvariant::OwnedValue>) -> MediaState {
    use zbus::zvariant::OwnedValue;
    let text = |v: Option<&OwnedValue>| v.and_then(|v| String::try_from(v.try_clone().ok()?).ok()).unwrap_or_default();
    let micros = |v: Option<&OwnedValue>| v.and_then(|v| i64::try_from(v).ok().or_else(|| u64::try_from(v).ok().map(|u| u as i64))).unwrap_or(0) as f64 / 1e6;
    let meta: std::collections::HashMap<String, OwnedValue> = props.get("Metadata").and_then(|v| v.try_clone().ok()).and_then(|v| v.try_into().ok()).unwrap_or_default();
    let artist = meta
        .get("xesam:artist")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Vec::<String>::try_from(v).ok())
        .map(|a| a.join(", "))
        .unwrap_or_else(|| text(meta.get("xesam:artist")));
    MediaState {
        inst: inst.into(),
        player: inst.split('.').next().unwrap_or(inst).into(),
        status: text(props.get("PlaybackStatus")),
        artist,
        title: text(meta.get("xesam:title")),
        art: text(meta.get("mpris:artUrl")),
        length: micros(meta.get("mpris:length")),
        pos: micros(props.get("Position")),
        at: Instant::now(),
        played: None,
        shuffle: props.get("Shuffle").and_then(|v| bool::try_from(v).ok()),
        looping: text(props.get("LoopStatus")),
    }
}

fn read_state(c: &zbus::blocking::Connection, inst: &str) -> Option<MediaState> {
    let dest = format!("{MPRIS}{inst}");
    let reply = c.call_method(Some(dest.as_str()), MPRIS_PATH, Some("org.freedesktop.DBus.Properties"), "GetAll", &(PLAYER_IFACE,)).ok()?;
    let props: std::collections::HashMap<String, zbus::zvariant::OwnedValue> = reply.body().deserialize().ok()?;
    Some(state_from(inst, &props))
}

/// плееры на шине: уникальное имя → имя без «org.mpris.MediaPlayer2.»
fn owners(c: &zbus::blocking::Connection) -> std::collections::HashMap<String, String> {
    use zbus::blocking::fdo::DBusProxy;
    let Ok(p) = DBusProxy::new(c) else { return Default::default() };
    let names = p.list_names().unwrap_or_default();
    names
        .iter()
        .filter_map(|n| {
            let inst = n.as_str().strip_prefix(MPRIS)?;
            let owner = p.get_name_owner(zbus::names::BusName::try_from(n.as_str()).ok()?).ok()?;
            Some((owner.to_string(), inst.to_string()))
        })
        .collect()
}

/// смена трека, паузы, перемотка — сигналы плееров на пути /org/mpris/MediaPlayer2 (PropertiesChanged,
/// Seeked), прямо с шины: без постоянного дочернего playerctl. Новые плееры — каждый раз, когда
/// меняется их список (NameOwnerChanged), так и пауза без сигналов видна сразу
fn follow(tx: Sender<Msg>) {
    use zbus::blocking::{Connection, MessageIterator};
    let Ok(c) = Connection::session() else { return };
    let Ok(rule) = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).path(MPRIS_PATH).map(|b| b.build()) else { return };
    let Ok(it) = MessageIterator::for_match_rule(rule, &c, Some(64)) else { return };
    let mut who = owners(&c);
    for inst in who.values() {
        if let Some(m) = read_state(&c, inst) {
            let _ = tx.send(Msg::Media(m));
        }
    }
    for m in it {
        let Ok(m) = m else { continue };
        let hdr = m.header();
        let iface = hdr.interface().map(|i| i.as_str().to_string()).unwrap_or_default();
        let member = hdr.member().map(|i| i.as_str().to_string()).unwrap_or_default();
        let ours = match member.as_str() {
            "PropertiesChanged" => m.body().deserialize::<(String, std::collections::HashMap<String, zbus::zvariant::OwnedValue>, Vec<String>)>().is_ok_and(|(i, ..)| i == PLAYER_IFACE),
            "Seeked" => iface == PLAYER_IFACE,
            _ => false,
        };
        let Some(sender) = hdr.sender().map(|s| s.to_string()) else { continue };
        if !ours {
            continue;
        }
        if !who.contains_key(&sender) {
            who = owners(&c);
        }
        let Some(inst) = who.get(&sender) else { continue };
        if let Some(st) = read_state(&c, inst) {
            if tx.send(Msg::Media(st)).is_err() {
                return;
            }
        }
    }
}

pub fn spawn(tx: Sender<Msg>) {
    let t = tx.clone();
    std::thread::Builder::new().name("mpris".into()).spawn(move || watch_players(t)).ok();
    std::thread::Builder::new().name("media".into()).spawn(move || follow(tx)).ok();
}

/// обложка: файл или ссылка → 64×64 клетками по 2 px
/// net: обложки по сети разрешены (агенты → «обложки из сети»)
pub fn fetch_art(url: String, net: bool, tx: Sender<Msg>) {
    std::thread::spawn(move || {
        let data = if let Some(p) = url.strip_prefix("file://") {
            // путь даёт плеер: только обычный файл и не больше потолка (не /dev/zero)
            crate::icons::uri_path(&url).or_else(|| Some(p.into())).and_then(|p| yarro_px::paths::read_capped(&p, crate::icons::MAX_FILE))
        } else if net && (url.starts_with("https://") || url.starts_with("http://")) {
            // только http(s) и при переадресации, размер с потолком, без чужих конфигов curl (-q)
            let max = crate::icons::MAX_FILE.to_string();
            Command::new("curl")
                .args(["-q", "-sfL", "--max-time", "8", "--max-redirs", "3", "--proto", "=http,https", "--proto-redir", "=https", "--max-filesize", &max, "--", &url])
                .output()
                .ok()
                // a timeout or a cut connection leaves part of the picture on stdout: only a finished download counts
                .filter(|o| o.status.success())
                .map(|o| o.stdout)
                .filter(|d| !d.is_empty() && d.len() as u64 <= crate::icons::MAX_FILE)
        } else {
            None
        };
        let img = data.and_then(|d| crate::icons::decode(&d, crate::icons::MAX_DECODE)).map(|i| {
            let small = image::imageops::resize(&i.to_rgba8(), 32, 32, image::imageops::FilterType::Triangle);
            let big = image::imageops::resize(&small, 64, 64, image::imageops::FilterType::Nearest);
            crate::icons::from_rgba(&big)
        });
        let _ = tx.send(Msg::Art(url, img));
    });
}

/// новая строка плеера: «заиграл» — переход в Playing (не каждая смена трека); пауза метку не
/// стирает, иначе бар перепрыгнул бы на другой играющий и следующая play/pause ушла бы ему. true — заиграл
fn mark_played(old: Option<&MediaState>, m: &mut MediaState, now: Instant) -> bool {
    let started = m.playing() && !old.is_some_and(|o| o.playing());
    m.played = if started { Some(now) } else { old.and_then(|o| o.played) };
    started
}

/// кого показывать: выбранного руками, пока он жив; иначе того, кто заиграл последним; иначе
/// обновлённого последним
fn pick<'a>(ps: &'a [MediaState], picked: &str) -> Option<&'a MediaState> {
    ps.iter()
        .find(|p| !picked.is_empty() && p.inst == picked)
        .or_else(|| ps.iter().filter(|p| p.played.is_some()).max_by_key(|p| p.played))
        .or_else(|| ps.iter().max_by_key(|p| p.at))
}

impl App {
    /// строка плеера из playerctl: пустой inst — плееров не осталось
    pub fn media_got(&mut self, mut m: MediaState) {
        let ps = &mut self.st.players;
        if m.inst.is_empty() {
            ps.clear();
        } else {
            let old = ps.iter().position(|p| p.inst == m.inst);
            // заиграл другой плеер — ручной выбор отпускаем: показан тот, кого только что включили
            if mark_played(old.map(|i| &ps[i]), &mut m, Instant::now()) && m.inst != self.st.media_pick {
                self.st.media_pick.clear();
            }
            match old {
                Some(i) => ps[i] = m,
                None => ps.push(m),
            }
        }
        self.media_pick_sync();
    }

    /// список живых плееров с шины: ушедшие забываются (playerctl об уходе не всегда скажет)
    pub fn media_players(&mut self, live: Vec<String>) {
        self.st.players.retain(|p| live.contains(&p.inst));
        self.media_pick_sync();
    }

    /// следующий (d = 1) или прошлый (-1) плеер — выбран, пока жив (шапка всплывашки, `msg media player`)
    pub fn media_step(&mut self, d: i32) {
        let ps = &self.st.players;
        if ps.len() < 2 {
            return;
        }
        let n = ps.len() as i32;
        let i = ps.iter().position(|p| p.inst == self.st.media.inst).unwrap_or(0) as i32;
        self.st.media_pick = ps[(i + d).rem_euclid(n) as usize].inst.clone();
        self.media_pick_sync();
    }

    /// перемешивание и повтор (BN3): команда плееру и сразу в показанное — следующая строка playerctl подтвердит
    pub fn media_shuffle(&mut self) {
        let on = !self.st.media.shuffle.unwrap_or(false);
        playerctl(&self.st.media.inst, vec!["shuffle".into(), if on { "On" } else { "Off" }.into()]);
        self.st.media.shuffle = Some(on);
        self.dirty(&SKind::Popup);
    }
    pub fn media_loop(&mut self) {
        let next = next_loop(&self.st.media.looping);
        playerctl(&self.st.media.inst, vec!["loop".into(), next.into()]);
        self.st.media.looping = next.into();
        self.dirty(&SKind::Popup);
    }

    /// команда показанному плееру: кнопки, бар, медиаклавиши (`msg media …`)
    pub fn media_ctl(&self, cmd: &str) {
        ctl(&self.st.media.inst, cmd);
    }

    /// показать того, кого выбирает `pick` (ушедший выбранный забывается)
    pub fn media_pick_sync(&mut self) {
        let ps = &self.st.players;
        if !ps.iter().any(|p| p.inst == self.st.media_pick) {
            self.st.media_pick.clear();
        }
        let cur = pick(ps, &self.st.media_pick).cloned().unwrap_or_default();
        if !cur.art.is_empty() && !self.st.art.contains_key(&cur.art) {
            // обложки прошлых треков не копим: за долгий вечер с плеером их были бы тысячи
            if self.st.art.len() >= 8 {
                let keep = self.st.media.art.clone();
                self.st.art.retain(|k, _| *k == keep);
            }
            self.st.art.insert(cur.art.clone(), None);
            fetch_art(cur.art.clone(), self.st.set.media_art_net, self.tx.clone());
        }
        self.st.media = cur;
        self.lyrics_want();
        self.viz_sync();
        self.dirty_where(|k| matches!(k, SKind::Bar | SKind::Popup | SKind::Widget(_)));
    }

    /// эквалайзер где-то виден: захвату звука (parec) есть для кого работать
    pub fn media_visible(&self) -> bool {
        self.st.set.viz_placed() || crate::popups::shows_viz(&self.st)
    }

    /// захват звука для эквалайзера — пока тот где-то виден и музыка играет
    pub fn viz_sync(&self) {
        viz_wanted(self.media_visible() && self.st.media.playing());
    }

    /// вид всплывашки музыки — следующий по кругу (кнопка в её шапке)
    pub fn media_view_next(&mut self) {
        let s = &mut self.st.set;
        s.media_view = crate::settings::cycle(crate::config::MEDIA_VIEWS, &s.media_view).into();
        self.media_sync();
    }

    /// вид или эквалайзер поменялись: текст — если теперь нужен, захват звука — если эквалайзер виден
    pub fn media_sync(&mut self) {
        self.lyrics_want();
        self.viz_sync();
        self.dirty_where(|k| matches!(k, SKind::Popup | SKind::Bar));
    }

    /// текст песни нужен (всплывашка музыки открыта в виде с текстом) и ещё не искался для этого трека
    pub fn lyrics_want(&mut self) {
        if !self.st.popup_is("media") || !matches!(self.st.set.media_view.as_str(), "lyrics" | "both") || self.st.media.title.is_empty() {
            return;
        }
        let k = crate::lyrics::key(&self.st.media);
        if self.st.lyrics.key == k {
            return;
        }
        self.st.lyrics = crate::lyrics::Lyrics { key: k, ..Default::default() };
        crate::lyrics::fetch(&self.st.media, self.st.set.lyrics_net, self.tx.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_goes_round() {
        assert_eq!((next_loop("None"), next_loop("Playlist"), next_loop("Track"), next_loop("")), ("Playlist", "Track", "None", "None"));
    }
    use std::time::Duration;

    fn pl(inst: &str, status: &str) -> MediaState {
        MediaState { inst: inst.into(), status: status.into(), ..Default::default() }
    }
    // строка playerctl: как media_got, без App
    fn got(ps: &mut Vec<MediaState>, picked: &mut String, mut m: MediaState, now: Instant) {
        let old = ps.iter().position(|p| p.inst == m.inst);
        if mark_played(old.map(|i| &ps[i]), &mut m, now) && m.inst != *picked {
            picked.clear();
        }
        match old {
            Some(i) => ps[i] = m,
            None => ps.push(m),
        }
    }
    fn shown(ps: &[MediaState], picked: &str) -> String {
        pick(ps, picked).map(|p| p.inst.clone()).unwrap_or_default()
    }

    #[test]
    fn follows_the_last_to_start_and_keeps_it_paused() {
        let t = Instant::now();
        let (mut ps, mut picked) = (vec![], String::new());
        got(&mut ps, &mut picked, pl("spotify", "Playing"), t);
        got(&mut ps, &mut picked, pl("firefox", "Paused"), t + Duration::from_secs(1));
        assert_eq!(shown(&ps, &picked), "spotify", "a paused tab does not take over");
        got(&mut ps, &mut picked, pl("firefox", "Playing"), t + Duration::from_secs(2));
        assert_eq!(shown(&ps, &picked), "firefox", "the one started last");
        got(&mut ps, &mut picked, pl("firefox", "Paused"), t + Duration::from_secs(3));
        assert_eq!(shown(&ps, &picked), "firefox", "paused, it stays: play-pause resumes it");
        got(&mut ps, &mut picked, pl("spotify", "Playing"), t + Duration::from_secs(4));
        assert_eq!(shown(&ps, &picked), "firefox", "a new track of a player still playing is no start");
    }

    #[test]
    fn a_pick_lasts_until_another_starts() {
        let t = Instant::now();
        let (mut ps, mut picked) = (vec![], String::new());
        got(&mut ps, &mut picked, pl("spotify", "Playing"), t);
        got(&mut ps, &mut picked, pl("firefox", "Playing"), t + Duration::from_secs(1));
        picked = "spotify".into();
        assert_eq!(shown(&ps, &picked), "spotify");
        got(&mut ps, &mut picked, pl("firefox", "Paused"), t + Duration::from_secs(2));
        got(&mut ps, &mut picked, pl("firefox", "Playing"), t + Duration::from_secs(3));
        assert_eq!(shown(&ps, &picked), "firefox", "started again: shown");
        assert!(picked.is_empty());
        assert_eq!(shown(&[], ""), "");
    }
}

/// The music code against a private bus: a fake MPRIS player is on the bus, the shell's two threads (the list of players by D-Bus, the
/// state by `playerctl -a -F`) must report it with the title and the status the player gave. Needs `dbus-daemon` and `playerctl`;
/// skips with a note when either is missing. Same shape as the notification and tray tests in dbus.rs.
#[cfg(test)]
mod bus_tests {
    use super::*;
    use std::collections::HashMap;
    use std::process::{Command as Cmd, Stdio as Sio};
    use zbus::zvariant::{OwnedValue, Value};

    struct Root;
    #[zbus::interface(name = "org.mpris.MediaPlayer2")]
    impl Root {
        #[zbus(property)]
        fn identity(&self) -> String {
            "Fake Player".into()
        }
        #[zbus(property)]
        fn can_quit(&self) -> bool {
            false
        }
        #[zbus(property)]
        fn can_raise(&self) -> bool {
            false
        }
        #[zbus(property)]
        fn has_track_list(&self) -> bool {
            false
        }
    }

    struct Player;
    #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
    impl Player {
        #[zbus(property)]
        fn playback_status(&self) -> String {
            "Playing".into()
        }
        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, OwnedValue> {
            let mut m = HashMap::new();
            m.insert("xesam:title".to_string(), Value::from("Test Song").try_into().unwrap());
            m.insert("xesam:artist".to_string(), Value::from(vec!["Test Artist".to_string()]).try_into().unwrap());
            m.insert("mpris:length".to_string(), Value::from(215_000_000i64).try_into().unwrap());
            m.insert("mpris:trackid".to_string(), Value::from(zbus::zvariant::ObjectPath::try_from("/test/track/1").unwrap()).try_into().unwrap());
            m
        }
        #[zbus(property)]
        fn position(&self) -> i64 {
            30_000_000
        }
        #[zbus(property)]
        fn can_control(&self) -> bool {
            true
        }
        #[zbus(property)]
        fn can_play(&self) -> bool {
            true
        }
        #[zbus(property)]
        fn can_pause(&self) -> bool {
            true
        }
        #[zbus(property)]
        fn can_go_next(&self) -> bool {
            true
        }
        #[zbus(property)]
        fn can_go_previous(&self) -> bool {
            true
        }
        #[zbus(property)]
        fn can_seek(&self) -> bool {
            true
        }
    }

    #[test]
    fn a_player_on_a_private_bus_is_listed_and_its_track_is_read() {
        let Ok(mut bus) = Cmd::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Sio::piped()).stderr(Sio::null()).spawn() else {
            eprintln!("no dbus-daemon: the private-bus music test is skipped");
            return;
        };
        use std::io::BufRead;
        let mut addr = String::new();
        std::io::BufReader::new(bus.stdout.take().unwrap()).read_line(&mut addr).unwrap();
        let st = Cmd::new(std::env::current_exe().unwrap())
            .args(["--exact", "media::bus_tests::inner_music_over_the_bus", "--ignored", "--nocapture", "--test-threads=1"])
            .env("DBUS_SESSION_BUS_ADDRESS", addr.trim())
            .status()
            .unwrap();
        let _ = bus.kill();
        let _ = bus.wait();
        assert!(st.success(), "the inner music test failed (run it by hand against a private bus: cargo test inner_music -- --ignored)");
    }

    #[test]
    #[ignore]
    fn inner_music_over_the_bus() {
        // the player first, so that the shell finds it both by the list and by its first read
        let c = zbus::blocking::Connection::session().expect("session bus");
        c.object_server().at("/org/mpris/MediaPlayer2", Root).unwrap();
        c.object_server().at("/org/mpris/MediaPlayer2", Player).unwrap();
        c.request_name("org.mpris.MediaPlayer2.fake").unwrap();
        let (tx, rx) = calloop::channel::channel::<Msg>();
        spawn(tx);
        let mut ev: calloop::EventLoop<'static, Vec<Msg>> = calloop::EventLoop::try_new().unwrap();
        ev.handle().insert_source(rx, |e, _, out: &mut Vec<Msg>| {
            if let calloop::channel::Event::Msg(m) = e {
                out.push(m);
            }
        }).unwrap();
        let mut got: Vec<Msg> = vec![];
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let have = |g: &[Msg]| g.iter().any(|m| matches!(m, Msg::Players(l) if l.iter().any(|p| p == "fake"))) && g.iter().any(|m| matches!(m, Msg::Media(s) if s.title == "Test Song"));
        while !have(&got) && std::time::Instant::now() < end {
            ev.dispatch(Some(std::time::Duration::from_millis(100)), &mut got).unwrap();
        }
        assert!(got.iter().any(|m| matches!(m, Msg::Players(l) if l.iter().any(|p| p == "fake"))), "the player is not in the list of players");
        let s = got.iter().find_map(|m| if let Msg::Media(s) = m { (s.title == "Test Song").then_some(s) } else { None }).expect("no media state with the track arrived");
        assert_eq!((s.inst.as_str(), s.status.as_str(), s.artist.as_str()), ("fake", "Playing", "Test Artist"));
        assert!((s.length - 215.0).abs() < 0.01, "length in seconds: {}", s.length);
        assert!((s.pos - 30.0).abs() < 0.01, "position in seconds: {}", s.pos);
        assert_eq!(s.player, "fake");
    }
}
