// Меню программ и буфер обмена: шапка, поиск, список, строка подсказок.
// Tab переключает режим. Частые программы — выше. В поиске ещё и действия системы
// («сон», «заблокировать», «настройки»…), открытые окна, места в настройках («vrr» → экраны)
// и калькулятор («2+2»). Префиксы: «=» считать, «>» команда в терминале, «/» файлы в домашней
// папке, «?» только настройки. В буфере: закреплённое сверху (хранится копией, переживает
// очистку и ротацию cliphist), Ctrl+P — закрепить, Del — удалить. Ctrl+A выделяет поиск,
// Ctrl+C копирует выделенное (или ответ калькулятора).

use crate::app::{App, Modal, Msg, SKind, State};
use crate::config;
use crate::font::PX;
use crate::gfx::{BoxStyle, Img, R};
use crate::icons::{exec_argv, App as DApp};
use crate::niri::Win;
use crate::ui::{Act, Cur, Field, Tone, Ui};
use calloop::channel::Sender;
use smithay_client_toolkit::seat::keyboard::{KeyEvent, Keysym};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

pub const SIZE: (i32, i32) = (648, 478);
const ROW: i32 = 30;
pub const ROWS: usize = 11;
/// миниатюра картинки из буфера в строке списка
const TW: i32 = 48;
const TH: i32 = 24;
/// больше картинок за одно открытие не декодируем
const MAX_THUMBS: usize = 60;

