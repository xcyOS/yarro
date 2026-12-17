// События звукового сервера без `pactl subscribe`: свой клиент родного протокола PulseAudio
// (его же говорит pipewire-pulse). Только три команды: AUTH, SET_CLIENT_NAME, SUBSCRIBE, дальше
// сервер сам шлёт SUBSCRIBE_EVENT. Ни одного резидентного процесса pactl на всю сессию.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

const CMD_ERROR: u32 = 0;
const CMD_REPLY: u32 = 2;
const CMD_AUTH: u32 = 8;
const CMD_SET_CLIENT_NAME: u32 = 9;
const CMD_SUBSCRIBE: u32 = 35;
const CMD_SUBSCRIBE_EVENT: u32 = 66;
/// версия протокола без флагов SHM/memfd: память нам не нужна, только события
const VERSION: u32 = 32;
const COMMAND_CHANNEL: u32 = u32::MAX;
/// sink, source, sink-input, source-output, server, card
const MASK: u32 = 0x0001 | 0x0002 | 0x0004 | 0x0008 | 0x0080 | 0x0200;
/// больше пакет события не бывает; всё длиннее — не наш сервер
const MAX_PACKET: u32 = 1 << 20;

/// что сменилось: объект (pa_subscription_event_type & 0x0F) и его номер
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub facility: u32,
    pub index: u32,
}

pub const SINK: u32 = 0;
pub const SOURCE: u32 = 1;
pub const SINK_INPUT: u32 = 2;
pub const SOURCE_OUTPUT: u32 = 3;
pub const SERVER: u32 = 7;
pub const CARD: u32 = 9;

pub struct Sub {
    s: UnixStream,
}

/// сокет сервера: PULSE_SERVER (только unix:), иначе $XDG_RUNTIME_DIR/pulse/native
fn socket() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("PULSE_SERVER") {
        return v.split_whitespace().find_map(|a| a.strip_prefix("unix:")).map(PathBuf::from);
    }
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("pulse/native"))
}

/// печенье PulseAudio; pipewire-pulse его не проверяет, тогда сойдут нули
fn cookie() -> Vec<u8> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let cfg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home.as_ref().map(|h| h.join(".config")));
    let tries = [
        std::env::var_os("PULSE_COOKIE").map(PathBuf::from),
        cfg.map(|c| c.join("pulse/cookie")),
        home.map(|h| h.join(".pulse-cookie")),
    ];
    for p in tries.into_iter().flatten() {
        if let Ok(mut f) = std::fs::File::open(&p) {
            let mut c = vec![0u8; 256];
            if f.read_exact(&mut c).is_ok() {
                return c;
            }
        }
    }
    vec![0u8; 256]
}

#[derive(Default)]
struct Tags(Vec<u8>);

impl Tags {
    fn u32(mut self, v: u32) -> Self {
        self.0.push(b'L');
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn bytes(mut self, b: &[u8]) -> Self {
        self.0.push(b'x');
        self.0.extend_from_slice(&(b.len() as u32).to_be_bytes());
        self.0.extend_from_slice(b);
        self
    }
    fn string(&mut self, s: &str) {
        self.0.push(b't');
        self.0.extend_from_slice(s.as_bytes());
        self.0.push(0);
    }
    /// proplist из одной пары: ключ, длина, значение с нулём, конец списка
    fn prop(mut self, k: &str, v: &str) -> Self {
        self.0.push(b'P');
        self.string(k);
        let mut val = v.as_bytes().to_vec();
        val.push(0);
        self = self.u32(val.len() as u32).bytes(&val);
        self.0.push(b'N');
        self
    }
}

fn packet(t: Tags) -> Vec<u8> {
    let mut p = Vec::with_capacity(20 + t.0.len());
    for w in [t.0.len() as u32, COMMAND_CHANNEL, 0, 0, 0] {
        p.extend_from_slice(&w.to_be_bytes());
    }
    p.extend_from_slice(&t.0);
    p
}

/// u32 тега 'L' с начала `b`; None — пакет не тот, что мы ждём
fn take_u32(b: &mut &[u8]) -> Option<u32> {
    let (&[b'L', a, c, d, e], rest) = b.split_first_chunk::<5>()? else { return None };
    *b = rest;
    Some(u32::from_be_bytes([a, c, d, e]))
}

/// событие из тела команды сервера: [cmd, tag, event, index]; иное — None
pub fn parse_event(mut body: &[u8]) -> Option<Event> {
    let cmd = take_u32(&mut body)?;
    let _tag = take_u32(&mut body)?;
    if cmd != CMD_SUBSCRIBE_EVENT {
        return None;
    }
    let ev = take_u32(&mut body)?;
    let index = take_u32(&mut body)?;
    Some(Event { facility: ev & 0x0F, index })
}

impl Sub {
    pub fn connect() -> io::Result<Sub> {
        let path = socket().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no pulse socket"))?;
        let s = UnixStream::connect(path)?;
        // ответ на рукопожатие не дольше 3 с: зависший сервер не должен держать нить звука
        s.set_read_timeout(Some(Duration::from_secs(3)))?;
        s.set_write_timeout(Some(Duration::from_secs(3)))?;
        let mut sub = Sub { s };
        sub.call(Tags::default().u32(CMD_AUTH).u32(1).u32(VERSION).bytes(&cookie()))?;
        sub.call(Tags::default().u32(CMD_SET_CLIENT_NAME).u32(2).prop("application.name", "yarro"))?;
        sub.call(Tags::default().u32(CMD_SUBSCRIBE).u32(3).u32(MASK))?;
        sub.s.set_read_timeout(None)?;
        Ok(sub)
    }

