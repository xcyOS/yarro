// Настройки → композитор: всё, что syndr описывает в своей схеме (`syndr msg settings schema`), —
// флажки, числа и выбор из слов. Страница рисуется из схемы, поэтому новая опция syndr появляется
// здесь сама. Правки идут в settings.toml syndr (поверх его config.toml) и применяются сразу;
// круговая стрелка возвращает значение из конфига или заводское. Клавиши и жесты — на своих страницах.

use crate::app::{App, SKind, State};
use crate::font::PX;
use crate::gfx::{BoxStyle, R};
use crate::ui::{Act, Cur, Tone, Ui};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool,
    Int,
    Float,
    Str,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub key: String,
    pub section: String,
    pub kind: Kind,
    pub default: Value,
    pub doc: String,
    /// слова для выбора (из описания: "center", "top", …); пусто — строку правят в config.toml
    pub choices: Vec<String>,
}

#[derive(Default)]
pub struct SynPage {
    pub items: Vec<Item>,
    pub sections: Vec<String>,
    pub sec: usize,
    /// значение и «задано здесь» (в settings.toml) для ключей открытого раздела
    pub vals: HashMap<String, (Value, bool)>,
    pub err: String,
    pub loaded: bool,
}

const ROW: i32 = 46;

/// разделы, где не флажки и числа, а свои страницы или таблицы
fn skipped(section: &str) -> bool {
    let root = section.split('.').next().unwrap_or("");
    matches!(root, "keybindings" | "mouse" | "gestures" | "touch" | "bindings" | "env") || section == "navigation.bookmarks"
}

/// слова в кавычках из описания — варианты значения, если среди них есть заводское
pub fn choices(doc: &str, default: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for (i, part) in doc.split('"').enumerate() {
        let word = i % 2 == 1 && !part.is_empty() && part.len() <= 24 && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_+.".contains(c));
        if word && !out.iter().any(|w| w == part) {
            out.push(part.to_string());
        }
    }
    match default.as_str() {
        Some(d) if out.len() >= 2 && out.iter().any(|w| w == d) => out,
        _ => vec![],
    }
}

/// схема syndr → строки страницы (без привязок, списков и таблиц)
pub fn items(schema: &Value) -> Vec<Item> {
    let mut out = vec![];
    for s in schema["settings"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let section = s["section"].as_str().unwrap_or("").to_string();
        if skipped(&section) {
            continue;
        }
        let kind = match s["kind"].as_str().unwrap_or("") {
            "bool" => Kind::Bool,
            "int" => Kind::Int,
            "float" => Kind::Float,
            "string" => Kind::Str,
            _ => continue,
        };
        let doc = s["doc"].as_str().unwrap_or("").to_string();
        let default = s["default"].clone();
        out.push(Item { key: s["key"].as_str().unwrap_or("").into(), choices: if kind == Kind::Str { choices(&doc, &default) } else { vec![] }, section, kind, default, doc });
    }
    out
}

fn sections(items: &[Item]) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for i in items {
        if !v.contains(&i.section) {
            v.push(i.section.clone());
        }
    }
    v
}

/// шаг числа: по величине заводского значения (нет его — по текущему)
pub fn step(kind: Kind, default: f64, cur: f64) -> f64 {
    let m = if default != 0.0 { default.abs() } else { cur.abs() };
    match kind {
        Kind::Int if m < 20.0 => 1.0,
        Kind::Int if m < 200.0 => 5.0,
        Kind::Int if m < 2000.0 => 50.0,
        Kind::Int => 500.0,
        _ if m <= 1.0 => 0.05,
        _ if m <= 10.0 => 0.5,
        _ if m <= 100.0 => 1.0,
        _ => 10.0,
    }
}

/// новое число: на шаг вверх или вниз, без хвостов двоичной дроби
pub fn stepped(kind: Kind, default: &Value, cur: &Value, up: bool) -> Value {
    let v = cur.as_f64().unwrap_or(0.0);
    let s = step(kind, default.as_f64().unwrap_or(0.0), v);
    let n = ((v / s).round() + if up { 1.0 } else { -1.0 }) * s;
    match kind {
        Kind::Int => json!(n.round() as i64),
        _ => json!((n * 1000.0).round() / 1000.0),
    }
}

fn shown(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "—".into(),
        Value::Number(n) => n.as_f64().map(|f| if f.fract() == 0.0 { format!("{f:.0}") } else { format!("{}", (f * 1000.0).round() / 1000.0) }).unwrap_or_else(|| n.to_string()),
        v => v.to_string(),
    }
}

/// подпись: последнее слово ключа, подчёркивания — пробелы
fn label(key: &str) -> String {
    key.rsplit('.').next().unwrap_or(key).replace('_', " ")
}

/// первое предложение описания: строка подсказки
fn first_sentence(doc: &str) -> &str {
    let end = doc.find(". ").map(|i| i + 1).unwrap_or(doc.len());
    &doc[..end]
}