#[derive(Clone, Debug)]
pub enum Kind {
    App(usize),
    Clip(String),
    Pin(String),
    Sys(&'static str),
    /// ответ калькулятора (текст, который копируется)
    Calc(String),
    /// открытое окно niri
    Win(u64),
    /// вкладка настроек
    Setting(&'static str),
    /// эмодзи (его знак копируется)
    Emoji(String),
    /// команда в терминале
    Cmd(String),
    File(PathBuf),
    /// действие из манифеста интеграции (integrations.rs): номер в LState::acts
    Act(usize),
    /// действие из .desktop программы: (номер программы, номер действия)
    DAct(usize, usize),
    /// «почему?» (why.rs): куда вести — «popup X» или вкладка настроек
    Why(&'static str),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub kind: Kind,
    pub name: String,
    pub sub: String,
    pub icon: String,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Pin {
    pub id: String,
    pub file: String,
    pub mime: String,
    pub image: bool,
    pub name: String,
    pub ts: i64,
}

#[derive(Default)]
pub struct LState {
    /// «почему?»: необычное сейчас (why.rs), собирается при открытии
    pub why: Vec<crate::why::Reason>,
    pub field: Field,
    pub cur: usize,
    pub scroll: usize,
    pub clip: bool,
    pub clip_lines: Vec<String>,
    pub pins: Vec<Pin>,
    pub confirm_wipe: Option<Instant>,
    pub items: Vec<Item>,
    pub counts: HashMap<String, u32>,
    /// когда приложение запускали в последний раз (секунды Unix): недавнее выше давнего при равном числе запусков
    pub last: HashMap<String, u64>,
    /// найденные файлы для «/»: запрос, на который они найдены, и сами пути
    pub files: (String, Vec<PathBuf>),
    /// номер поиска файлов: старые нити видят, что их запрос устарел, и бросают обход
    pub fgen: Arc<AtomicU64>,
    /// миниатюры картинок буфера (ключ — thumb_key; None — не картинка или не декодируется).
    /// Только в памяти и только пока лаунчер открыт: на диске картинка пережила бы `cliphist wipe`
    pub thumbs: HashMap<String, Option<Img>>,
    /// номер нити миниатюр: закрыли лаунчер — старая нить бросает работу
    pub tgen: Arc<AtomicU64>,
    /// действия из манифестов интеграций; читаются при открытии лаунчера
    pub acts: Vec<crate::integrations::Action>,
    /// Alt+Enter показал действия этой строки (её название): Esc возвращает к обычному списку, набор текста — тоже
    pub actions_of: Option<String>,
    /// рабочие столы niri (id, номер) на момент набора: для «workspace 2»
    pub ws_idx: Vec<(u64, u32)>,
}

/// откуда взять картинку для миниатюры
enum Src {
    Line(String),
    File(PathBuf),
}

/// у картинки из cliphist в списке вместо текста «[[ binary data 23 KiB png 1920x1080 ]]»
fn is_binary(name: &str) -> bool {
    name.starts_with("[[ binary")
}

/// «[[ binary data 23 KiB png 1920x1080 ]]» → «png 1920x1080 · 23 KiB»
fn binary_label(name: &str) -> Option<String> {
    let inner = name.trim().strip_prefix("[[ binary data")?.strip_suffix("]]")?.trim();
    let mut it = inner.split_whitespace();
    let size = format!("{} {}", it.next()?, it.next()?);
    let rest = it.collect::<Vec<_>>().join(" ");
    Some(if rest.is_empty() { size } else { format!("{rest} · {size}") })
}

/// ключ миниатюры строки списка: у записи cliphist — её номер, у закреплённой — «p:» и id
pub fn thumb_key(l: &LState, k: &Kind) -> Option<String> {
    match k {
        Kind::Clip(line) if is_binary(line.split_once('\t').map(|x| x.1).unwrap_or(line)) => Some(line.split('\t').next().unwrap_or("").to_string()),
        Kind::Pin(id) if l.pins.iter().any(|p| p.id == *id && p.image) => Some(format!("p:{id}")),
        _ => None,
    }
}

const SYS: &[(&str, &str, &str)] = &[
    ("lock", "заблокировать", "lock"),
    ("sleep", "сон", "moon"),
    ("logout", "выйти из сеанса", "exit"),
    ("reboot", "перезагрузка", "reboot"),
    ("poweroff", "выключить", "power"),
    ("settings", "настройки шелла", "gear"),
    ("clipboard", "буфер обмена", "copy"),
    ("stacking", "режим стол / лента", "float"),
    ("edit", "расставить виджеты", "grid"),
    ("keys", "все сочетания клавиш", "keys"),
];

/// «help», «клавиши»… — сразу строка «все сочетания клавиш» (WH4), даже если слово не похоже на её название
const HELP_WORDS: &[&str] = &["help", "keys", "shortcuts", "hotkeys", "помощь", "клавиши", "справка", "مساعدة", "اختصارات"]; // i18n-ok

/// «workspace 2», «ws 2», «стол 2»: номер рабочего стола из запроса (WH5)
pub(crate) fn ws_query(q: &str) -> Option<u32> {
    let mut w = q.split_whitespace();
    let (a, b) = (w.next()?, w.next()?);
    if w.next().is_some() || !matches!(a, "workspace" | "ws" | "стол" | "مساحة") { // i18n-ok
        return None;
    }
    b.parse().ok()
}

fn clip_dir() -> std::path::PathBuf {
    config::data_dir().join("yarro-clip")
}

/// папка закреплённого: только своя (0700) — там бывают пароли и ключи; старая папка с правами
/// по умолчанию закрывается при первой записи
fn clip_dir_private() -> std::path::PathBuf {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let d = clip_dir();
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&d);
    let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700));
    d
}

/// совпадение с прощением (Y1): сначала как набрано; если ничего — буквы без значков, потом запрос в другой раскладке
/// (чуть ниже, ×0.9), потом одна опечатка в начале слова (30: выше «буквы по порядку», ниже подстроки)
fn score(hay: &str, q: &str) -> i32 {
    let s = score_exact(hay, q);
    if s > 0 || q.is_empty() {
        return s;
    }
    let (fh, fq) = (crate::searchfold::fold(hay), crate::searchfold::fold(q));
    let s = score_exact(&fh, &fq);
    if s > 0 {
        return s;
    }
    for alt in crate::searchfold::layout_alts(q) {
        let s = score_exact(&fh, &crate::searchfold::fold(&alt));
        if s > 0 {
            return s * 9 / 10;
        }
    }
    if crate::searchfold::typo_prefix(&fh, &fq) {
        30
    } else {
        0
    }
}

fn score_exact(hay: &str, q: &str) -> i32 {
    let hay = hay.to_lowercase();
    if q.is_empty() {
        return 1;
    }
    if hay.starts_with(q) {
        return 100;
    }
    // совпадение в начале любого слова весит больше, чем где-то внутри: смотрим все вхождения,
    // а не первое («s» в «Visual Studio Code» — это «Studio», а не середина «Visual»)
    if hay.contains(q) {
        let at_word_start = hay.match_indices(q).any(|(i, _)| matches!(hay[..i].chars().last(), Some(' ') | Some('-') | Some('_') | Some('.')));
        return if at_word_start { 80 } else { 60 };
    }
    // инициалы слов: «vsc» → Visual Studio Code, «gc» → Google Chrome (от двух букв: одна буква — не сокращение)
    if q.chars().count() >= 2 {
        let initials: String = hay.split(|c: char| !c.is_alphanumeric()).filter_map(|w| w.chars().next()).collect();
        if initials.starts_with(q) {
            return 70;
        }
    }
    let qc: Vec<char> = q.chars().collect();
    let mut j = 0;
    for ch in hay.chars() {
        if j < qc.len() && ch == qc[j] {
            j += 1;
        }
    }
    if j == qc.len() {
        20
    } else {
        0
    }
}

impl LState {
    pub fn open(&mut self, clip: bool, apps: &[DApp], wins: &[Win]) {
        self.field.clear();
        self.cur = 0;
        self.scroll = 0;
        self.clip = clip;
        self.confirm_wipe = None;
        self.counts = std::fs::read_to_string(config::state_dir().join("launch.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        self.last = std::fs::read_to_string(config::state_dir().join("launch-last.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        self.load_pins();
        self.files = (String::new(), vec![]);
        self.acts = crate::integrations::load().actions;
        self.refresh(apps, wins);
    }
    pub fn set_mode(&mut self, clip: bool, apps: &[DApp], wins: &[Win]) {
        self.clip = clip;
        self.cur = 0;
        self.scroll = 0;
        self.refresh(apps, wins);
    }
    /// выбранная строка всегда в видимой части списка
    pub fn keep_visible(&mut self) {
        if self.cur < self.scroll {
            self.scroll = self.cur;
        }
        if self.cur >= self.scroll + ROWS {
            self.scroll = self.cur + 1 - ROWS;
        }
    }
    /// миниатюры картинок, которых ещё нет: одна нить по очереди, сначала закреплённые
    pub fn thumbs_start(&mut self, tx: Sender<Msg>) {
        let pins = self.pins.iter().filter(|p| p.image).map(|p| (format!("p:{}", p.id), Src::File(clip_dir().join(&p.file))));
        let lines = self.clip_lines.iter().filter_map(|l| thumb_key(self, &Kind::Clip(l.clone())).map(|k| (k, Src::Line(l.clone()))));
        let jobs: Vec<(String, Src)> = pins.chain(lines).filter(|(k, _)| !self.thumbs.contains_key(k)).take(MAX_THUMBS).collect();
        if jobs.is_empty() {
            return;
        }
        let my = self.tgen.fetch_add(1, Ordering::Relaxed) + 1;
        let gen = self.tgen.clone();
        let _ = std::thread::Builder::new().name("clip-thumbs".into()).spawn(move || {
            for (k, src) in jobs {
                if gen.load(Ordering::Relaxed) != my {
                    break;
                }
                let data = match &src {
                    Src::Line(l) => cliphist(&["decode"], l),
                    Src::File(p) => yarro_px::paths::read_capped(p, crate::icons::MAX_FILE).unwrap_or_default(),
                };
                let img = mime_of(&data).0.starts_with("image/").then(|| crate::icons::decode(&data, crate::icons::MAX_DECODE)).flatten().map(|d| {
                    // «как обложка»: середина картинки в пропорциях клетки
                    let (x, y, cw, ch) = crate::wall::cover_rect(d.width(), d.height(), TW as u32, TH as u32);
                    crate::icons::from_rgba(&d.crop_imm(x, y, cw, ch).thumbnail_exact(TW as u32, TH as u32).to_rgba8())
                });
                drop(data);
                if tx.send(Msg::ClipThumb(k, img)).is_err() {
                    break;
                }
            }
            yarro_px::trim_heap();
        });
    }
    /// лаунчер закрыт: миниатюры — из памяти, нить — бросить
    pub fn thumbs_free(&mut self) {
        self.tgen.fetch_add(1, Ordering::Relaxed);
        self.thumbs = HashMap::new();
    }

    pub fn load_pins(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let d = clip_dir();
        // папка от старых версий (права по умолчанию) закрывается и без новой записи
        if std::fs::metadata(&d).is_ok_and(|m| m.permissions().mode() & 0o077 != 0) {
            let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700));
        }
        self.pins = std::fs::read_to_string(d.join("index.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    }

    /// вес выбора строки (WH7): как у программ — сколько раз и как недавно
    fn picked(&self, k: &Kind) -> f32 {
        pick_key(k, &self.acts).map(|key| frecency(*self.counts.get(&key).unwrap_or(&0), self.last.get(&key).copied(), now_secs())).unwrap_or(0.0)
    }

    /// список действий строки `i`: у программы — её действия из .desktop, у файла — открыть папку и скопировать путь.
    /// Нечего показать — пустой список со словами «у этого нет своих действий», Esc назад
    pub fn show_actions(&mut self, i: usize, apps: &[DApp]) {
        let Some(it) = self.items.get(i).cloned() else { return };
        self.items = action_items(&it, apps);
        self.actions_of = Some(it.name);
        self.cur = 0;
        self.scroll = 0;
    }

    pub fn refresh(&mut self, apps: &[DApp], wins: &[Win]) {
        let q = self.field.text.trim().to_lowercase();
        let mut out: Vec<Item> = vec![];
        if !self.clip {
            if let Some(items) = self.prefixed(&q) {
                self.items = items;
                self.cur = self.cur.min(self.items.len().saturating_sub(1));
                return;
            }
        }
        if self.clip {
            for p in &self.pins {
                if all_words(&p.name, &q) {
                    out.push(Item { kind: Kind::Pin(p.id.clone()), name: p.name.clone(), sub: if p.image { "картинка".into() } else { String::new() }, icon: "pin".into() });
                }
            }
            let same = |n: &str| self.pins.iter().any(|p| p.name == n || (n.chars().count() > 40 && p.name.starts_with(&n.chars().take(40).collect::<String>())));
            for l in &self.clip_lines {
                let name = l.split_once('\t').map(|x| x.1).unwrap_or(l).split_whitespace().collect::<Vec<_>>().join(" ");
                if !all_words(&name, &q) || same(&name) {
                    continue;
                }
                let img = is_binary(&name);
                let sub = if img { "картинка".to_string() } else { clip_tag(&name) };
                out.push(Item { kind: Kind::Clip(l.clone()), name, sub, icon: String::new() });
                if out.len() > 120 {
                    break;
                }
            }
        } else {
            let mut scored: Vec<(f32, usize)> = vec![];
            for (i, a) in apps.iter().enumerate() {
                let s = (score(&a.name, &q) as f32)
                    .max(score(&a.generic, &q) as f32 * 0.8)
                    .max(score(&a.keywords, &q) as f32 * 0.6)
                    .max(score(&a.comment, &q) as f32 * 0.3)
                    .max(score(&a.id, &q) as f32 * 0.5);
                if s > 0.0 {
                    let used = frecency(*self.counts.get(&a.id).unwrap_or(&0), self.last.get(&a.id).copied(), now_secs());
                    scored.push((s + used * if q.is_empty() { 1.0 } else { 0.25 }, i));
                }
            }
            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(apps[a.1].name.cmp(&apps[b.1].name)));
            // «workspace 2»: окна этого рабочего стола, и только они
            if let Some(n) = ws_query(&q) {
                let ids: Vec<u64> = self.ws_idx.iter().filter(|w| w.1 == n).map(|w| w.0).collect();
                self.items = wins
                    .iter()
                    .filter(|w| w.ws.is_some_and(|id| ids.contains(&id)))
                    .map(|w| Item { kind: Kind::Win(w.id), name: w.title.clone(), sub: crate::tf!("окно · {}", "window · {}", "janela · {}", w.app_id), icon: w.app_id.clone() })
                    .collect();
                self.cur = self.cur.min(self.items.len().saturating_sub(1));
                return;
            }
            // «почему?»: всё необычное сейчас — что и почему, строка ведёт туда, где это меняют (Y7)
            if crate::why::WORDS.contains(&q.as_str()) {
                if self.why.is_empty() {
                    out.push(Item { kind: Kind::Why("diag"), name: "всё как обычно".into(), sub: crate::tf!("ничего необычного: звук, сеть, уведомления и здоровье в порядке", "nothing unusual: sound, network, notifications and health are fine", "nada incomum: som, rede, notificações e saúde estão bem"), icon: "check".into() });
                }
                for w in &self.why {
                    out.push(Item { kind: Kind::Why(w.go), name: w.what.clone(), sub: format!("{} · {}", w.why, w.fix), icon: w.icon.into() });
                }
            }
            if HELP_WORDS.contains(&q.as_str()) {
                out.push(Item { kind: Kind::Sys("keys"), name: "все сочетания клавиш".into(), sub: "система".into(), icon: "keys".into() });
            }
            if !q.is_empty() {
                if crate::calc::looks_like(&q) || crate::units::convert(&q).is_some() {
                    out.extend(calc_item(&q));
                }
                let mut sys: Vec<Item> = vec![];
                for (id, name, icon) in SYS {
                    if (score(name, &q) >= 60 || score(crate::i18n::tr(name), &q) >= 60) && !(*id == "keys" && HELP_WORDS.contains(&q.as_str())) {
                        sys.push(Item { kind: Kind::Sys(id), name: name.to_string(), sub: "система".into(), icon: icon.to_string() });
                    }
                }
                sys.sort_by(|a, b| self.picked(&b.kind).total_cmp(&self.picked(&a.kind)));
                out.extend(sys);
            }
            // действия внутри программ и интеграций: только по запросу от двух букв, после системных и перед самими программами
            if q.chars().count() >= 2 {
                let mut acts: Vec<(i32, Item)> = vec![];
                for (i, a) in self.acts.iter().enumerate() {
                    let shown = if a.builtin { crate::i18n::tr(&a.title).to_string() } else { a.title.clone() };
                    let s = score(&shown, &q).max(score(&a.title, &q)).max((score(&a.keywords, &q) as f32 * 0.85) as i32);
                    if s >= 60 {
                        acts.push((s, Item { kind: Kind::Act(i), name: shown, sub: crate::tf!("действие · {}", "action · {}", "ação · {}", a.from), icon: a.icon.clone() }));
                    }
                }
                for (i, app) in apps.iter().enumerate() {
                    for (j, (name, _)) in app.actions.iter().enumerate() {
                        let full = format!("{}: {}", app.name, name);
                        let s = score(&full, &q).max(score(name, &q));
                        if s >= 60 {
                            acts.push((s - 5, Item { kind: Kind::DAct(i, j), name: full, sub: crate::tf!("действие программы", "app action", "ação do app"), icon: app.icon.clone() }));
                        }
                    }
                }
                // чаще и недавнее выбранное — выше (WH7): вес выбора поверх совпадения
                acts.sort_by(|a, b| (b.0 as f32 + self.picked(&b.1.kind) * 2.0).total_cmp(&(a.0 as f32 + self.picked(&a.1.kind) * 2.0)).then(a.1.name.cmp(&b.1.name)));
                out.extend(acts.into_iter().take(6).map(|x| x.1));
            }
            for (_, i) in scored.into_iter().take(80) {
                let a = &apps[i];
                out.push(Item { kind: Kind::App(i), name: a.name.clone(), sub: if a.generic.is_empty() { a.comment.clone() } else { a.generic.clone() }, icon: a.icon.clone() });
            }
            if !q.is_empty() {
                // открытые окна — по заголовку и программе; после программ: запуск чаще
                for w in wins.iter().filter(|w| score(&w.title, &q) >= 60 || score(&w.app_id, &q) >= 60).take(8) {
                    out.push(Item { kind: Kind::Win(w.id), name: w.title.clone(), sub: crate::tf!("окно · {}", "window · {}", "janela · {}", w.app_id), icon: w.app_id.clone() });
                }
                let mut sets = settings_items(&q, 60);
                // вкладки, которые открывают часто, — первыми среди равных (стабильная сортировка сохраняет порядок совпадений)
                sets.sort_by(|a, b| self.picked(&b.kind).total_cmp(&self.picked(&a.kind)));
                out.extend(sets.into_iter().take(3));
                // файлы по имени: после программ и настроек, подпись — где лежит
                if q.chars().count() >= 2 && self.files.0 == q {
                    for f in self.files.1.iter().take(8) {
                        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        out.push(Item { kind: Kind::File(f.clone()), name, sub: crate::tf!("файл · {}", "file · {}", "arquivo · {}", yarro_px::paths::pretty(f.parent().unwrap_or(f))), icon: file_icon(f).into() });
                    }
                }
            }
        }
        self.items = out;
        self.cur = self.cur.min(self.items.len().saturating_sub(1));
    }
}

impl LState {
    /// строки для запроса с префиксом (= > / ?); None — префикса нет, обычный поиск
    fn prefixed(&self, q: &str) -> Option<Vec<Item>> {
        let mut c = q.chars();
        let p = c.next()?;
        let rest = c.as_str().trim();
        Some(match p {
            '=' => calc_item(q).into_iter().collect(),
            '>' if !rest.is_empty() => {
                // команду показываем как набрана (без нижнего регистра)
                let cmd = self.field.text.trim().trim_start_matches('>').trim().to_string();
                vec![Item { kind: Kind::Cmd(cmd.clone()), name: cmd, sub: "выполнить в терминале".into(), icon: "term".into() }]
            }
            '>' => vec![],
            '?' => settings_items(rest, 20),
            ':' => crate::emoji::search(rest, 40).into_iter().map(|e| Item { kind: Kind::Emoji(e.ch.to_string()), name: format!("{}  {}", e.ch, crate::emoji::name(&e)), sub: "Enter — скопировать".into(), icon: "copy".into() }).collect(),
            '/' => {
                if self.files.0 != rest {
                    return Some(vec![]);
                }
                self.files.1.iter().map(|f| {
                    let shown = yarro_px::paths::pretty(f);
                    let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    Item { kind: Kind::File(f.clone()), name, sub: shown, icon: file_icon(f).into() }
                }).collect()
            }
            _ => return None,
        })
    }
}

fn calc_item(q: &str) -> Option<Item> {
    // «5 km in miles»: перевод единиц, а не выражение
    if let Some(s) = crate::units::convert(q.trim_start_matches('=')) {
        return Some(Item { kind: Kind::Calc(s.clone()), name: format!("= {s}"), sub: "Enter — скопировать".into(), icon: "calc".into() });
    }
    let v = crate::calc::eval(q)?;
    let s = crate::calc::format(v);
    Some(Item { kind: Kind::Calc(s.clone()), name: format!("= {s}"), sub: "Enter — скопировать".into(), icon: "calc".into() })
}

/// вкладки настроек, подходящие к запросу: по названию (на обоих языках) и словам вкладки
fn settings_items(q: &str, min: i32) -> Vec<Item> {
    let mut hits: Vec<(i32, Item)> = vec![];
    for tb in crate::settings::tabs() {
        let (id, name, icon, words) = (&tb.id, tb.name, tb.icon, tb.find);
        let s = if q.is_empty() {
            1
        } else {
            score(name, q).max(score(crate::i18n::tr(name), q)).max(words.split(' ').map(|w| score(w, q)).max().unwrap_or(0))
        };
        if s >= min {
            hits.push((s, Item { kind: Kind::Setting(id), name: crate::tf!("настройки → {}", "settings → {}", "configurações → {}", crate::i18n::tr(name)), sub: String::new(), icon: icon.to_string() }));
        }
    }
    // отдельные настройки (поиск настроек): «кофе», «12 часов», «выходные» — вкладка и название настройки
    if !q.is_empty() {
        for (n, e) in crate::setindex::search(q).into_iter().take(8).enumerate() {
            let Some(tb) = crate::settings::find(e.tab) else { continue };
            let name = format!("{} · {}", crate::i18n::tr(e.label), crate::i18n::tr(tb.name));
            hits.push((90 - n as i32, Item { kind: Kind::Setting(e.tab), name, sub: crate::tf!("настройки → {}", "settings → {}", "configurações → {}", crate::i18n::tr(tb.name)), icon: tb.icon.to_string() }));
        }
    }
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    hits.into_iter().map(|h| h.1).collect()
}

/// поиск файлов по имени в домашней папке: обход без скрытых папок, не глубже 8 уровней и не
/// больше 60 тысяч записей; результат — Msg::LFiles. Новый запрос гасит старый обход.
pub fn find_files(tx: Sender<Msg>, gen: Arc<AtomicU64>, q: String) {
    let my = gen.fetch_add(1, Ordering::Relaxed) + 1;
    if q.is_empty() {
        let _ = tx.send(Msg::LFiles(q, vec![]));
        return;
    }
    std::thread::spawn(move || {
        // чуть подождать: пока набирают слово, искать незачем
        std::thread::sleep(std::time::Duration::from_millis(120));
        if gen.load(Ordering::Relaxed) != my {
            return;
        }
        let ql = q.to_lowercase();
        let home = config::home();
        let mut found: Vec<(i32, PathBuf)> = vec![];
        // индекс (xcy search или plocate): мгновенно и по всему домашнему каталогу; свежих файлов в нём ещё нет
        let indexed = locate_files(&ql, &home);
        let have_index = indexed.is_some();
        found.extend(indexed.unwrap_or_default());
        // без индекса — обход домашней папки; с индексом — только места, где файлы появляются сегодня
        let roots: Vec<PathBuf> = if have_index { ["Downloads", "Desktop", "Documents", "Pictures", "Videos", "Music"].iter().map(|d| home.join(d)).filter(|d| d.is_dir()).collect() } else { vec![home.clone()] };
        let (depth, budget) = if have_index { (3, 20_000u32) } else { (8, 60_000u32) };
        walk_files(&roots, &ql, depth, budget, &gen, my, &mut found);
        if gen.load(Ordering::Relaxed) != my {
            return;
        }
        let _ = tx.send(Msg::LFiles(q, rank_files(found, 60)));
    });
}

/// индекс имён файлов: xcyOS ведёт свой (`xcy search`, обновляется службой раз в 30 минут), иначе plocate;
/// нет ни того ни другого — None, и тогда обход домашней папки
fn locate_files(ql: &str, home: &Path) -> Option<Vec<(i32, PathBuf)>> {
    if crate::proc::have("xcy") {
        // нет индекса (ещё не построен) — код ошибки, тогда пробуем plocate
        let out = std::process::Command::new("xcy").args(["search", "query", "--"]).arg(ql).stderr(std::process::Stdio::null()).output();
        if let Some(out) = out.ok().filter(|o| o.status.success()) {
            return Some(index_hits(&String::from_utf8_lossy(&out.stdout), ql, home));
        }
    }
    if !crate::proc::have("plocate") {
        return None;
    }
    let out = std::process::Command::new("plocate").args(["-i", "-b", "-l", "600", "--"]).arg(ql).output().ok()?;
    if !out.status.success() && out.stdout.is_empty() {
        // 1 — «ничего не нашлось»; остальное (нет базы) — как будто индекса нет
        return if out.status.code() == Some(1) { Some(vec![]) } else { None };
    }
    Some(index_hits(&String::from_utf8_lossy(&out.stdout), ql, home))
}

/// пути индекса (по одному в строке): только своя домашняя папка и подключённые носители, скрытое и мусор сборки не берём
fn index_hits(lines: &str, ql: &str, home: &Path) -> Vec<(i32, PathBuf)> {
    let media = |p: &Path| ["/run/media", "/media", "/mnt"].iter().any(|m| p.starts_with(m));
    let mut v = vec![];
    for line in lines.lines() {
        let p = PathBuf::from(line);
        if !(p.starts_with(home) || media(&p)) || !path_ok(&p, home) {
            continue;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let s = score(&name, ql);
        if s >= 60 && p.exists() {
            v.push((s, p));
        }
    }
    v
}

/// путь без скрытых папок и мусора сборки (кэши, node_modules, target): в поиске их никто не ждёт
fn path_ok(p: &Path, home: &Path) -> bool {
    let rel = p.strip_prefix(home).unwrap_or(p);
    !rel.components().any(|c| {
        let n = c.as_os_str().to_string_lossy();
        n.starts_with('.') || matches!(n.as_ref(), "node_modules" | "target" | "__pycache__" | "venv" | "site-packages")
    })
}

fn walk_files(roots: &[PathBuf], ql: &str, max_depth: u32, budget: u32, gen: &Arc<AtomicU64>, my: u64, found: &mut Vec<(i32, PathBuf)>) {
    let mut stack: Vec<(PathBuf, u32)> = roots.iter().map(|r| (r.clone(), 0)).collect();
    let mut seen = 0u32;
    while let Some((dir, depth)) = stack.pop() {
        if gen.load(Ordering::Relaxed) != my {
            return;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            seen += 1;
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || matches!(name.as_str(), "node_modules" | "target" | "__pycache__") {
                continue;
            }
            let s = score(&name, ql);
            if s >= 60 {
                found.push((s, e.path()));
            }
            // ссылки на папки не обходим: петли и чужие диски
            if depth < max_depth && e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                stack.push((e.path(), depth + 1));
            }
        }
        if seen > budget || found.len() > 1500 {
            break;
        }
    }
}

/// без повторов, сначала лучшее совпадение, при равенстве — короче путь (ближе к корню)
fn rank_files(mut found: Vec<(i32, PathBuf)>, take: usize) -> Vec<PathBuf> {
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.components().count().cmp(&b.1.components().count())).then(a.1.cmp(&b.1)));
    found.dedup_by(|a, b| a.1 == b.1);
    found.into_iter().take(take).map(|f| f.1).collect()
}

/// значок файла в списке: по виду
pub fn file_icon(p: &Path) -> &'static str {
    if p.is_dir() {
        return "folder";
    }
    match p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref() {
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "avif" | "tiff") => "image",
        Some("mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" | "aac") => "music",
        _ => "copy",
    }
}