    fn call(&mut self, t: Tags) -> io::Result<()> {
        self.s.write_all(&packet(t))?;
        loop {
            let body = self.read_packet()?;
            let mut b = body.as_slice();
            match take_u32(&mut b) {
                Some(CMD_REPLY) => return Ok(()),
                Some(CMD_ERROR) => return Err(io::Error::new(io::ErrorKind::PermissionDenied, "pulse refused")),
                // событие могло прийти раньше ответа; до подписки их нет, но не путаться
                _ => continue,
            }
        }
    }

    fn read_packet(&mut self) -> io::Result<Vec<u8>> {
        let mut h = [0u8; 20];
        self.s.read_exact(&mut h)?;
        let len = u32::from_be_bytes([h[0], h[1], h[2], h[3]]);
        if len > MAX_PACKET {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "pulse packet too large"));
        }
        let mut body = vec![0u8; len as usize];
        self.s.read_exact(&mut body)?;
        Ok(body)
    }

    /// следующее событие; ошибка — сервер ушёл
    pub fn next(&mut self) -> io::Result<Event> {
        loop {
            let body = self.read_packet()?;
            if let Some(e) = parse_event(&body) {
                return Ok(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subscribe_event_packet_parses() {
        let t = Tags::default().u32(CMD_SUBSCRIBE_EVENT).u32(u32::MAX).u32(0x0010 | SINK_INPUT).u32(58);
        assert_eq!(parse_event(&t.0), Some(Event { facility: SINK_INPUT, index: 58 }));
        let reply = Tags::default().u32(CMD_REPLY).u32(3);
        assert_eq!(parse_event(&reply.0), None);
        assert_eq!(parse_event(&[b'L', 0, 0]), None);
    }

    #[test]
    fn the_handshake_packets_have_the_wire_layout() {
        let p = packet(Tags::default().u32(CMD_SUBSCRIBE).u32(3).u32(MASK));
        assert_eq!(&p[0..4], &15u32.to_be_bytes());
        assert_eq!(&p[4..8], &u32::MAX.to_be_bytes());
        assert_eq!(p.len(), 35);
        let n = Tags::default().prop("application.name", "yarro");
        // P; t "application.name\0"; L len; x len "yarro\0"; N
        assert_eq!(n.0.len(), 1 + 18 + 5 + 11 + 1);
        assert_eq!(*n.0.last().unwrap(), b'N');
    }

    /// с живым сервером (pulseaudio или pipewire-pulse): громкость выхода → событие sink.
    /// Без сервера тест молчит: в песочнице сборки звука нет
    #[test]
    fn a_live_server_reports_a_volume_change() {
        let Ok(mut sub) = Sub::connect() else {
            eprintln!("skip: no pulse server");
            return;
        };
        let ok = std::process::Command::new("pactl").args(["set-sink-volume", "@DEFAULT_SINK@", "+1%"]).status().map(|s| s.success()).unwrap_or(false);
        if !ok {
            eprintln!("skip: no sink");
            return;
        }
        sub.s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let e = sub.next().expect("an event within 5 s");
        assert_eq!(e.facility, SINK);
    }
}
