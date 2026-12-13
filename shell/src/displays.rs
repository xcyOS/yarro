// Экраны (настройки → экраны): расположение мышкой, разрешение, частота, масштаб, поворот, VRR.
// Состояние берём у niri (IPC Outputs), применяем записью ~/.config/yarro/niri/outputs.kdl —
// niri перечитывает конфиг сам. Под syndr — его IPC: `Outputs` и одна правка `Settings Apply`
// (settings.toml syndr), там же глубина цвета и дробный масштаб с подсказкой по плотности
// пикселей. После применения 15 с на «оставить», иначе откат.

use crate::app::{App, SKind, State};
use crate::font::PX;
use crate::gfx::{BoxStyle, R};
use crate::ui::{Act, Cur, Tone, Ui};
use serde_json::Value;
use std::cell::Cell;
use std::time::{Duration, Instant};

const REVERT_S: u64 = 15;
const SCALES: &[f64] = &[1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
/// syndr: дробный масштаб родной (wp-fractional-scale, логический размер целый) — шаг мельче
const SCALES_FINE: &[f64] = &[1.0, 1.1, 1.2, 1.25, 1.33, 1.4, 1.5, 1.6, 1.67, 1.75, 1.8, 2.0, 2.25, 2.5, 2.75, 3.0];
const TRANSFORMS: &[&str] = &["normal", "90", "180", "270"];

#[derive(Clone, Default, PartialEq)]
pub struct Mode {
    pub w: i32,
    pub h: i32,
    pub mhz: i32,
    pub pref: bool,
}

#[derive(Clone, Default)]
pub struct Out {
    pub name: String,
    pub desc: String,
    pub mm: (i64, i64),
    pub modes: Vec<Mode>,
    pub mode: usize,
    pub on: bool,
    /// включён в niri сейчас (on — с правками до «применить»): бар есть только на таких
    pub live: bool,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: String,
    pub vrr_ok: bool,
    /// 0 выкл, 1 всегда, 2 в играх (on-demand: только когда на экране окно с правилом VRR;
    /// у syndr — пока экран закрыт окном на весь экран)
    pub vrr: u8,
    /// бит на канал (8 или 10); 0 — композитор не даёт выбрать (niri)
    pub bits: u8,
    /// масштаб по плотности пикселей (syndr); 0 — не знаем
    pub suggest: f64,
    /// под каким именем экран в [[outputs]] syndr (разъём или монитор)
    pub entry: String,
    /// syndr: формат кадра на самом деле (XRGB2101010 — 10 бит дошли до экрана) и VRR сейчас
    pub format: String,
    pub vrr_live: bool,
}

impl Out {
    fn cur(&self) -> Mode {
        self.modes.get(self.mode).cloned().unwrap_or_default()
    }
    /// логический размер: режим с поворотом, делённый на масштаб
    pub fn size(&self) -> (i32, i32) {
        let m = self.cur();
        let (w, h) = if matches!(self.transform.as_str(), "90" | "270" | "flipped-90" | "flipped-270") { (m.h, m.w) } else { (m.w, m.h) };
        ((w as f64 / self.scale).round() as i32, (h as f64 / self.scale).round() as i32)
    }
}

#[derive(Default)]
pub struct Disp {
    pub outs: Vec<Out>,
    pub sel: usize,
    /// есть правки, ещё не применённые
    pub edited: bool,
    /// откуда начали тащить экран
    pub drag: Option<(i32, i32)>,
    /// что вернуть и когда откатить
    pub revert: Option<(Undo, Instant)>,
    /// экраны, как их отдал композитор (под syndr применяются только отличия)
    pub orig: Vec<Out>,
    /// syndr отказался применить: его объяснение
    pub err: String,
    pub reload_at: Option<Instant>,
    /// wl-mirror повторяет экран (проверяется при открытии страницы, не в каждом кадре)
    pub mirror: bool,
    /// wl-mirror установлен (тоже при открытии: картинки shot не зависят от машины)
    pub mirror_ok: bool,
    /// масштаб схемы и её начало (замирают, пока тащим)
    view: Cell<(f64, f64, f64)>,
}

/// откат «применить»: прежний outputs.kdl niri (None — его не было) или прежние ключи syndr
#[derive(Clone, Debug, PartialEq)]
pub enum Undo {
    Niri(Option<String>),
    Syndr(Vec<(String, Option<Value>)>),
}

fn path() -> std::path::PathBuf {
    crate::dirs::niri_dir().join("outputs.kdl")
}

fn transform_of(v: &str) -> String {
    let s = v.to_lowercase().replace('_', "");
    match s.strip_prefix("flipped") {
        Some(r) if !r.is_empty() => format!("flipped-{}", r.trim_start_matches('-')),
        _ => s,
    }
}

/// VRR «по запросу» по нашему файлу: niri в IPC его не показывает
fn on_demand() -> Vec<String> {
    let t = std::fs::read_to_string(path()).unwrap_or_default();
    let mut v = vec![];
    let mut cur = "";
    for l in t.lines().map(str::trim) {
        if let Some(n) = l.strip_prefix("output \"") {
            cur = n.split('"').next().unwrap_or("");
        } else if l.starts_with("variable-refresh-rate") && l.contains("on-demand=true") {
            v.push(cur.to_string());
        }
    }
    v
}

pub fn load() -> Vec<Out> {
    if crate::syndr::active() {
        return load_syndr();
    }
    let od = on_demand();
    let Some(r) = crate::niri::request(&Value::String("Outputs".into())) else { return vec![] };
    let Some(m) = r.pointer("/Ok/Outputs").and_then(|v| v.as_object()) else { return vec![] };
    let mut outs: Vec<Out> = m
        .values()
        .map(|o| {
            let s = |k: &str| o.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let modes: Vec<Mode> = o
                .get("modes")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .map(|m| Mode {
                            w: m["width"].as_i64().unwrap_or(0) as i32,
                            h: m["height"].as_i64().unwrap_or(0) as i32,
                            mhz: m["refresh_rate"].as_i64().unwrap_or(0) as i32,
                            pref: m["is_preferred"].as_bool().unwrap_or(false),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let cur = o.get("current_mode").and_then(|v| v.as_u64()).map(|v| v as usize);
            let lg = o.get("logical").filter(|v| !v.is_null());
            let n = |k: &str| lg.and_then(|l| l.get(k)).and_then(|v| v.as_f64());
            Out {
                name: s("name"),
                desc: format!("{} {}", s("make"), s("model")).trim().to_string(),
                mm: (o["physical_size"][0].as_i64().unwrap_or(0), o["physical_size"][1].as_i64().unwrap_or(0)),
                mode: cur.or_else(|| modes.iter().position(|m| m.pref)).unwrap_or(0),
                modes,
                on: cur.is_some() && lg.is_some(),
                live: cur.is_some() && lg.is_some(),
                x: n("x").unwrap_or(0.0) as i32,
                y: n("y").unwrap_or(0.0) as i32,
                scale: n("scale").unwrap_or(1.0),
                transform: transform_of(lg.and_then(|l| l["transform"].as_str()).unwrap_or("normal")),
                vrr_ok: o["vrr_supported"].as_bool().unwrap_or(false),
                vrr: if od.contains(&s("name")) { 2 } else { o["vrr_enabled"].as_bool().unwrap_or(false) as u8 },
                ..Default::default()
            }
        })
        .collect();
    outs.sort_by(|a, b| (a.x, a.y, &a.name).cmp(&(b.x, b.y, &b.name)));
    outs
}

/// экраны у syndr (`syndr msg outputs`)
fn load_syndr() -> Vec<Out> {
    let Ok(list) = crate::syndr::outputs() else { return vec![] };
    let mut outs: Vec<Out> = list.iter().map(syndr_out).collect();
    outs.sort_by(|a, b| (a.x, a.y, &a.name).cmp(&(b.x, b.y, &b.name)));
    outs
}

pub fn syndr_out(o: &Value) -> Out {
    let s = |k: &str| o[k].as_str().unwrap_or("").to_string();
    let modes: Vec<Mode> = o["modes"].as_array().map(|a| a.iter().map(|m| Mode { w: m["width"].as_i64().unwrap_or(0) as i32, h: m["height"].as_i64().unwrap_or(0) as i32, mhz: m["refresh_mhz"].as_i64().unwrap_or(0) as i32, pref: m["preferred"].as_bool().unwrap_or(false) }).collect()).unwrap_or_default();
    let cur = o["modes"].as_array().and_then(|a| a.iter().position(|m| m["current"].as_bool().unwrap_or(false)));
    let name = s("name");
    // выключенный syndr-ом экран подключён, но тёмный: в списке есть, на схеме нет
    let on = o["enabled"].as_bool().unwrap_or(true);
    Out {
        desc: format!("{} {}", s("make"), s("model")).trim().to_string(),
        mm: (o["size_mm"][0].as_i64().unwrap_or(0), o["size_mm"][1].as_i64().unwrap_or(0)),
        mode: cur.or_else(|| modes.iter().position(|m| m.pref)).unwrap_or(0),
        modes,
        on,
        live: on,
        x: o["position"][0].as_i64().unwrap_or(0) as i32,
        y: o["position"][1].as_i64().unwrap_or(0) as i32,
        scale: o["scale"].as_f64().unwrap_or(1.0),
        transform: transform_of(o["transform"].as_str().unwrap_or("normal")),
        vrr_ok: matches!(o["vrr_support"].as_str(), Some("supported" | "requires-modeset")),
        vrr: match o["vrr_mode"].as_str() {
            Some("on") => 1,
            Some("fullscreen") => 2,
            _ => 0,
        },
        bits: o["bit_depth"].as_u64().unwrap_or(8) as u8,
        suggest: o["suggested_scale"].as_f64().unwrap_or(0.0),
        format: o["scanout_format"].as_str().unwrap_or("").to_string(),
        vrr_live: o["vrr_active"].as_bool().unwrap_or(false),
        entry: o["config_entry"].as_str().filter(|e| !e.is_empty()).map(str::to_string).unwrap_or_else(|| name.clone()),
        name,
    }
}

/// правки syndr: только то, что изменилось; сдвинули хоть один экран — места всех, от 0,0
pub fn syndr_changes(outs: &[Out], orig: &[Out]) -> Vec<(String, Option<Value>)> {
    let mut v: Vec<(String, Option<Value>)> = vec![];
    let moved = outs.iter().filter(|o| o.on).any(|o| orig.iter().find(|p| p.name == o.name).is_none_or(|p| (p.x, p.y) != (o.x, o.y)));
    let mx = outs.iter().filter(|o| o.on).map(|o| o.x).min().unwrap_or(0);
    let my = outs.iter().filter(|o| o.on).map(|o| o.y).min().unwrap_or(0);
    for o in outs {
        let key = |f: &str| format!("outputs.{}.{f}", o.entry);
        let p = orig.iter().find(|p| p.name == o.name);
        if p.is_some_and(|p| p.on != o.on) {
            v.push((key("enabled"), Some(Value::from(o.on))));
        }
        if !o.on {
            continue;
        }
        let (m, pm) = (o.cur(), p.map(|p| p.cur()));
        if pm.as_ref() != Some(&m) {
            v.push((key("mode"), Some(Value::from(format!("{}x{}@{}", m.w, m.h, (m.mhz + 500) / 1000)))));
        }
        if p.is_none_or(|p| (p.scale - o.scale).abs() > 0.001) {
            v.push((key("scale"), Some(Value::from(o.scale))));
        }
        if p.is_none_or(|p| p.transform != o.transform) {
            v.push((key("transform"), Some(Value::from(o.transform.clone()))));
        }
        if p.is_none_or(|p| p.vrr != o.vrr) {
            v.push((key("vrr"), Some(Value::from(["off", "on", "fullscreen"][o.vrr.min(2) as usize]))));
        }
        if o.bits != 0 && p.is_none_or(|p| p.bits != o.bits) {
            v.push((key("bit_depth"), Some(Value::from(o.bits))));
        }
        if moved {
            v.push((key("position"), Some(serde_json::json!([o.x - mx, o.y - my]))));
        }
    }
    v
}

/// kdl для niri: включённые сдвинуты так, чтобы схема начиналась в 0,0
pub fn kdl(outs: &[Out]) -> String {
    let on: Vec<&Out> = outs.iter().filter(|o| o.on).collect();
    let mx = on.iter().map(|o| o.x).min().unwrap_or(0);
    let my = on.iter().map(|o| o.y).min().unwrap_or(0);
    let mut s = String::from("// yarro: written by the shell (settings → screens). Changes there overwrite this file;\n// your own output tweaks go into user.kdl.\n");
    for o in outs {
        s += &format!("\noutput \"{}\" {{\n", o.name);
        if !o.on {
            s += "    off\n}\n";
            continue;
        }
        let m = o.cur();
        s += &format!("    mode \"{}x{}@{:.3}\"\n", m.w, m.h, m.mhz as f64 / 1000.0);
        s += &format!("    scale {}\n", o.scale);
        s += &format!("    transform \"{}\"\n", o.transform);
        s += &format!("    position x={} y={}\n", o.x - mx, o.y - my);
        match o.vrr {
            1 => s += "    variable-refresh-rate\n",
            2 => s += "    variable-refresh-rate on-demand=true\n",
            _ => {}
        }
        s += "}\n";
    }
    s
}

fn hz(mhz: i32) -> String {
    let v = mhz as f64 / 1000.0;
    if (v - v.round()).abs() < 0.05 {
        crate::tf!("{} Гц", "{} Hz", "{} Hz", v.round())
    } else {
        crate::tf!("{:.2} Гц", "{:.2} Hz", "{:.2} Hz", v)
    }
}

/// масштаб и начало схемы для области b
fn fit(d: &Disp, b: R) -> (f64, f64, f64) {
    let on: Vec<&Out> = d.outs.iter().filter(|o| o.on).collect();
    if on.is_empty() {
        return (0.1, 0.0, 0.0);
    }
    let x0 = on.iter().map(|o| o.x).min().unwrap() as f64;
    let y0 = on.iter().map(|o| o.y).min().unwrap() as f64;
    let x1 = on.iter().map(|o| o.x + o.size().0).max().unwrap() as f64;
    let y1 = on.iter().map(|o| o.y + o.size().1).max().unwrap() as f64;
    // запас по краям — чтобы было куда тащить
    let k = ((b.w as f64 - 40.0) / (x1 - x0)).min((b.h as f64 - 24.0) / (y1 - y0)) * 0.7;
    let ox = x0 - ((b.w as f64 / k) - (x1 - x0)) / 2.0;
    let oy = y0 - ((b.h as f64 / k) - (y1 - y0)) / 2.0;
    (k, ox, oy)
}

pub fn tab(ui: &mut Ui, st: &State, b: R) {
    let t = ui.t;
    let d = &st.disp;
    let mut y = crate::settings::title(ui, b.x, b.y, b.w, "экраны — тащи мышкой, чтобы расставить");
    if d.outs.is_empty() {
        if crate::syndr::active() {
            ui.text_in(PX, R::new(b.x, y, b.w, 20), &crate::tf!("syndr не ответил", "syndr did not answer", "o syndr não respondeu"), t.text_faint);
        } else {
            ui.text_in(PX, R::new(b.x, y, b.w, 20), "niri не ответил (NIRI_SOCKET?)", t.text_faint);
        }
        return;
    }
    // syndr экраны не выключает: режимов «только этот / только второй» у него нет
    let syndr = d.outs.iter().any(|o| o.bits != 0);
    // режим экранов (как Super+P): только когда подключён второй экран
    if let Some(now) = mode_now(&d.outs, d.mirror).filter(|_| !syndr) {
        let modes = [(DMode::Pc, "только этот", "screen"), (DMode::Extend, "расширить", "grid"), (DMode::Second, "только второй", "full"), (DMode::Duplicate, "повторить", "window")];
        let bw = (b.w - 3 * 6) / 4;
        for (i, (m, label, icon)) in modes.into_iter().enumerate() {
            let can = with_mode(&d.outs, m).is_some() && (m != DMode::Duplicate || (d.mirror_ok && d.outs.iter().any(|o| internal(&o.name))));
            ui.button(R::new(b.x + i as i32 * (bw + 6), y, bw, 26), label, icon, Tone::Ghost, now == m, can && d.revert.is_none(), Act::Disp(m.act()));
        }
        y += 34;
    }
    // схема
    let mapr = R::new(b.x, y, b.w, 150);
    ui.cv.pxbox(mapr, &BoxStyle::new(t.code_bg, t.border));
    if d.drag.is_none() {
        d.view.set(fit(d, mapr));
    }
    let (k, ox, oy) = d.view.get();
    ui.cv.push_clip(R::new(mapr.x + 2, mapr.y + 2, mapr.w - 4, mapr.h - 4));
    for (i, o) in d.outs.iter().enumerate().filter(|(_, o)| o.on) {
        let (w, h) = o.size();
        let r = R::new(mapr.x + ((o.x as f64 - ox) * k) as i32, mapr.y + ((o.y as f64 - oy) * k) as i32, (w as f64 * k) as i32, (h as f64 * k) as i32);
        let sel = d.sel == i;
        let hov = ui.hover(r);
        ui.cv.pxbox(r, &BoxStyle::new(if sel { t.selection } else { t.surface }, if sel { t.ember } else if hov { t.red } else { t.border }).bevel(true).shadow(2));
        ui.cv.text_center(ui.f, PX, R::new(r.x, r.cy() - 18, r.w, 18), &o.name, if sel { t.text } else { t.text_dim });
        ui.cv.text_center(ui.f, PX, R::new(r.x, r.cy(), r.w, 18), &format!("{}×{}", o.cur().w, o.cur().h), if sel { t.text_dim } else { t.text_faint });
        ui.zone(r, Act::DispDrag(i), Cur::Grab);
    }
    ui.cv.pop_clip();
    y += 158;
    // выбор экрана кнопками (выключенные на схеме не видны)
    let n = d.outs.len() as i32;
    let bw = ((b.w - (n - 1) * 6) / n).min(180);
    for (i, o) in d.outs.iter().enumerate() {
        ui.button(R::new(b.x + i as i32 * (bw + 6), y, bw, 24), &o.name, if o.on { "screen" } else { "close" }, Tone::Ghost, d.sel == i, true, Act::DispSel(i));
    }
    y += 32;
    let Some(o) = d.outs.get(d.sel) else { return };
    let size = if o.mm.0 > 0 { format!(" · {}″", (((o.mm.0 * o.mm.0 + o.mm.1 * o.mm.1) as f64).sqrt() / 25.4).round()) } else { String::new() };
    ui.cv.text_in(ui.f, PX, R::new(b.x, y, b.w, 20), &format!("{}{}", o.desc, size), t.text_dim);
    y += 26;
    let half = (b.w - 12) / 2;
    let m = o.cur();
    crate::settings::opt_btn(ui, R::new(b.x, y, half, 26), "разрешение", &format!("{}×{}", m.w, m.h), Act::Disp("res"));
    crate::settings::opt_btn(ui, R::new(b.x + half + 12, y, half, 26), "частота", &hz(m.mhz), Act::Disp("hz"));
    y += 32;
    // syndr рисует дробный масштаб чётко (логический размер целый): «~» только у niri
    let crisp = syndr || (o.scale - o.scale.round()).abs() < 0.01;
    crate::settings::opt_btn(ui, R::new(b.x, y, half, 26), "масштаб", &format!("{}{}", (o.scale * 1000.0).round() / 1000.0, if crisp { "" } else { " ~" }), Act::Disp("scale"));
    let tr = if o.transform == "normal" { "нет".to_string() } else { format!("{}°", o.transform.trim_start_matches("flipped-")) };
    crate::settings::opt_btn(ui, R::new(b.x + half + 12, y, half, 26), "поворот", &tr, Act::Disp("transform"));
    y += 34;
    if syndr {
        let sug = if o.suggest > 0.0 && (o.suggest - o.scale).abs() > 0.001 { crate::tf!("по плотности: {}", "by density: {}", "pela densidade: {}", o.suggest) } else { String::new() };
        if !sug.is_empty() {
            ui.button(R::new(b.x, y, half, 26), &sug, "check", Tone::Plain, false, d.revert.is_none(), Act::Disp("suggest"));
        }
        let bits = crate::tf!("{} бит", "{}-bit", "{} bits", o.bits);
        crate::settings::opt_btn(ui, R::new(b.x + half + 12, y, half, 26), "глубина цвета", &bits, Act::Disp("bits"));
        y += 34;
    } else {
        ui.toggle(R::new(b.x, y, half, 26), "включён", "", o.on, Act::Disp("on"));
    }
    // бар — сразу, без «применить»: это настройка шелла, а не niri (#8)
    // по экранам, что включены в niri сейчас (выключенный бар не держит)
    let live = live_names(&d.outs);
    let bar = crate::bar::shown_on(&st.set.bar_outputs, &live, &o.name);
    // под syndr VRR встаёт в левую колонку: справа над ним уже глубина цвета
    let vx = if syndr { b.x } else { b.x + half + 12 };
    if o.vrr_ok {
        let v = ["выкл", "всегда", "в играх"][o.vrr.min(2) as usize];
        crate::settings::opt_btn(ui, R::new(vx, y, half, 26), "VRR", v, Act::Disp("vrr"));
    } else {
        ui.text_in(PX, R::new(vx + 26, y + 2, half - 26, 20), "VRR не поддерживается", t.text_faint);
    }
    // syndr гасит экран, не отключая его: CRTC свободен, второй монитор не делит полосу с игрой
    if syndr {
        ui.toggle(R::new(b.x + half + 12, y, half, 26), "включён", "", o.on, Act::Disp("on"));
    }
    y += 30;
    if o.live && live.len() > 1 {
        ui.toggle(R::new(b.x, y, half, 26), "бар на этом экране", "", bar, Act::Disp("bar"));
        y += 30;
    }
    // один монитор на двух кабелях: niri видит два экрана рядом
    let twin = o.on && d.outs.iter().any(|x| x.name != o.name && x.on && x.mm == o.mm && o.mm.0 > 0 && x.modes == o.modes);
    if twin {
        ui.text_in(PX, R::new(b.x, y, b.w, 20), "похоже, это тот же монитор на втором кабеле — выключи один", t.ember);
        y += 22;
    }
    if syndr {
        let (w, h) = o.size();
        ui.text_in(PX, R::new(b.x, y, b.w, 20), &crate::tf!("рабочий стол {}×{} точек: программы рисуют сразу в этом масштабе", "desktop {}×{} points: apps draw straight at this scale", "área de trabalho {}×{} pontos: os apps desenham direto nesta escala", w, h), t.text_faint);
        // что дошло до экрана на самом деле: 10 бит могли не пройти по кабелю, VRR включается по окну
        if !o.format.is_empty() {
            y += 22;
            let live = if o.vrr_live { crate::tf!("кадр {} · VRR сейчас включён", "scanout {} · VRR on now", "saída {} · VRR ligado agora", o.format) } else { crate::tf!("кадр {} · VRR сейчас выключен", "scanout {} · VRR off now", "saída {} · VRR desligado agora", o.format) };
            ui.text_in(PX, R::new(b.x, y, b.w, 20), &live, t.text_faint);
        }
    } else {
        ui.text_in(PX, R::new(b.x, y, b.w, 20), if crisp { "масштаб целый — пиксели чёткие" } else { "дробный масштаб размывает пиксельный шрифт" }, if crisp { t.text_faint } else { t.ember });
    }
    // применить / откат
    let by = b.bottom() - 28;
    if !d.err.is_empty() {
        let e = ui.f.elide(PX, &d.err, b.w);
        ui.cv.text_in(ui.f, PX, R::new(b.x, by - 26, b.w, 20), &e, t.ember);
    }
    if let Some((_, at)) = &d.revert {
        let left = at.saturating_duration_since(Instant::now()).as_secs();
        ui.text_in(PX, R::new(b.x, by, b.w - 260, 28), &crate::tf!("оставить? откат через {} с", "keep it? reverting in {} s", "manter? revertendo em {} s", left), t.ember);
        ui.button(R::new(b.right() - 250, by, 120, 28), "вернуть", "reboot", Tone::Plain, false, true, Act::Disp("revert"));
        ui.button(R::new(b.right() - 120, by, 120, 28), "оставить", "check", Tone::Primary, false, true, Act::Disp("keep"));
    } else {
        ui.button(R::new(b.right() - 250, by, 120, 28), "сбросить", "reboot", Tone::Plain, false, d.edited, Act::Disp("reset"));
        ui.button(R::new(b.right() - 120, by, 120, 28), "применить", "check", Tone::Primary, false, d.edited, Act::Disp("apply"));
    }
}

fn live_names(outs: &[Out]) -> Vec<String> {
    outs.iter().filter(|o| o.live).map(|o| o.name.clone()).collect()
}

/// новый barOutputs после щелчка по экрану name (all — экраны сейчас); None — не меняется
fn bar_toggle(all: &[String], list: &[String], name: &str) -> Option<Vec<String>> {
    let mut on: Vec<String> = all.iter().filter(|n| crate::bar::shown_on(list, all, n)).cloned().collect();
    if on.iter().any(|n| n == name) {
        if on.len() == 1 {
            return None;
        }
        on.retain(|n| n != name);
    } else {
        on.push(name.to_string());
    }
    Some(if all.iter().all(|n| on.contains(n)) { vec![] } else { on })
}

impl App {
    /// бар на экране i: вкл/выкл. Список хранит экраны с баром; все — пустой список.
    /// Последний бар не убирается: без экранов из списка он и так вернулся бы на все
    fn disp_bar(&mut self, i: usize) {
        let all = live_names(&self.st.disp.outs);
        let Some(name) = self.st.disp.outs.get(i).map(|o| o.name.clone()).filter(|n| all.contains(n)) else { return };
        if let Some(l) = bar_toggle(&all, &self.st.set.bar_outputs, &name) {
            self.st.set.bar_outputs = l;
            self.settings_changed();
        }
    }

    pub fn disp_open(&mut self) {
        self.st.disp.mirror = mirroring();
        self.st.disp.mirror_ok = has_mirror();
        if self.st.disp.revert.is_none() {
            self.st.disp.outs = load();
            self.st.disp.orig = self.st.disp.outs.clone();
            self.st.disp.edited = false;
            self.st.disp.sel = self.st.disp.sel.min(self.st.disp.outs.len().saturating_sub(1));
        }
    }

    pub fn disp_click(&mut self, a: &Act) {
        if let Act::Disp(op) = a {
            if let Some(k) = op.strip_prefix("mode-") {
                self.display_mode(k);
                return;
            }
            // в панели режимов: «оставить» закрывает её
            if *op == "keep" && self.st.modal == Some(crate::app::Modal::Displays) {
                self.st.disp.revert = None;
                self.close_modal();
                return;
            }
        }
        let d = &mut self.st.disp;
        let n_on = d.outs.iter().filter(|x| x.on).count();
        match a {
            Act::DispSel(i) | Act::DispDrag(i) => d.sel = *i,
            Act::Disp(op) => {
                let i = d.sel;
                if let Some(o) = d.outs.get_mut(i) {
                    let m = o.cur();
                    match *op {
                        "res" => {
                            let mut rs: Vec<(i32, i32)> = vec![];
                            for x in &o.modes {
                                if !rs.contains(&(x.w, x.h)) {
                                    rs.push((x.w, x.h));
                                }
                            }
                            rs.sort_by_key(|r| -(r.0 * r.1));
                            let j = rs.iter().position(|r| *r == (m.w, m.h)).map(|j| (j + 1) % rs.len()).unwrap_or(0);
                            let (w, h) = rs[j];
                            // та же частота, если есть, иначе самая высокая
                            let same = o.modes.iter().position(|x| x.w == w && x.h == h && (x.mhz - m.mhz).abs() < 500);
                            let best = o.modes.iter().enumerate().filter(|(_, x)| x.w == w && x.h == h).max_by_key(|(_, x)| x.mhz).map(|(j, _)| j);
                            o.mode = same.or(best).unwrap_or(o.mode);
                        }
                        "hz" => {
                            let mut hs: Vec<(usize, i32)> = o.modes.iter().enumerate().filter(|(_, x)| x.w == m.w && x.h == m.h).map(|(j, x)| (j, x.mhz)).collect();
                            hs.sort_by_key(|h| -h.1);
                            let j = hs.iter().position(|h| h.0 == o.mode).map(|j| (j + 1) % hs.len()).unwrap_or(0);
                            o.mode = hs.get(j).map(|h| h.0).unwrap_or(o.mode);
                        }
                        "scale" => {
                            let list = if o.bits != 0 { SCALES_FINE } else { SCALES };
                            // следующий больше нынешнего (syndr мог чуть сдвинуть масштаб к чёткому)
                            o.scale = list.iter().copied().find(|s| *s > o.scale + 0.01).unwrap_or(list[0]);
                        }
                        "suggest" if o.suggest > 0.0 => o.scale = o.suggest,
                        "bits" if o.bits != 0 => o.bits = if o.bits == 10 { 8 } else { 10 },
                        "transform" => {
                            let j = TRANSFORMS.iter().position(|s| *s == o.transform).map(|j| (j + 1) % TRANSFORMS.len()).unwrap_or(0);
                            o.transform = TRANSFORMS[j].into();
                        }
                        "vrr" if o.vrr_ok => o.vrr = (o.vrr + 1) % 3,
                        // последний экран не выключаем
                        "on" if !o.on || n_on > 1 => o.on = !o.on,
                        _ => {}
                    }
                }
                match *op {
                    "res" | "hz" | "scale" | "suggest" | "bits" | "transform" | "vrr" | "on" => {
                        d.edited = true;
                        self.disp_unoverlap();
                    }
                    "apply" => self.disp_apply(),
                    "keep" => {
                        d.revert = None;
                        // «авто»-шрифт подстраивается под новый экран
                        if self.st.set.font_size == 0 {
                            self.apply_fonts();
                        }
                        let d = &mut self.st.disp;
                        d.reload_at = Some(Instant::now() + Duration::from_millis(600));
                    }
                    "revert" => self.disp_revert(),
                    "reset" => self.disp_open(),
                    "bar" => self.disp_bar(i),
                    _ => {}
                }
            }
            _ => {}
        }
        self.dirty(&SKind::Modal);
    }

    /// тащим экран по схеме: шаг экрана — dx/k, края липнут к соседям
    pub fn disp_drag(&mut self, i: usize, dx: f64, dy: f64) {
        let d = &mut self.st.disp;
        let Some(o) = d.outs.get(i) else { return };
        let (sx, sy) = *d.drag.get_or_insert((o.x, o.y));
        let (k, _, _) = d.view.get();
        let (w, h) = o.size();
        let mut nx = sx + (dx / k) as i32;
        let mut ny = sy + (dy / k) as i32;
        let near = (10.0 / k) as i32;
        for (j, b) in d.outs.iter().enumerate() {
            if j == i || !b.on {
                continue;
            }
            let (bw, bh) = b.size();
            for c in [b.x - w, b.x + bw, b.x, b.x + bw - w] {
                if (nx - c).abs() < near {
                    nx = c;
                }
            }
            for c in [b.y - h, b.y + bh, b.y, b.y + bh - h] {
                if (ny - c).abs() < near {
                    ny = c;
                }
            }
        }
        d.sel = i;
        d.outs[i].x = nx;
        d.outs[i].y = ny;
        d.edited = true;
        self.dirty(&SKind::Modal);
    }

    pub fn disp_drag_end(&mut self) {
        self.st.disp.drag = None;
        self.disp_unoverlap();
        self.dirty(&SKind::Modal);
    }

    /// сменился размер — соседи справа/снизу не должны наезжать
    fn disp_unoverlap(&mut self) {
        let outs = &mut self.st.disp.outs;
        for _ in 0..outs.len() {
            let mut moved = false;
            for a in 0..outs.len() {
                for b in 0..outs.len() {
                    if a == b || !outs[a].on || !outs[b].on {
                        continue;
                    }
                    let (aw, ah) = outs[a].size();
                    let (bw, bh) = outs[b].size();
                    let (ax, ay, bx, by) = (outs[a].x, outs[a].y, outs[b].x, outs[b].y);
                    if ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah && (bx, by) >= (ax, ay) {
                        // сдвигаем b в ту сторону, где перекрытие меньше
                        if ax + aw - bx <= ay + ah - by {
                            outs[b].x = ax + aw;
                        } else {
                            outs[b].y = ay + ah;
                        }
                        moved = true;
                    }
                }
            }
            if !moved {
                break;
            }
        }
    }

    fn disp_apply(&mut self) {
        if self.st.disp.outs.iter().any(|o| o.bits != 0) {
            let changes = syndr_changes(&self.st.disp.outs, &self.st.disp.orig);
            if changes.is_empty() {
                self.st.disp.edited = false;
                return;
            }
            self.st.disp.err.clear();
            let keys: Vec<String> = changes.iter().map(|c| c.0.clone()).collect();
            let undo = crate::syndr::undo_of(&keys);
            if let Err(e) = crate::syndr::apply(&changes) {
                self.st.disp.err = e;
                return;
            }
            self.st.disp.edited = false;
            self.st.disp.revert = Some((Undo::Syndr(undo), Instant::now() + Duration::from_secs(REVERT_S)));
            return;
        }
        let p = path();
        let prev = std::fs::read_to_string(&p).ok();
        let _ = crate::config::write_atomic(&p, &kdl(&self.st.disp.outs));
        crate::login::publish(&self.st.set);
        self.st.disp.edited = false;
        self.st.disp.revert = Some((Undo::Niri(prev), Instant::now() + Duration::from_secs(REVERT_S)));
    }

    fn disp_revert(&mut self) {
        let Some((prev, _)) = self.st.disp.revert.take() else { return };
        // повтор держался на wl-mirror: откат его останавливает; панель режимов показывает то, что вернулось
        if self.st.disp.mirror {
            mirror_stop();
            self.st.disp.mirror = false;
        }
        if self.st.modal == Some(crate::app::Modal::Displays) {
            self.close_modal();
        }
        let p = path();
        match prev {
            Undo::Niri(Some(t)) => {
                let _ = crate::config::write_atomic(&p, &t);
            }
            Undo::Niri(None) => {
                let _ = std::fs::remove_file(&p);
            }
            Undo::Syndr(keys) => {
                if let Err(e) = crate::syndr::apply(&keys) {
                    eprintln!("yarrod: screens: syndr refused the revert: {e}");
                }
            }
        }
        crate::login::publish(&self.st.set);
        self.st.disp.reload_at = Some(Instant::now() + Duration::from_millis(800));
    }

    /// раз в тик: отсчёт отката и перечитывание после применения
    pub fn disp_tick(&mut self) {
        if let Some((_, at)) = &self.st.disp.revert {
            if Instant::now() >= *at {
                self.disp_revert();
            }
            self.dirty(&SKind::Modal);
        }
        if self.st.disp.reload_at.map(|t| Instant::now() >= t).unwrap_or(false) {
            self.st.disp.reload_at = None;
            self.disp_open();
            self.dirty(&SKind::Modal);
        }
    }
}

/// два экрана для `yarrod shot settings:screens`
pub fn mock() -> Vec<Out> {
    let m = |w, h, mhz, pref| Mode { w, h, mhz, pref };
    vec![
        Out { name: "eDP-1".into(), desc: "Built-in 16\" QHD".into(), mm: (345, 215), modes: vec![m(2560, 1440, 165000, true), m(2560, 1440, 60000, false), m(1920, 1080, 144001, false)], mode: 0, on: true, live: true, x: 0, y: 0, scale: 1.0, transform: "normal".into(), vrr_ok: true, vrr: 2, ..Default::default() },
        Out { name: "HDMI-A-1".into(), desc: "Dell P2419H".into(), mm: (527, 296), modes: vec![m(1920, 1080, 60000, true)], mode: 0, on: true, live: true, x: 2560, y: 180, scale: 1.25, transform: "normal".into(), vrr_ok: false, vrr: 0, ..Default::default() },
    ]
}

/// экран под syndr для `yarrod shot settings:screens-syndr`
pub fn mock_syndr() -> Vec<Out> {
    let o = serde_json::json!({"name": "HDMI-A-1", "make": "Samsung Electric Company", "model": "Odyssey G75F", "config_entry": "Odyssey G75F", "size_mm": [930, 390],
        "modes": [{"width": 5120, "height": 2160, "refresh_mhz": 179960, "preferred": false, "current": true}, {"width": 5120, "height": 2160, "refresh_mhz": 60000, "preferred": true, "current": false}, {"width": 3840, "height": 2160, "refresh_mhz": 60000, "preferred": false, "current": false}],
        "scale": 1.0, "suggested_scale": 1.25, "position": [0, 0], "transform": "normal", "vrr_support": "supported", "vrr_mode": "fullscreen", "bit_depth": 10, "scanout_format": "XRGB2101010", "vrr_active": false});
    vec![syndr_out(&o)]
}

#[cfg(test)]
mod syndr_tests {
    use super::*;
    use serde_json::json;

    fn g7() -> Value {
        json!({"name": "HDMI-A-1", "make": "Samsung Electric Company", "model": "Odyssey G75F", "serial": "", "identities": [],
            "config_entry": "Odyssey G75F", "size_mm": [930, 390], "ppi": 140.0,
            "modes": [{"width": 5120, "height": 2160, "refresh_mhz": 179960, "preferred": false, "current": true}, {"width": 5120, "height": 2160, "refresh_mhz": 60000, "preferred": true, "current": false}],
            "scale": 1.0, "suggested_scale": 1.25, "logical_size": [5120, 2160], "position": [0, 0], "transform": "normal",
            "vrr_support": "supported", "vrr_mode": "fullscreen", "vrr_active": false, "bit_depth": 8, "scanout_format": "XRGB8888"})
    }

    #[test]
    fn a_syndr_output_reads_whole() {
        let o = syndr_out(&g7());
        assert_eq!((o.entry.as_str(), o.mode, o.vrr, o.bits, o.suggest, o.vrr_ok), ("Odyssey G75F", 0, 2, 8, 1.25, true));
        assert_eq!(syndr_out(&json!({"name": "DP-1", "config_entry": null})).entry, "DP-1", "no entry yet: the connector");
    }

    #[test]
    fn only_what_changed_goes_to_syndr_under_the_entry_it_follows() {
        let orig = vec![syndr_out(&g7())];
        assert!(syndr_changes(&orig, &orig).is_empty());
        let mut now = orig.clone();
        now[0].scale = 1.25;
        now[0].bits = 10;
        now[0].mode = 1;
        let ch = syndr_changes(&now, &orig);
        let keys: Vec<&str> = ch.iter().map(|c| c.0.as_str()).collect();
        assert_eq!(keys, ["outputs.Odyssey G75F.mode", "outputs.Odyssey G75F.scale", "outputs.Odyssey G75F.bit_depth"]);
        assert_eq!(ch[0].1, Some(json!("5120x2160@60")));
        // moved: every screen's place, from 0,0
        let mut moved = orig.clone();
        moved[0].x = 300;
        assert_eq!(syndr_changes(&moved, &orig), vec![("outputs.Odyssey G75F.position".to_string(), Some(json!([0, 0])))]);
    }

    #[test]
    fn a_parked_screen_reads_off_and_switching_writes_only_enabled() {
        let mut aoc = g7();
        aoc["name"] = json!("DP-2");
        aoc["config_entry"] = json!("Q3279VWF");
        aoc["enabled"] = json!(false);
        let orig = vec![syndr_out(&g7()), syndr_out(&aoc)];
        assert!(!orig[1].on && !orig[1].live);
        assert!(syndr_out(&g7()).on, "no field: an older syndr, on");
        let mut now = orig.clone();
        now[1].on = true;
        assert_eq!(syndr_changes(&now, &orig), vec![("outputs.Q3279VWF.enabled".to_string(), Some(json!(true)))]);
        let mut off = vec![orig[0].clone(), now[1].clone()];
        let lit = off.clone();
        off[1].on = false;
        off[1].x = 9000;
        assert_eq!(syndr_changes(&off, &lit), vec![("outputs.Q3279VWF.enabled".to_string(), Some(json!(false)))], "a dark screen has no place to write");
    }
}

#[cfg(test)]
mod tests {
    use super::bar_toggle;

    #[test]
    fn bar_screens() {
        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let all = v(&["DP-1", "HDMI-A-1"]);
        // всё включено (пусто) → убрать с HDMI: только DP-1
        assert_eq!(bar_toggle(&all, &[], "HDMI-A-1"), Some(v(&["DP-1"])));
        // последний бар не убирается
        assert_eq!(bar_toggle(&all, &v(&["DP-1"]), "DP-1"), None);
        // вернуть на HDMI: снова все — пустой список
        assert_eq!(bar_toggle(&all, &v(&["DP-1"]), "HDMI-A-1"), Some(vec![]));
        // в списке только чужой экран (ноутбук без монитора): считается «все»
        assert_eq!(bar_toggle(&all, &v(&["eDP-1"]), "DP-1"), Some(v(&["HDMI-A-1"])));
    }
}

// ── режимы экранов, как Win+P (DM1a): только этот / расширить / только второй / повторить ──────────

/// встроенная панель ноутбука (по имени разъёма)
pub fn internal(name: &str) -> bool {
    ["eDP", "LVDS", "DSI"].iter().any(|p| name.starts_with(p))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DMode {
    /// только встроенный экран
    Pc,
    /// все экраны, выключенные встают справа
    Extend,
    /// только внешние (встроенный выключен)
    Second,
    /// повторить: как «расширить» плюс wl-mirror на внешнем показывает встроенный (DM1b, опыт)
    Duplicate,
}

impl DMode {
    pub fn key(self) -> &'static str {
        match self {
            DMode::Pc => "pc",
            DMode::Extend => "extend",
            DMode::Second => "second",
            DMode::Duplicate => "duplicate",
        }
    }
    /// действие кнопки на странице экранов
    pub fn act(self) -> &'static str {
        match self {
            DMode::Pc => "mode-pc",
            DMode::Extend => "mode-extend",
            DMode::Second => "mode-second",
            DMode::Duplicate => "mode-duplicate",
        }
    }
    pub fn of(k: &str) -> Option<DMode> {
        [DMode::Pc, DMode::Extend, DMode::Second, DMode::Duplicate].into_iter().find(|m| m.key() == k)
    }
}

/// экраны в режиме `m`; None — с этими экранами так нельзя (нет внешнего или нет встроенного).
/// Никогда не выключает все экраны.
pub fn with_mode(outs: &[Out], m: DMode) -> Option<Vec<Out>> {
    let has_int = outs.iter().any(|o| internal(&o.name));
    let has_ext = outs.iter().any(|o| !internal(&o.name));
    if outs.len() < 2 || !has_ext || (!has_int && m != DMode::Extend) {
        return None;
    }
    let mut v = outs.to_vec();
    match m {
        DMode::Pc => v.iter_mut().for_each(|o| o.on = internal(&o.name)),
        DMode::Second => v.iter_mut().for_each(|o| o.on = !internal(&o.name)),
        DMode::Extend | DMode::Duplicate => {
            let mut right = v.iter().filter(|o| o.on).map(|o| o.x + o.size().0).max().unwrap_or(0);
            for o in v.iter_mut().filter(|o| !o.on) {
                o.on = true;
                o.x = right;
                o.y = 0;
                right += o.size().0;
            }
        }
    }
    Some(v)
}

/// какой режим сейчас (для галочки); повтор виден только по запущенному wl-mirror
pub fn mode_now(outs: &[Out], mirror: bool) -> Option<DMode> {
    let int_on = outs.iter().any(|o| internal(&o.name) && o.on);
    let ext_on = outs.iter().any(|o| !internal(&o.name) && o.on);
    if outs.len() < 2 || !outs.iter().any(|o| !internal(&o.name)) {
        return None;
    }
    Some(match (int_on, ext_on) {
        (true, false) => DMode::Pc,
        (false, true) => DMode::Second,
        _ if mirror => DMode::Duplicate,
        _ => DMode::Extend,
    })
}

pub fn has_mirror() -> bool {
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d.join("wl-mirror").is_file())).unwrap_or(false)
}