/// команда в терминале (Terminal=true в .desktop и «>» в поиске)
pub fn in_term(argv: Vec<String>) -> Vec<String> {
    let t = term();
    let mut pre = vec![t.clone()];
    match t.as_str() {
        "kitty" => {}
        "wezterm" => pre.extend(["start".into(), "--".into()]),
        _ => pre.push("-e".into()),
    }
    pre.extend(argv);
    pre
}

pub fn load_clip(tx: Sender<Msg>) {
    std::thread::spawn(move || {
        let o = std::process::Command::new("cliphist").arg("list").output();
        let lines = o.map(|o| String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.is_empty()).map(String::from).collect()).unwrap_or_default();
        let _ = tx.send(Msg::Clip(lines));
    });
}

fn mime_of(d: &[u8]) -> (&'static str, &'static str) {
    if d.starts_with(b"\x89PNG") {
        ("image/png", "png")
    } else if d.starts_with(&[0xff, 0xd8, 0xff]) {
        ("image/jpeg", "jpg")
    } else if d.starts_with(b"GIF8") {
        ("image/gif", "gif")
    } else if d.len() > 12 && &d[..4] == b"RIFF" && &d[8..12] == b"WEBP" {
        ("image/webp", "webp")
    } else {
        ("text/plain;charset=utf-8", "txt")
    }
}