pub fn tab(ui: &mut Ui, st: &State, b: R) {
    let t = ui.t;
    let p = &st.syn;
    let mut y = crate::settings::title(ui, b.x, b.y, b.w, "композитор syndr: всё, что он умеет, меняется здесь");
    if !p.loaded {
        ui.text_in(PX, R::new(b.x, y, b.w, 20), "syndr не запущен: эта страница для сеанса syndr", t.text_faint);
        return;
    }
    if !p.err.is_empty() {
        let e = ui.f.elide(PX, &p.err, b.w);
        ui.cv.text_in(ui.f, PX, R::new(b.x, y, b.w, 20), &e, t.ember);
        y += 24;
    }
    // разделы: кнопки по ширине надписи, переносятся в следующий ряд
    let mut x = b.x;
    for (i, s) in p.sections.iter().enumerate() {
        let name = if s.is_empty() { "general" } else { s.as_str() };
        let w = ui.f.width(PX, name) + 20;
        if x + w > b.right() {
            x = b.x;
            y += 30;
        }
        ui.button(R::new(x, y, w, 24), name, "", Tone::Ghost, p.sec == i, true, Act::SynSec(i as u16));
        x += w + 6;
    }
    y += 36;
    let Some(sec) = p.sections.get(p.sec) else { return };
    let reset_w = 28;
    for (i, it) in p.items.iter().enumerate().filter(|(_, it)| &it.section == sec) {
        let (v, here) = p.vals.get(&it.key).cloned().unwrap_or((it.default.clone(), false));
        let w = b.w - reset_w - 6;
        let hint = ui.f.elide(PX, first_sentence(&it.doc), w - 26);
        let name = label(&it.key);
        let at = i as u16;
        match it.kind {
            Kind::Bool => ui.toggle(R::new(b.x, y, w, 40), &name, &hint, v.as_bool().unwrap_or(false), Act::Syn(at, "flip")),
            Kind::Int | Kind::Float => {
                let r = R::new(b.x, y, w, 26);
                let hov = ui.hover(r);
                ui.cv.pxbox(r, &BoxStyle::new(if hov { t.surface_hi } else { t.surface }, if hov { t.red } else { t.border }).bevel(true));
                ui.cv.text_in(ui.f, PX, R::new(r.x + 8, r.y, r.w - 120, r.h), &name, t.text_dim);
                let (l, rr) = (R::new(r.right() - 100, r.y + 2, 16, r.h - 4), R::new(r.right() - 18, r.y + 2, 16, r.h - 4));
                for (bx, icon) in [(l, "left"), (rr, "right")] {
                    ui.cv.icon(icon, bx.x + 1, bx.cy() - 7, 2, if ui.hover(bx) { t.ember } else { t.red });
                }
                ui.zone(r, Act::Syn(at, "up"), Cur::Pointer);
                ui.zone(l, Act::Syn(at, "down"), Cur::Pointer);
                ui.zone(rr, Act::Syn(at, "up"), Cur::Pointer);
                ui.cv.text_center(ui.f, PX, R::new(l.right(), r.y, rr.x - l.right(), r.h), &shown(&v), t.text);
                ui.cv.text_in(ui.f, PX, R::new(b.x + 8, y + 26, w - 8, 18), &hint, t.text_faint);
            }
            Kind::Str => {
                if it.choices.is_empty() {
                    ui.cv.text_in(ui.f, PX, R::new(b.x + 8, y, w / 2, 26), &name, t.text_dim);
                    let val = ui.f.elide(PX, &shown(&v), w / 2 - 8);
                    ui.cv.text_right(ui.f, PX, R::new(b.x, y, w, 26), &val, t.text_faint);
                } else {
                    let val = shown(&v);
                    crate::settings::opt_btn(ui, R::new(b.x, y, w, 26), &name, &val, Act::Syn(at, "next"));
                }
                ui.cv.text_in(ui.f, PX, R::new(b.x + 8, y + 26, w - 8, 18), &hint, t.text_faint);
            }
        }
        if here {
            ui.button(R::new(b.right() - reset_w, y + 1, reset_w, 24), "", "reboot", Tone::Ghost, false, true, Act::Syn(at, "reset"));
        }
        y += ROW;
    }
    y += 6;
    ui.cv.icon("reboot", b.x + 2, y + 3, 2, t.text_faint);
    ui.text_in(PX, R::new(b.x + 24, y, b.w - 24, 20), "возвращает значение из config.toml или заводское", t.text_faint);
}

impl App {
    /// схема и значения открытого раздела у syndr (при открытии страницы и смене раздела)
    pub fn syn_open(&mut self) {
        let p = &mut self.st.syn;
        if !crate::syndr::active() {
            p.loaded = false;
            return;
        }
        if p.items.is_empty() {
            match crate::syndr::schema() {
                Ok(s) => {
                    p.items = items(&s);
                    p.sections = sections(&p.items);
                }
                Err(e) => {
                    p.err = e;
                    return;
                }
            }
        }
        p.loaded = true;
        self.syn_load_section();
    }

    fn syn_load_section(&mut self) {
        let p = &mut self.st.syn;
        let Some(sec) = p.sections.get(p.sec).cloned() else { return };
        p.vals.clear();
        for it in p.items.iter().filter(|it| it.section == sec) {
            if let Ok(e) = crate::syndr::get(&it.key) {
                p.vals.insert(it.key.clone(), (e.value, e.source == "settings"));
            }
        }
    }

