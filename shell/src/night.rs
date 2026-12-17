// Ночной свет: вечером цвета теплее через wlsunset (wlr-gamma-control, он у niri есть). От заката
// до восхода по координатам или по часам, если координат нет. Процесс принадлежит шеллу и
// умирает вместе с ним. Модуль бара `night` показывает и переключает.
// i18n: inline pairs

use crate::app::{App, SKind};
use std::process::{Child, Command, Stdio};

#[derive(Default)]
pub struct Night {
    /// работал при последней проверке (по этому рисует бар, обновляет tick)
    pub on: bool,
    child: Option<Child>,
    args: Vec<String>,
    /// место по часовому поясу уже спрашивают (locate.rs): не запускать вторую нить
    locating: bool,
}

impl Night {
    pub fn running(&mut self) -> bool {
        match &mut self.child {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => false,
        }
    }
    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            // wlsunset сам возвращает гамму, когда завершается
            unsafe { libc::kill(c.id() as i32, libc::SIGTERM) };
            let _ = c.wait();
        }
    }
}

impl Drop for Night {
    fn drop(&mut self) {
        self.stop();
    }
}

/// «55.75, 37.62», «55.75 37.62», «55.75 ,37.62» → (широта, долгота)
pub fn geo(s: &str) -> Option<(f64, f64)> {
    let mut it = s.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|x| !x.is_empty());
    let (a, b) = (it.next()?, it.next()?);
    if it.next().is_some() {
        return None;
    }
    let (lat, lon) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lat, lon))
}

/// аргументы wlsunset по настройкам
pub fn args(set: &crate::config::Settings) -> Vec<String> {
    // auto: координаты из locate.rs (часовой пояс системы); пока их нет — по часам
    let place = if crate::locate::is_auto(&set.night_geo) { crate::locate::cached().map(|(la, lo, _)| (la, lo)) } else { geo(&set.night_geo) };
    yarro_px::night::args(set.num("night_temp"), set.night_always, place, set.num("night_on_h"), set.num("night_off_h"))
}

/// Under syndr the compositor is the night light (its gamma LUT, no wlsunset): the switch tells it, through
/// `xcy nightlight` where xcyOS has one (its settings are the single record), else straight through syndr's settings
pub fn native() -> bool {
    crate::syndr::active()
}

/// can the night light run here at all
fn available() -> bool {
    native() || crate::doctor::which("wlsunset")
}

/// the commands that put these settings into effect under syndr (pure): `xcy nightlight` verbs, or syndr's
/// night_light settings when there is no xcy
pub fn native_plan(on: bool, always: bool, temp: i32, by_sun: bool, on_h: i32, off_h: i32, have_xcy: bool) -> Vec<Vec<String>> {
    let temp = temp.clamp(2500, 6000);
    let h = |x: i32| format!("{:02}:00", x.clamp(0, 23));
    let v = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    if have_xcy {
        let mode = match (on, always, by_sun) {
            (false, _, _) => "off",
            (true, true, _) => "on",
            (true, false, true) => "auto",
            (true, false, false) => "manual",
        };
        let mut c = vec![v(&["xcy", "nightlight", "temp", &temp.to_string()])];
        if mode == "manual" {
            c.push(v(&["xcy", "nightlight", "sunset", &h(on_h)]));
            c.push(v(&["xcy", "nightlight", "sunrise", &h(off_h)]));
        }
        c.push(v(&["xcy", "nightlight", mode]));
        return c;
    }
    let (start, end) = if always { ("00:00".to_string(), "00:00".to_string()) } else { (h(on_h), h(off_h)) };
    vec![v(&["syndr", "msg", "settings", "apply", &format!("night_light.enabled={on}"), &format!("night_light.temperature={temp}"), &format!("night_light.start={start}"), &format!("night_light.end={end}")])]
}

impl App {
    /// under syndr: hand the settings over, once per change, off the UI thread
    fn night_native_sync(&mut self) {
        let s = &self.st.set;
        let plan = native_plan(s.night, s.night_always, s.num("night_temp"), crate::locate::is_auto(&s.night_geo), s.num("night_on_h"), s.num("night_off_h"), crate::doctor::which("xcy"));
        let key: Vec<String> = plan.iter().map(|c| c.join(" ")).collect();
        if self.st.night.args == key {
            return;
        }
        self.st.night.stop();
        self.st.night.args = key;
        self.st.night.on = s.night;
        self.dirty(&SKind::Bar);
        std::thread::spawn(move || {
            for c in plan {
                let ok = Command::new(&c[0]).args(&c[1..]).stdin(Stdio::null()).stdout(Stdio::null()).status().is_ok_and(|st| st.success());
                if !ok {
                    eprintln!("yarrod: night light: `{}` failed", c.join(" "));
                    return;
                }
            }
        });
    }