fn cliphist(args: &[&str], input: &str) -> Vec<u8> {
    use std::io::Write;
    let Ok(mut c) = std::process::Command::new("cliphist").args(args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn() else { return vec![] };
    if let Some(mut i) = c.stdin.take() {
        let _ = i.write_all(input.as_bytes());
    }
    c.wait_with_output().map(|o| o.stdout).unwrap_or_default()
}

fn save_pins(p: &[Pin]) {
    let _ = config::write_atomic(&clip_dir_private().join("index.json"), &serde_json::to_string_pretty(p).unwrap_or_default());
}

fn wl_copy(data: Vec<u8>, mime: &str) {
    use std::io::Write;
    if let Ok(mut c) = std::process::Command::new("setsid").args(["-f", "wl-copy", "--type", mime]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
        if let Some(mut i) = c.stdin.take() {
            let _ = i.write_all(&data);
        }
        let _ = c.wait();
    }
}

impl App {
    fn lrefresh(&mut self) {
        self.st.launcher.refresh(&self.st.apps, &self.st.niri.wins);
        self.dirty(&SKind::Modal);
    }

    pub fn launcher_run(&mut self, i: usize) {
        let Some(it) = self.st.launcher.items.get(i).cloned() else { return };
        // выбор строки (не программы) запоминается тем же счётчиком, что и запуски программ (WH7)
        if let Some(key) = pick_key(&it.kind, &self.st.launcher.acts) {
            let l = &mut self.st.launcher;
            *l.counts.entry(key.clone()).or_insert(0) += 1;
            l.last.insert(key, now_secs());
            let _ = config::write_atomic(&config::state_dir().join("launch.json"), &serde_json::to_string(&l.counts).unwrap_or_default());
            let _ = config::write_atomic(&config::state_dir().join("launch-last.json"), &serde_json::to_string(&l.last).unwrap_or_default());
        }
        match it.kind {
            Kind::App(ai) => {
                if let Some(a) = self.st.apps.get(ai).cloned() {
                    *self.st.launcher.counts.entry(a.id.clone()).or_insert(0) += 1;
                    self.st.launcher.last.insert(a.id.clone(), now_secs());
                    let _ = config::write_atomic(&config::state_dir().join("launch.json"), &serde_json::to_string(&self.st.launcher.counts).unwrap_or_default());
                    let _ = config::write_atomic(&config::state_dir().join("launch-last.json"), &serde_json::to_string(&self.st.launcher.last).unwrap_or_default());
                    let mut argv = exec_argv(&a.exec);
                    if a.terminal {
                        argv = in_term(argv);
                    }
                    App::spawn(&argv);
                }
            }
            Kind::Clip(line) => {
                std::thread::spawn(move || {
                    let data = cliphist(&["decode"], &line);
                    let (mime, _) = mime_of(&data);
                    wl_copy(data, mime);
                });
            }
            Kind::Pin(id) => {
                if let Some(p) = self.st.launcher.pins.iter().find(|p| p.id == id) {
                    let path = clip_dir().join(&p.file);
                    let mime = p.mime.clone();
                    std::thread::spawn(move || {
                        if let Ok(d) = std::fs::read(path) {
                            wl_copy(d, &mime);
                        }
                    });
                }
            }
            Kind::Sys(a) => {
                // взведено, а не сделано (выключение и т.п.): лаунчер остаётся открытым для второго Enter
                if crate::power::confirm_needed(a) && !crate::power::armed(&self.st, a) {
                    self.sys_action(a);
                    return;
                }
                self.close_modal();
                self.sys_action(a);
                return;
            }
            Kind::Calc(s) | Kind::Emoji(s) => {
                std::thread::spawn(move || wl_copy(s.into_bytes(), "text/plain;charset=utf-8"));
            }
            Kind::Win(id) => self.st.niri.act(serde_json::json!({"FocusWindow": {"id": id}})),
            Kind::Setting(tab) => {
                self.close_modal();
                self.toggle_modal(Modal::Settings, false);
                self.settings_click(&Act::STab(tab));
                self.dirty(&SKind::Modal);
                return;
            }
            Kind::Cmd(cmd) => {
                // окно не закрывается само: ответ команды виден, Enter закрывает
                let line = format!("{cmd}; printf '\\n[Enter]'; read _");
                App::spawn(&in_term(vec!["sh".into(), "-c".into(), line]));
            }
            Kind::File(p) => {
                App::spawn(&["xdg-open".into(), p.to_string_lossy().to_string()]);
            }
            Kind::Act(i) => {
                // команда — список аргументов без оболочки
                if let Some(a) = self.st.launcher.acts.get(i) {
                    App::spawn(&a.command.clone());
                }
            }
            Kind::Why(go) => {
                self.close_modal();
                if go.starts_with("popup ") {
                    self.ipc(go);
                } else {
                    self.open_settings_tab(go);
                }
                return;
            }
            Kind::DAct(ai, j) => {
                if let Some((app, exec)) = self.st.apps.get(ai).and_then(|a| a.actions.get(j).map(|x| (a.clone(), x.1.clone()))) {
                    *self.st.launcher.counts.entry(app.id.clone()).or_insert(0) += 1;
                    self.st.launcher.last.insert(app.id.clone(), now_secs());
                    let _ = config::write_atomic(&config::state_dir().join("launch-last.json"), &serde_json::to_string(&self.st.launcher.last).unwrap_or_default());
                    let mut argv = exec_argv(&exec);
                    if app.terminal {
                        argv = in_term(argv);
                    }
                    App::spawn(&argv);
                }
            }
        }
        self.close_modal();
    }

    /// true — сделано; false — взведено и ждёт второго нажатия (выход, перезагрузка, выключение: случайный Enter
    /// в лаунчере или буква в меню питания не должны выключать компьютер)
    pub fn sys_action(&mut self, a: &str) -> bool {
        if matches!(a, "logout" | "reboot" | "poweroff") && !crate::power::armed(&self.st, a) {
            self.st.power_arm = Some((a.to_string(), std::time::Instant::now()));
            let what = match a {
                "logout" => "выйти из сеанса",
                "reboot" => "перезагрузить",
                _ => "выключить",
            };
            self.toast_note(&crate::tf!("ещё раз — {}", "again to {}", "de novo para {}", crate::i18n::tr(what)), "в течение четырёх секунд; иначе ничего не случится");
            self.dirty(&SKind::Modal);
            return false;
        }
        self.st.power_arm = None;
        match a {
            "lock" => self.lock_now(),
            "sleep" => {
                self.lock_now();
                App::sh(&format!("sleep 0.6; {}", crate::initsys::power("suspend").join(" ")));
            }
            "logout" => self.st.niri.act(serde_json::json!({"Quit": {"skip_confirmation": true}})),
            "reboot" => App::spawn(&crate::initsys::power("reboot")),
            "poweroff" => App::spawn(&crate::initsys::power("poweroff")),
            "settings" => self.toggle_modal(Modal::Settings, false),
            "clipboard" => self.toggle_modal(Modal::Launcher, true),
            "stacking" => self.ipc("stacking"),
            "edit" => self.set_editing(true),
            "keys" => self.toggle_modal(Modal::Cheat, false),
            _ => {}
        }
        true
    }

    pub fn launcher_pin(&mut self, i: usize) {
        let Some(it) = self.st.launcher.items.get(i).cloned() else { return };
        match it.kind {
            Kind::Pin(id) => {
                let mut pins = self.st.launcher.pins.clone();
                if let Some(p) = pins.iter().find(|p| p.id == id) {
                    let _ = std::fs::remove_file(clip_dir().join(&p.file));
                }
                pins.retain(|p| p.id != id);
                save_pins(&pins);
            }
            Kind::Clip(line) => {
                let data = cliphist(&["decode"], &line);
                if data.is_empty() {
                    return;
                }
                let id = format!("{:016x}", yarro_px::fnv(yarro_px::FNV0, &data));
                let mut pins = self.st.launcher.pins.clone();
                if pins.iter().any(|p| p.id == id) {
                    return;
                }
                let (mime, ext) = mime_of(&data);
                let file = format!("{id}.{ext}");
                let _ = std::fs::write(clip_dir_private().join(&file), &data);
                let name = if ext == "txt" {
                    String::from_utf8_lossy(&data).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect()
                } else {
                    line.split_once('\t').map(|x| x.1.trim().to_string()).unwrap_or_default()
                };
                let ts = unsafe { libc::time(std::ptr::null_mut()) };
                pins.insert(0, Pin { id, file, mime: mime.into(), image: ext != "txt", name, ts });
                save_pins(&pins);
            }
            _ => return,
        }
        self.st.launcher.load_pins();
        self.st.launcher.thumbs_start(self.tx.clone());
        self.lrefresh();
    }

    pub fn launcher_del(&mut self, i: usize) {
        let Some(it) = self.st.launcher.items.get(i).cloned() else { return };
        match it.kind {
            Kind::Pin(_) => self.launcher_pin(i),
            Kind::Clip(line) => {
                cliphist(&["delete"], &line);
                self.st.launcher.clip_lines.retain(|l| *l != line);
                self.lrefresh();
            }
            _ => {}
        }
    }

    pub fn launcher_wipe(&mut self) {
        match self.st.launcher.confirm_wipe {
            Some(t) if t.elapsed().as_secs() < 3 => {
                self.st.launcher.confirm_wipe = None;
                cliphist(&["wipe"], "");
                self.st.launcher.clip_lines.clear();
                self.lrefresh();
            }
            _ => {
                self.st.launcher.confirm_wipe = Some(Instant::now());
                self.dirty(&SKind::Modal);
            }
        }
    }

    pub fn launcher_key(&mut self, e: &KeyEvent) {
        let l = &mut self.st.launcher;
        let n = l.items.len();
        match e.keysym {
            Keysym::Escape if l.actions_of.is_some() => {
                l.actions_of = None;
                l.cur = 0;
                l.scroll = 0;
                l.refresh(&self.st.apps, &self.st.niri.wins);
            }
            Keysym::Escape => self.close_modal(),
            // Alt+Enter: действия выбранной строки вместо запуска (Y1)
            Keysym::Return | Keysym::KP_Enter if self.mods.alt && !l.clip && l.actions_of.is_none() => {
                let c = l.cur;
                l.show_actions(c, &self.st.apps);
            }
            Keysym::Return | Keysym::KP_Enter => {
                let c = l.cur;
                // Ctrl+Enter на файле — открыть папку, где он лежит
                if self.mods.ctrl {
                    if let Some(Kind::File(p)) = l.items.get(c).map(|i| i.kind.clone()) {
                        App::spawn(&["xdg-open".into(), p.parent().unwrap_or(&p).to_string_lossy().to_string()]);
                        self.close_modal();
                        return;
                    }
                }
                self.launcher_run(c);
            }
            Keysym::Down => l.cur = (l.cur + 1).min(n.saturating_sub(1)),
            Keysym::Up => l.cur = l.cur.saturating_sub(1),
            Keysym::Page_Down => l.cur = (l.cur + 10).min(n.saturating_sub(1)),
            Keysym::Page_Up => l.cur = l.cur.saturating_sub(10),
            Keysym::Tab | Keysym::ISO_Left_Tab => {
                let c = !l.clip;
                l.set_mode(c, &self.st.apps, &self.st.niri.wins);
                if c {
                    load_clip(self.tx.clone());
                }
            }
            Keysym::Delete if l.clip && l.field.cur == l.field.text.chars().count() => {
                let c = l.cur;
                self.launcher_del(c);
            }
            // Ctrl+P и Ctrl+C — в любой раскладке (keys::latin_letter)
            _ if self.mods.ctrl && l.clip && crate::keys::latin_letter(e) == Some('P') => {
                let c = l.cur;
                self.launcher_pin(c);
            }
            // Ctrl+C: выделенный поиск или ответ калькулятора
            _ if self.mods.ctrl && crate::keys::latin_letter(e) == Some('C') => {
                let text = l.field.selected().map(String::from).or_else(|| match l.items.get(l.cur).map(|i| &i.kind) {
                    Some(Kind::Calc(s)) => Some(s.clone()),
                    _ => None,
                });
                if let Some(t) = text {
                    std::thread::spawn(move || wl_copy(t.into_bytes(), "text/plain;charset=utf-8"));
                }
            }
            _ => {
                let mods = self.mods;
                if App::edit_field(&mut self.st.launcher.field, e, &mods) {
                    self.launcher_typed();
                }
            }
        }
        self.st.launcher.keep_visible();
        self.dirty(&SKind::Modal);
    }

    /// запрос поменялся (набрали или пришёл `msg launcher ТЕКСТ`): список с начала, `/` ищет файлы
    pub fn launcher_typed(&mut self) {
        self.st.launcher.ws_idx = self.st.niri.ws.iter().map(|w| (w.id, w.idx)).collect();
        let l = &mut self.st.launcher;
        l.actions_of = None;
        l.cur = 0;
        l.scroll = 0;
        let q = l.field.text.trim();
        if !l.clip && q.starts_with('/') {
            let rest = q[1..].trim().to_lowercase();
            if rest != l.files.0 {
                find_files(self.tx.clone(), l.fgen.clone(), rest);
            }
        }
        if !l.clip && !q.starts_with(['/', '=', '>', '?', ':']) && q.chars().count() >= 2 {
            let ql = q.to_lowercase();
            if ql != l.files.0 {
                find_files(self.tx.clone(), l.fgen.clone(), ql);
            }
        }
        l.refresh(&self.st.apps, &self.st.niri.wins);
    }
}

pub fn term() -> String {
    let on_path = |t: &str| std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d.join(t).exists())).unwrap_or(false);
    term_of(std::env::var("TERMINAL").ok().as_deref(), on_path)
}