    pub fn syn_click(&mut self, a: &Act) {
        match a {
            Act::SynSec(i) => {
                self.st.syn.sec = *i as usize;
                self.st.syn.err.clear();
                self.syn_load_section();
            }
            Act::Syn(i, op) => {
                let p = &self.st.syn;
                let Some(it) = p.items.get(*i as usize).cloned() else { return };
                let cur = p.vals.get(&it.key).map(|v| v.0.clone()).unwrap_or_else(|| it.default.clone());
                let new = match *op {
                    "flip" => Some(json!(!cur.as_bool().unwrap_or(false))),
                    "up" | "down" => Some(stepped(it.kind, &it.default, &cur, *op == "up")),
                    "next" => {
                        let j = it.choices.iter().position(|c| Some(c.as_str()) == cur.as_str()).map(|j| (j + 1) % it.choices.len()).unwrap_or(0);
                        it.choices.get(j).map(|c| json!(c))
                    }
                    _ => None,
                };
                if new.is_none() && *op != "reset" {
                    return;
                }
                match crate::syndr::apply(&[(it.key.clone(), new)]) {
                    Ok(v) => {
                        self.st.syn.err.clear();
                        for e in v {
                            self.st.syn.vals.insert(e.key, (e.value, e.source == "settings"));
                        }
                    }
                    Err(e) => self.st.syn.err = e,
                }
            }
            _ => return,
        }
        self.dirty(&SKind::Modal);
    }
}

/// страница с открытым разделом snap для `yarrod shot settings:syndr`
pub fn mock() -> SynPage {
    let schema = json!({"settings": [
        {"key": "mod_key", "section": "", "group": "General", "kind": "string", "default": "super", "doc": "Window manager modifier: \"super\", \"alt\", or \"mod3\"."},
        {"key": "snap.enabled", "section": "snap", "group": "", "kind": "bool", "default": true, "doc": "Windows snap to each other's edges while you drag them."},
        {"key": "snap.gap", "section": "snap", "group": "", "kind": "float", "default": 12.0, "doc": "Gap between snapped windows, in logical pixels."},
        {"key": "snap.distance", "section": "snap", "group": "", "kind": "float", "default": 24.0, "doc": "How close an edge has to come before it snaps."},
        {"key": "snap.cluster_mode", "section": "snap", "group": "", "kind": "string", "default": "edges", "doc": "What snaps: \"edges\" or \"centers\"."},
        {"key": "zoom.step", "section": "zoom", "group": "", "kind": "float", "default": 0.1, "doc": "Zoom per key press."},
        {"key": "backend.explicit_sync", "section": "backend", "group": "", "kind": "bool", "default": true, "doc": "Offer linux-drm-syncobj-v1."}
    ], "output_fields": []});
    let items = items(&schema);
    let sections = sections(&items);
    let mut vals = HashMap::new();
    vals.insert("snap.gap".to_string(), (json!(8.0), true));
    SynPage { sec: sections.iter().position(|s| s == "snap").unwrap_or(0), items, sections, vals, err: String::new(), loaded: true }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_come_from_quoted_words_with_the_default_among_them() {
        let doc = "Window manager modifier: \"super\", \"alt\", or \"mod3\" (remap a key onto mod3 in your keymap first).";
        assert_eq!(choices(doc, &json!("super")), ["super", "alt", "mod3"]);
        // the default is not among the words: free text, edited in config.toml
        assert!(choices(doc, &json!("hyper")).is_empty());
        assert!(choices("A command, e.g. \"spawn grim - | wl-copy\".", &json!("")).is_empty());
    }

    #[test]
    fn numbers_step_by_their_size_without_float_tails() {
        assert_eq!(stepped(Kind::Float, &json!(0.3), &json!(0.3), true), json!(0.35));
        assert_eq!(stepped(Kind::Float, &json!(12.0), &json!(12.0), false), json!(11.0));
        assert_eq!(stepped(Kind::Int, &json!(4), &json!(4), true), json!(5));
        assert_eq!(stepped(Kind::Int, &json!(300), &json!(300), true), json!(350));
    }

    #[test]
    fn the_schema_becomes_rows_without_bindings_or_tables() {
        let schema = json!({"settings": [
            {"key": "snap.gap", "section": "snap", "group": "", "kind": "float", "default": 12.0, "doc": "Gap."},
            {"key": "focus_placement", "section": "", "group": "General", "kind": "string", "default": "center", "doc": "Where: \"center\", \"top\"."},
            {"key": "keybindings.mod+q", "section": "keybindings", "group": "", "kind": "binding", "default": "close-window", "doc": ""},
            {"key": "autostart", "section": "", "group": "General", "kind": "list", "default": [], "doc": ""}
        ], "output_fields": []});
        let rows = items(&schema);
        assert_eq!(rows.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["snap.gap", "focus_placement"]);
        assert_eq!(rows[1].choices, ["center", "top"]);
        assert_eq!(sections(&rows), ["snap", ""]);
    }
}