const MIRROR_TAG: &str = "--fullscreen-output";

pub fn mirroring() -> bool {
    std::process::Command::new("pgrep").args(["-f", &format!("wl-mirror.*{MIRROR_TAG}")]).stdout(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn mirror_stop() {
    let _ = std::process::Command::new("pkill").args(["-f", &format!("wl-mirror.*{MIRROR_TAG}")]).status();
}

impl App {
    /// экраны в режим `m` через обычное «применить» (откат ждёт «оставить»); повтор — wl-mirror на каждом внешнем
    pub fn apply_mode(&mut self, outs: &[Out], m: DMode) -> bool {
        let Some(v) = with_mode(outs, m) else { return false };
        mirror_stop();
        // a «keep?» countdown is still running: the state to go back to stays the ORIGINAL one (not the one just tried)
        let orig = self.st.disp.revert.take().map(|(prev, _)| prev);
        self.st.disp.outs = v;
        self.disp_apply();
        if let Some(prev) = orig {
            if let Some((p, _)) = self.st.disp.revert.as_mut() {
                *p = prev;
            }
        }
        if m == DMode::Duplicate {
            // встроенный (источник) показывается во весь экран на каждом внешнем
            if let Some(src) = outs.iter().find(|o| internal(&o.name)).map(|o| o.name.clone()) {
                for o in outs.iter().filter(|o| !internal(&o.name)) {
                    let _ = std::process::Command::new("setsid").args(["-f", "wl-mirror", "--fullscreen", MIRROR_TAG, &o.name, &src]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
                }
            }
        }
        self.st.disp.mirror = m == DMode::Duplicate;
        true
    }

    /// режим по имени (IPC `display X`, кнопки страницы экранов): со страницы — остаётся на ней (там «оставить?»),
    /// иначе открывается панель режимов и спрашивает там
    pub fn display_mode(&mut self, k: &str) {
        if k == "settings" {
            self.open_settings_tab("screens");
            return;
        }
        let Some(m) = DMode::of(k) else { return };
        // под syndr — страница экранов: выключатель у каждого экрана (режимы держатся на встроенном)
        if crate::syndr::active() {
            self.open_settings_tab("screens");
            return;
        }
        if self.st.modal == Some(crate::app::Modal::Settings) {
            let outs = load();
            self.apply_mode(&outs, m);
            self.dirty(&SKind::Modal);
            return;
        }
        if self.st.modal != Some(crate::app::Modal::Displays) {
            self.open_display_modes();
        }
        self.dm_pick(m);
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;

    fn out(name: &str, on: bool, x: i32) -> Out {
        Out { name: name.into(), modes: vec![Mode { w: 1920, h: 1080, mhz: 60000, pref: true }], on, live: on, x, scale: 1.0, transform: "normal".into(), ..Default::default() }
    }

    #[test]
    fn the_four_modes_from_two_screens() {
        let two = vec![out("eDP-1", true, 0), out("HDMI-A-1", false, 0)];
        let on = |v: Vec<Out>| v.iter().filter(|o| o.on).map(|o| o.name.clone()).collect::<Vec<_>>();
        assert_eq!(on(with_mode(&two, DMode::Pc).unwrap()), ["eDP-1"]);
        assert_eq!(on(with_mode(&two, DMode::Second).unwrap()), ["HDMI-A-1"]);
        let ext = with_mode(&two, DMode::Extend).unwrap();
        assert_eq!(on(ext.clone()), ["eDP-1", "HDMI-A-1"]);
        assert_eq!(ext[1].x, 1920, "the screen that was off goes to the right");
        assert_eq!(mode_now(&two, false), Some(DMode::Pc));
        assert_eq!(mode_now(&vec![out("eDP-1", true, 0)], false), None, "one screen: no mode row");
        assert_eq!(mode_now(&vec![out("DP-1", true, 0)], false), None, "one desktop screen is not «second screen only»");
    }

    #[test]
    fn never_zero_screens_and_nothing_to_choose_alone() {
        for one in [vec![out("eDP-1", true, 0)], vec![out("DP-1", true, 0)]] {
            for m in [DMode::Pc, DMode::Extend, DMode::Second, DMode::Duplicate] {
                assert!(with_mode(&one, m).is_none(), "{m:?} with one screen ({})", one[0].name);
            }
        }
        let desktop = vec![out("DP-1", true, 0), out("DP-2", false, 0)];
        assert!(with_mode(&desktop, DMode::Pc).is_none() && with_mode(&desktop, DMode::Second).is_none(), "no laptop panel: only extend");
        for set in [vec![out("eDP-1", false, 0), out("DP-1", false, 0)], vec![out("eDP-1", true, 0), out("DP-1", true, 1920)]] {
            for m in [DMode::Pc, DMode::Extend, DMode::Second, DMode::Duplicate] {
                if let Some(v) = with_mode(&set, m) {
                    assert!(v.iter().any(|o| o.on), "{m:?} switched every screen off");
                }
            }
        }
    }
}