/// the terminal to run (pure over the PATH probe): the session's $TERMINAL first (xcyOS sets it from `xcy apps`, so
/// the choice lives in one place), then the first installed, in xcyOS's order
pub fn term_of(chosen: Option<&str>, on_path: impl Fn(&str) -> bool) -> String {
    if let Some(t) = chosen.map(str::trim).filter(|t| !t.is_empty() && !t.contains(char::is_whitespace)) {
        if on_path(t) || std::path::Path::new(t).is_absolute() {
            return t.into();
        }
    }
    for t in ["kitty", "ghostty", "foot", "alacritty", "wezterm", "konsole", "xterm"] {
        if on_path(t) {
            return t.into();
        }
    }
    "xterm".into()
}

#[cfg(test)]
mod term_tests {
    #[test]
    fn the_sessions_terminal_wins() {
        let have = |t: &str| ["foot", "kitty", "ghostty"].contains(&t);
        assert_eq!(super::term_of(Some("ghostty"), have), "ghostty");
        assert_eq!(super::term_of(Some("foot"), have), "foot");
        assert_eq!(super::term_of(Some("st"), have), "kitty", "not installed: the order");
        assert_eq!(super::term_of(None, have), "kitty");
        assert_eq!(super::term_of(Some(""), |t: &str| t == "ghostty"), "ghostty");
        assert_eq!(super::term_of(None, |_: &str| false), "xterm");
    }
}