    pub fn night_sync(&mut self) {
        if native() {
            self.night_native_sync();
            return;
        }
        let s = &self.st.set;
        if !s.night || !crate::doctor::which("wlsunset") {
            if self.st.night.on {
                self.st.night.stop();
                self.st.night.on = false;
                self.dirty(&SKind::Bar);
            }
            return;
        }
        // «auto» и места ещё нет — узнать в фоне и перечитать настройки, когда узнали
        if crate::locate::is_auto(&s.night_geo) && crate::locate::cached().is_none() && !self.st.night.locating {
            self.st.night.locating = true;
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                if crate::locate::resolve().is_ok() {
                    let _ = tx.send(crate::app::Msg::Ipc("reload".into()));
                }
            });
        }
        let s = &self.st.set;
        let a = args(s);
        if self.st.night.running() && self.st.night.args == a {
            return;
        }
        self.st.night.stop();
        let mut cmd = Command::new("wlsunset");
        cmd.args(&a).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        self.st.night.child = crate::proc::owned(&mut cmd).spawn().ok();
        self.st.night.on = self.st.night.child.is_some();
        self.st.night.args = a;
        self.dirty(&SKind::Bar);
    }

    /// `yarro night on|off|toggle|always|schedule|temp K`: то же, что в настройках; сохраняется в shell.json
    pub fn night_cmd(&mut self, arg: &str) {
        if !available() {
            self.toast_note("ночной свет", "нужен wlsunset: поставь его из своего дистрибутива");
            return;
        }
        let s = &mut self.st.set;
        match arg.split_once(' ').unwrap_or((arg, "")) {
            ("on", _) => s.night = true,
            ("off", _) => s.night = false,
            ("toggle", _) => s.night = !s.night,
            // «always» включает сразу: на команду, которая молча ничего не меняет, не похоже
            ("always", _) => {
                s.night = true;
                s.night_always = true;
            }
            ("schedule", _) => s.night_always = false,
            ("temp", k) => match k.trim().parse::<i32>() {
                Ok(k) => s.night_temp = k.clamp(2500, 6000) / 250 * 250,
                Err(_) => return,
            },
            _ => return,
        }
        self.settings_changed();
        self.save_now();
    }

    /// правая кнопка на луне: следующая температура из набора (тёплый вечер → очень тёплый → мягкий), и включить
    pub fn night_preset(&mut self) {
        if !available() {
            self.toast_note("ночной свет", "нужен wlsunset: поставь его из своего дистрибутива");
            return;
        }
        self.st.set.night = true;
        self.st.set.night_temp = next_temp(self.st.set.night_temp);
        self.settings_changed();
        self.toast_note("ночной свет", &crate::tf!("{} К", "{} K", "{} K", self.st.set.night_temp));
    }

    pub fn night_toggle(&mut self) {
        if !available() {
            self.toast_note("ночной свет", "нужен wlsunset: поставь его из своего дистрибутива");
            return;
        }
        self.st.set.night = !self.st.set.night;
        self.settings_changed();
    }
}

#[cfg(test)]
mod native_tests {
    use super::native_plan;

    #[test]
    fn under_syndr_xcy_keeps_the_one_record() {
        let j = |p: Vec<Vec<String>>| p.iter().map(|c| c.join(" ")).collect::<Vec<_>>();
        assert_eq!(j(native_plan(false, false, 4000, true, 20, 7, true)), ["xcy nightlight temp 4000", "xcy nightlight off"]);
        assert_eq!(j(native_plan(true, true, 3500, true, 20, 7, true)), ["xcy nightlight temp 3500", "xcy nightlight on"]);
        assert_eq!(j(native_plan(true, false, 4000, true, 20, 7, true)), ["xcy nightlight temp 4000", "xcy nightlight auto"]);
        assert_eq!(
            j(native_plan(true, false, 9000, false, 21, 6, true)),
            ["xcy nightlight temp 6000", "xcy nightlight sunset 21:00", "xcy nightlight sunrise 06:00", "xcy nightlight manual"]
        );
        assert_eq!(
            j(native_plan(true, true, 4000, false, 21, 6, false)),
            ["syndr msg settings apply night_light.enabled=true night_light.temperature=4000 night_light.start=00:00 night_light.end=00:00"]
        );
    }
}

/// температуры правой кнопки, кельвины: от мягкой к тёплой, и по кругу
pub const TEMPS: [i32; 4] = [4500, 3500, 2800, 2500];

/// следующая температура из набора: ближайшая ниже текущей, а ниже всех — снова самая мягкая
pub fn next_temp(cur: i32) -> i32 {
    TEMPS.iter().copied().find(|&t| t < cur).unwrap_or(TEMPS[0])
}

#[cfg(test)]
mod tests {
    #[test]
    fn temp_presets_cycle_downwards() {
        assert_eq!(super::next_temp(6000), 4500);
        assert_eq!(super::next_temp(4500), 3500);
        assert_eq!(super::next_temp(4000), 3500);
        assert_eq!(super::next_temp(2800), 2500);
        assert_eq!(super::next_temp(2500), 4500);
        assert!(super::TEMPS.iter().all(|t| (2500..=6000).contains(t)));
    }

    #[test]
    fn coords() {
        assert_eq!(super::geo("55.75, 37.62"), Some((55.75, 37.62)));
        assert_eq!(super::geo("55.75 37.62"), Some((55.75, 37.62)));
        assert_eq!(super::geo("55.75 ,37.62"), Some((55.75, 37.62)));
        assert_eq!(super::geo("-33.9,18.4"), Some((-33.9, 18.4)));
        assert_eq!(super::geo("1, 2, 3"), None);
        assert_eq!(super::geo("95, 0"), None);
        assert_eq!(super::geo(""), None);
    }

    #[test]
    fn wlsunset_args() {
        let mut s = crate::config::Settings { night_temp: 6500, ..Default::default() };
        let a = super::args(&s);
        assert_eq!(&a[..4], ["-t", "6000", "-T", "6500"]);
        s.night_on_h = 7;
        s.night_off_h = 7;
        let a = super::args(&s);
        assert_eq!(&a[4..], ["-S", "07:00", "-s", "08:00"]);
        // всегда включён: расписания нет, высокая температура всего на 1 K выше низкой
        s.night_always = true;
        s.night_temp = 3500;
        assert_eq!(super::args(&s), ["-t", "3500", "-T", "3501"]);
    }
}