pub fn draw(ui: &mut Ui, st: &State, w: i32, h: i32) {
    let t = ui.t;
    let l = &st.launcher;
    let fr = R::new(0, 0, w - 8, h - 8);
    if crate::bar::follow_plate(ui, st, fr) {
        ui.zone(fr, Act::Block, Cur::Default);
    } else {
        ui.frame(fr, true);
    }
    // шапка
    let head = R::new(1, 1, fr.w - 2, 30);
    ui.header(head, "", if l.clip { "буфер обмена" } else { "программы" }, &l.items.len().to_string());
    let mut bx = head.right() - 6;
    let mut btn = |ui: &mut Ui, label: &str, icon: &str, tone: Tone, sel: bool, act: Act| {
        let bw = if label.is_empty() { 22 } else { ui.w(PX, label) + 12 + if icon.is_empty() { 0 } else { 18 } };
        bx -= bw;
        ui.button(R::new(bx, head.y + 5, bw, 20), label, icon, tone, sel, true, act);
        bx -= 6;
    };
    btn(ui, "", "close", Tone::Danger, false, Act::CloseModal);
    btn(ui, "БУФЕР", "", Tone::Plain, l.clip, Act::LTab(true));
    btn(ui, "ПРОГРАММЫ", "", Tone::Plain, !l.clip, Act::LTab(false));
    if l.clip {
        let wiping = l.confirm_wipe.map(|t| t.elapsed().as_secs() < 3).unwrap_or(false);
        btn(ui, if wiping { "точно? ещё раз" } else { "очистить" }, "trash", Tone::Danger, false, Act::LWipe);
    }

    // поиск
    let fx = 14;
    let field = R::new(fx, head.bottom() + 13, fr.w - 28, 32);
    ui.field(field, &l.field, if l.clip { "ищи в буфере… Enter — скопировать" } else { "напиши… Enter — запустить" }, true, false, Act::Block);

    // what to mark in the rows: the typed words without the mode letter; none for = and > (a sum or a command is not searched in the list)
    let typed = l.field.text.trim();
    let mark_q = match typed.chars().next() {
        Some('=') | Some('>') => String::new(),
        Some('?') | Some('/') | Some(':') if !l.clip => typed[1..].trim().to_string(),
        _ => typed.to_string(),
    };

    // список
    let list = R::new(fx, field.bottom() + 8, fr.w - 28, fr.h - field.bottom() - 8 - 34);
    let rows = (list.h / ROW).max(1) as usize;
    let scroll = l.scroll.min(l.items.len().saturating_sub(rows));
    ui.cv.push_clip(list);
    for (vi, it) in l.items.iter().enumerate().skip(scroll).take(rows + 1) {
        let r = R::new(list.x, list.y + (vi - scroll) as i32 * ROW, list.w, ROW);
        let cur = vi == l.cur;
        let hov = ui.hover(r);
        if cur || hov {
            ui.cv.pxbox(R::new(r.x, r.y, r.w, r.h - 2), &BoxStyle::new(if cur { t.selection } else { t.surface_hi }, if cur { t.red } else { t.border }).bevel(cur));
        }
        if cur {
            ui.cv.fill(R::new(r.x, r.y + 2, 2, r.h - 6), t.ember);
        }
        ui.zone(r, Act::LRun(vi), Cur::Pointer);
        let mut x = r.x + 10;
        let cy = r.y + (r.h - 2) / 2;
        match &it.kind {
            Kind::Pin(_) => {
                ui.cv.icon("pin", x, cy - 7, 2, t.red);
                x += 24;
            }
            Kind::Sys(_) | Kind::Calc(_) | Kind::Emoji(_) | Kind::Setting(_) | Kind::Cmd(_) | Kind::File(_) | Kind::Act(_) | Kind::Why(_) => {
                ui.cv.icon(&it.icon, x, cy - 7, 2, t.red);
                x += 26;
            }
            Kind::App(_) | Kind::Win(_) | Kind::DAct(..) => {
                ui.app_icon(&it.icon, x, cy - 8, 16, 1.0);
                x += 26;
            }
            Kind::Clip(_) => {}
        }
        // картинка из буфера: миниатюра (пока не готова или не декодируется — значок)
        let thumb = l.clip.then(|| thumb_key(l, &it.kind)).flatten();
        if let Some(k) = &thumb {
            let b = R::new(x, cy - TH / 2 - 1, TW + 2, TH + 2);
            ui.cv.fill(b, t.border);
            match l.thumbs.get(k) {
                Some(Some(img)) => ui.cv.blit(img, b.x + 1, b.y + 1),
                _ => {
                    ui.cv.fill(R::new(b.x + 1, b.y + 1, TW, TH), t.surface);
                    ui.cv.icon("image", b.x + (b.w - 14) / 2, b.y + (b.h - 14) / 2, 2, t.text_faint);
                }
            }
            x += TW + 10;
        }
        let label = thumb.as_ref().and_then(|_| binary_label(&it.name));
        let name = label.as_deref().unwrap_or(&it.name);
        let maxw = if l.clip { list.w - (x - r.x) - 70 } else { list.w - 230 };
        // имена программ, окон, файлов и команды — как есть, без перевода интерфейса
        let raw = !matches!(it.kind, Kind::Sys(_)) && !matches!(&it.kind, Kind::Act(i) if l.acts.get(*i).is_some_and(|a| a.builtin));
        let nw = if raw { ui.f.width(PX, name) } else { ui.w(PX, name) }.min(maxw);
        let nc = if cur { t.text_hi } else { t.text };
        // the letters of the query are marked in the name (not for calculator and command lines)
        let shown: String = if raw { name.to_string() } else { crate::i18n::tr(name).to_string() };
        for (a, z) in yarro_px::matchx::spans(&shown, &mark_q) {
            let x0 = x + if raw { ui.f.width(PX, &shown[..a]) } else { ui.w(PX, &shown[..a]) };
            let wd = if raw { ui.f.width(PX, &shown[a..z]) } else { ui.w(PX, &shown[a..z]) };
            if x0 + wd <= x + nw {
                ui.cv.fill(R::new(x0, r.y + 5, wd, r.h - 12), t.red.alpha(if cur { 0.45 } else { 0.30 }));
            }
        }
        if raw {
            ui.cv.text_in(ui.f, PX, R::new(x, r.y, nw, r.h - 2), name, nc);
        } else {
            ui.text_in(PX, R::new(x, r.y, nw, r.h - 2), name, nc);
        }
        if !it.sub.is_empty() {
            let sx = x + nw + 10;
            let sr = R::new(sx, r.y, r.right() - sx - 16, r.h - 2);
            let sc = if cur { t.text } else { t.text_faint };
            if matches!(it.kind, Kind::App(_) | Kind::File(_)) {
                ui.cv.text_in(ui.f, PX, sr, &it.sub, sc);
            } else {
                ui.text_in(PX, sr, &it.sub, sc);
            }
        }
        // в буфере: закрепить и удалить на выбранной строке
        if l.clip && (cur || hov) {
            let pinned = matches!(it.kind, Kind::Pin(_));
            ui.button(R::new(r.right() - 54, r.y + 3, 24, 22), "", "pin", Tone::Ghost, pinned, true, Act::LPin(vi));
            ui.button(R::new(r.right() - 28, r.y + 3, 24, 22), "", "trash", Tone::Ghost, false, true, Act::LDel(vi));
        }
    }
    ui.cv.pop_clip();
    if l.items.is_empty() {
        let q = l.field.text.trim();
        let msg = if l.actions_of.is_some() {
            "у этого нет своих действий"
        } else if l.clip && !q.is_empty() {
            "в буфере такого нет"
        } else if l.clip {
            "буфер пуст"
        } else if q.starts_with('/') && q.len() > 1 && l.files.0 != q[1..].trim().to_lowercase() {
            "ищу файлы…"
        } else if q == "/" {
            "/имя — файлы в домашней папке"
        } else if q == ">" {
            ">команда — выполнить в терминале"
        } else {
            "ничего не нашлось"
        };
        // the shared empty state: one line, and one more that says what to do
        let help = if l.clip && q.is_empty() { Some("скопируй что-нибудь — оно появится здесь; Ctrl+P закрепляет") } else if l.clip { Some("попробуй другое слово или Esc, чтобы стереть запрос") } else { None };
        yarro_px::states::empty_lines(ui, list, msg, help);
    }

    // строка подсказок внизу
    let hint = if l.actions_of.is_some() {
        "Enter — выполнить · Esc — назад"
    } else if l.clip { "Enter — скопировать · Ctrl+P — закрепить · Del — удалить · Tab — программы" } else { "Enter — запуск · Alt+Enter — действия · = > / ? : — режимы · Tab — буфер" };
    ui.text_in(PX, R::new(fx, fr.h - 30, fr.w - 28, 20), hint, t.text_faint);
}

/// действия одной строки для Alt+Enter (чистая функция: проверяется тестом)
fn action_items(it: &Item, apps: &[DApp]) -> Vec<Item> {
    match &it.kind {
        Kind::App(ai) => apps
            .get(*ai)
            .map(|a| a.actions.iter().enumerate().map(|(j, (name, _))| Item { kind: Kind::DAct(*ai, j), name: name.clone(), sub: crate::tf!("действие программы", "app action", "ação do app"), icon: a.icon.clone() }).collect())
            .unwrap_or_default(),
        Kind::File(p) => {
            let path = p.to_string_lossy().to_string();
            let mut v = vec![];
            if let Some(dir) = p.parent() {
                v.push(Item { kind: Kind::File(dir.to_path_buf()), name: crate::i18n::tr("открыть папку").to_string(), sub: dir.to_string_lossy().to_string(), icon: "folder".into() });
            }
            // строка калькулятора копирует свой текст — тот же путь для «скопировать путь»
            v.push(Item { kind: Kind::Calc(path.clone()), name: crate::i18n::tr("скопировать путь").to_string(), sub: path, icon: "copy".into() });
            v
        }
        _ => vec![],
    }
}

/// every word of the query is somewhere in the text (any order, any case); an empty query matches all
pub(crate) fn all_words(text: &str, q: &str) -> bool {
    let t = text.to_lowercase();
    q.split_whitespace().all(|w| t.contains(&w.to_lowercase()))
}

/// what a clipboard text is, in one word, and how long when it is long (the Russian text is the translation key)
pub(crate) fn clip_tag(text: &str) -> String {
    let t = text.trim();
    let n = t.chars().count();
    let kind = if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("www.") {
        Some("ссылка")
    } else if (t.starts_with('/') || t.starts_with("~/")) && !t.contains(' ') && n > 2 {
        Some("путь")
    } else if t.contains('@') && !t.contains(' ') && t.split('@').nth(1).is_some_and(|d| d.contains('.')) {
        Some("почта")
    } else {
        None
    };
    match (kind, n > 90) {
        (Some(k), _) => crate::i18n::tr(k).to_string(),
        (None, true) => crate::tf!("{} знаков", "{} chars", "{} caracteres", n),
        (None, false) => String::new(),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// ключ выбора для строк, которые не программы (WH7): по нему лаунчер помнит, что выбирают часто и недавно
pub(crate) fn pick_key(k: &Kind, acts: &[crate::integrations::Action]) -> Option<String> {
    Some(match k {
        Kind::Setting(tab) => format!("set:{tab}"),
        Kind::Sys(id) => format!("sys:{id}"),
        Kind::Act(i) => format!("act:{}", acts.get(*i)?.title),
        _ => return None,
    })
}

/// вес запусков: число запусков (не больше 40), умноженное на «свежесть»: запускали за последние трое суток — полностью,
/// за две недели — 0.7, за два месяца — 0.45, раньше (или время неизвестно) — 0.25
pub(crate) fn frecency(count: u32, last: Option<u64>, now: u64) -> f32 {
    let age_days = last.map(|l| now.saturating_sub(l) / 86400);
    let k = match age_days {
        Some(d) if d <= 3 => 1.0,
        Some(d) if d <= 14 => 0.7,
        Some(d) if d <= 60 => 0.45,
        _ => 0.25,
    };
    count.min(40) as f32 * k
}

#[cfg(test)]
mod tests {
    use super::{frecency, score};

    #[test]
    fn a_recent_app_beats_an_old_favourite_with_the_same_count() {
        let now = 1_795_000_000;
        let day = 86400;
        assert!(frecency(10, Some(now - day), now) > frecency(10, Some(now - 30 * day), now));
        assert!(frecency(10, Some(now - 30 * day), now) > frecency(10, None, now));
        assert_eq!(frecency(100, Some(now), now), 40.0, "the count is capped");
        assert_eq!(frecency(0, Some(now), now), 0.0);
    }

    /// порядок выдачи: начало названия, начало слова, сокращение, подстрока, буквы по порядку, ничего
    #[test]
    fn the_ranking_is_pinned() {
        let prefix = score("Firefox", "fire");
        let word = score("Mozilla Firefox", "fire");
        let acronym = score("Visual Studio Code", "vsc");
        let inner = score("Telegram Desktop", "gram");
        let fuzzy = score("Telegram Desktop", "tgd");
        assert_eq!((prefix, word, acronym, inner, fuzzy), (100, 80, 70, 60, 20));
        assert!(prefix > word && word > acronym && acronym > inner && inner > fuzzy && fuzzy > 0);
        assert_eq!(score("Firefox", "zzz"), 0);
    }

    #[test]
    fn acronyms_need_two_letters_and_follow_word_order() {
        assert_eq!(score("Google Chrome", "gc"), 70);
        assert_eq!(score("OBS Studio", "os"), 70);
        // одна буква — это начало названия или слова, не сокращение
        assert_eq!(score("Visual Studio Code", "s"), 80);
        // порядок слов важен: «cg» не Google Chrome
        assert!(score("Google Chrome", "cg") < 70);
    }

    #[test]
    fn case_and_empty_queries() {
        assert_eq!(score("FIREFOX", "fire"), 100);
        assert_eq!(score("anything", ""), 1);
    }

    /// Y1: значки, раскладка и опечатки находят, но не обгоняют точное совпадение
    #[test]
    fn forgiving_matches_rank_below_exact_ones() {
        assert_eq!(score("Café", "cafe"), 100, "marks do not matter");
        assert_eq!(score("Firefox", "ашкуащч"), 90, "Russian layout"); // i18n-ok
        assert_eq!(score("Firefox", "بهقثبخء"), 90, "Arabic layout");
        assert_eq!(score("Firefox", "fierfox"), 30, "one typo");
        assert!(score("Firefox", "fire") > score("Firefox", "ашкуащч")); // i18n-ok
        assert_eq!(score("Thunderbird", "fierfox"), 0);
    }
}

#[cfg(test)]
mod file_search_tests {
    use super::*;

    #[test]
    fn better_matches_come_first_then_the_shorter_path_and_no_repeats() {
        let v = vec![(60, PathBuf::from("/h/a/b/c/my report.txt")), (100, PathBuf::from("/h/report.pdf")), (60, PathBuf::from("/h/x report.txt")), (60, PathBuf::from("/h/x report.txt"))];
        let r = rank_files(v, 10);
        assert_eq!(r[0], PathBuf::from("/h/report.pdf"), "starts with the query");
        assert_eq!(r[1], PathBuf::from("/h/x report.txt"), "same score: closer to the root");
        assert_eq!(r.len(), 3, "the repeat is gone");
        assert_eq!(rank_files(vec![(60, PathBuf::from("/a")), (60, PathBuf::from("/b"))], 1).len(), 1);
    }

    #[test]
    fn hidden_and_build_folders_stay_out_of_the_results() {
        let h = Path::new("/home/u");
        assert!(path_ok(Path::new("/home/u/Documents/report.txt"), h));
        assert!(!path_ok(Path::new("/home/u/.cache/report.txt"), h));
        assert!(!path_ok(Path::new("/home/u/src/app/node_modules/report/index.js"), h));
        assert!(!path_ok(Path::new("/home/u/src/app/target/debug/report"), h));
        assert!(path_ok(Path::new("/run/media/u/stick/report.txt"), h), "outside the home folder only the media rule applies");
    }

    #[test]
    fn every_kind_of_row_has_its_own_pick_key() {
        assert_eq!(pick_key(&Kind::Setting("screens"), &[]), Some("set:screens".into()));
        assert_eq!(pick_key(&Kind::Sys("lock"), &[]), Some("sys:lock".into()));
        assert_eq!(pick_key(&Kind::Act(3), &[]), None, "an action that is not there has no key");
        assert_eq!(pick_key(&Kind::Calc("2".into()), &[]), None, "answers are not remembered");
    }

    #[test]
    fn a_workspace_number_is_read_from_the_query() {
        assert_eq!(ws_query("workspace 2"), Some(2));
        assert_eq!(ws_query("стол 3"), Some(3)); // i18n-ok
        assert_eq!(ws_query("workspace"), None);
        assert_eq!(ws_query("workspace two"), None);
        assert_eq!(ws_query("firefox 2"), None);
    }

    /// Alt+Enter на файле: открыть его папку и скопировать путь; у системной строки действий нет
    #[test]
    fn alt_enter_offers_the_folder_and_the_path_of_a_file() {
        let it = Item { kind: Kind::File(PathBuf::from("/h/docs/a.txt")), name: "a.txt".into(), sub: String::new(), icon: String::new() };
        let v = action_items(&it, &[]);
        assert!(matches!(&v[0].kind, Kind::File(d) if d == Path::new("/h/docs")));
        assert!(matches!(&v[1].kind, Kind::Calc(s) if s == "/h/docs/a.txt"));
        let sys = Item { kind: Kind::Sys("lock"), name: String::new(), sub: String::new(), icon: String::new() };
        assert!(action_items(&sys, &[]).is_empty());
    }

    #[test]
    fn the_icon_follows_the_kind_of_file() {
        assert_eq!(file_icon(Path::new("/h/a.PNG")), "image");
        assert_eq!(file_icon(Path::new("/h/a.flac")), "music");
        assert_eq!(file_icon(Path::new("/h/a.txt")), "copy");
        assert_eq!(file_icon(Path::new("/tmp")), "folder");
    }

    #[test]
    fn index_lines_keep_only_home_files_that_match() {
        let d = std::env::temp_dir().join(format!("yarro-index-{}", std::process::id()));
        std::fs::create_dir_all(d.join(".cache")).unwrap();
        std::fs::write(d.join("report.pdf"), "").unwrap();
        std::fs::write(d.join(".cache/report.tmp"), "").unwrap();
        let lines = format!("{0}/report.pdf\n{0}/.cache/report.tmp\n/etc/report.conf\n{0}/gone-report.txt\n", d.display());
        let hits = super::index_hits(&lines, "report", &d);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(hits.iter().map(|(_, p)| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(), ["report.pdf"]);
    }

    #[test]
    fn the_walk_finds_a_fresh_file_the_index_does_not_know_yet() {
        let d = yarro_px::paths::private_tmp("filesearch").unwrap();
        std::fs::create_dir_all(d.join("sub/deeper")).unwrap();
        std::fs::write(d.join("sub/deeper/Quarterly Report.txt"), "x").unwrap();
        std::fs::write(d.join("sub/other.txt"), "x").unwrap();
        let gen = Arc::new(AtomicU64::new(1));
        let mut found = vec![];
        walk_files(std::slice::from_ref(&d), "report", 3, 1000, &gen, 1, &mut found);
        let names: Vec<String> = found.iter().map(|f| f.1.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names, vec!["Quarterly Report.txt"]);
        // новый запрос (другой номер поколения) обрывает старый обход
        let mut none = vec![];
        walk_files(std::slice::from_ref(&d), "report", 3, 1000, &gen, 2, &mut none);
        assert!(none.is_empty());
        let _ = std::fs::remove_dir_all(d);
    }
}

