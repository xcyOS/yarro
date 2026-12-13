// Уведомления: карточки справа под баром, лентой. ЛКМ — действие по
// умолчанию, × — убрать, наведение — не гаснет, срочные висят. Все — в истории (календарь).
// Тут же всплывашка громкости и раскладки (OSD).

use crate::app::{App, SKind, State};
use crate::clock::local_now;
use crate::font::{self, PX};
use crate::gfx::{BoxStyle, Img, R};
use crate::ui::{Act, Cur, Tone, Ui};
use smithay_client_toolkit::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer};
use smithay_client_toolkit::shell::WaylandSurface;
use std::rc::Rc;
use std::time::Instant;

pub use crate::dbus::Incoming;

pub const W: i32 = 370;
/// самая большая картинка в карточке (превью скриншота); больше — уменьшается при отрисовке
pub const IMG_W: i32 = 112;
pub const IMG_H: i32 = 72;

/// место под картинку уведомления: её размер, вписанный в IMG_W×IMG_H
fn img_size(img: &Img) -> (i32, i32) {
    let (w, h) = (img.w.max(1), img.h.max(1));
    if w <= IMG_W && h <= IMG_H {
        return (w, h);
    }
    let k = (IMG_W as f32 / w as f32).min(IMG_H as f32 / h as f32);
    (((w as f32 * k).round() as i32).max(1), ((h as f32 * k).round() as i32).max(1))
}

pub struct Note {
    pub id: u32,
    pub app: String,
    pub icon: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<(String, String)>,
    pub critical: bool,
    pub image: Option<Rc<Img>>,
    pub born: Instant,
    pub time: String,
    pub life: f32,
    pub left: f32,
    /// сколько раз пришло одно и то же (×N): повтор не плодит карточки
    pub count: u32,
    /// ход дела, % (подсказка «value»): полоса на карточке
    pub progress: Option<u8>,
}

#[derive(Default)]
pub struct Notifs {
    pub popups: Vec<u32>,
    pub history: Vec<Note>,
    pub hover: bool,
    last: Option<Instant>,
    /// карточки, которые уходят (анимация закрытия): id и с какого мгновения
    pub leaving: Vec<(u32, Instant)>,
    /// сколько длится уход, с; 0 — карточка пропадает сразу (prefs: настройки → анимации)
    pub leave_s: f32,
    /// убранное рукой (очистить, ×): вернётся отменой (Super+Z) в течение UNDO_S
    pub undo: Option<(Instant, Vec<Note>)>,
}

/// сколько секунд убранное можно вернуть
pub const UNDO_S: u64 = 90;

impl Notifs {
    /// убрать из истории и запомнить для отмены; ничего не убрали — прежняя отмена остаётся
    pub fn take_for_undo(&mut self, pick: impl Fn(&Note) -> bool) -> usize {
        let (gone, keep): (Vec<Note>, Vec<Note>) = std::mem::take(&mut self.history).into_iter().partition(|n| pick(n));
        self.history = keep;
        let n = gone.len();
        if n > 0 {
            for g in &gone {
                self.popups.retain(|x| *x != g.id);
                self.leaving.retain(|x| x.0 != g.id);
            }
            // несколько × подряд — одна отмена; давнее убранное остаётся в прошлом
            match &mut self.undo {
                Some((at, v)) if at.elapsed().as_secs() < 3 => {
                    v.extend(gone);
                    *at = Instant::now();
                }
                _ => self.undo = Some((Instant::now(), gone)),
            }
        }
        n
    }

    /// вернуть убранное последним (если не прошло UNDO_S): в историю, на прежние места по времени прихода; сколько вернулось
    pub fn restore(&mut self, cap: usize) -> usize {
        let Some((at, notes)) = self.undo.take() else { return 0 };
        if at.elapsed().as_secs() > UNDO_S {
            return 0;
        }
        let n = notes.len();
        for note in notes {
            if !self.history.iter().any(|x| x.id == note.id) {
                self.history.push(note);
            }
        }
        self.history.sort_by_key(|x| std::cmp::Reverse(x.born));
        self.history.truncate(cap);
        n
    }

    /// принять уведомление: повтор схлопывается в одну карточку с ×N, замена по тому же id обновляет на месте,
    /// история обрезается, а карточка (если `show`) встаёт первой среди всплывающих
    pub fn add(&mut self, mut note: Note, cap: usize, show: bool, max_popups: usize) {
        let id = note.id;
        if !self.history.iter().any(|x| x.id == id) {
            if let Some((old, c)) = self.history.iter().find(|x| same_message(x, &note)).map(|x| (x.id, x.count)) {
                note.count = c + 1;
                self.remove(old, true);
            }
        }
        if let Some(x) = self.history.iter_mut().find(|x| x.id == id) {
            // замена (replaces_id): обновить на месте, без нового въезда
            let born = x.born;
            *x = note;
            x.born = born;
        } else {
            self.history.insert(0, note);
            self.history.truncate(cap);
        }
        if show {
            self.popups.retain(|x| *x != id);
            self.leaving.retain(|x| x.0 != id);
            self.popups.insert(0, id);
            // лишние уходят в историю
            self.popups.truncate(max_popups);
            self.resume();
        }
    }

    pub fn get(&self, id: u32) -> Option<&Note> {
        self.history.iter().find(|n| n.id == id)
    }
    pub fn remove(&mut self, id: u32, from_history: bool) {
        // из истории — сразу (рисовать уже нечего), иначе карточка сперва уходит
        if self.leave_s > 0.0 && !from_history && self.popups.contains(&id) {
            if !self.leaving.iter().any(|x| x.0 == id) {
                self.leaving.push((id, Instant::now()));
            }
        } else {
            self.popups.retain(|x| *x != id);
            self.leaving.retain(|x| x.0 != id);
        }
        if from_history {
            self.history.retain(|n| n.id != id);
        }
    }
    /// с какого мгновения карточка уходит
    pub fn leaving_since(&self, id: u32) -> Option<Instant> {
        self.leaving.iter().find(|x| x.0 == id).map(|x| x.1)
    }
    pub fn resume(&mut self) {
        self.last = Some(Instant::now());
    }
}

/// сколько уходит карточка, с (0 — сразу): закрытие группы «уведомления»
/// запись подходит под запрос: каждое слово запроса есть в программе, заголовке или тексте (без регистра, ё=е, чужая раскладка)
pub fn matches_query(n: &Note, q: &str) -> bool {
    let hay = crate::searchfold::fold(&format!("{} {} {}", n.app, n.summary, n.body));
    q.split_whitespace().all(|w| hay.contains(&crate::searchfold::fold(w)))
}

/// ключ группы в истории: программа без регистра; без имени — «система»
pub fn group_key(app: &str) -> String {
    if app.trim().is_empty() {
        "система".to_string() // i18n-ok
    } else {
        app.to_lowercase()
    }
}

/// история по программам: группы в порядке самого свежего уведомления, внутри — индексы в порядке истории (свежие первыми)
pub fn groups(history: &[Note]) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = vec![];
    for (i, n) in history.iter().enumerate() {
        let k = group_key(&n.app);
        match out.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.1.push(i),
            None => out.push((k, vec![i])),
        }
    }
    out
}

/// «не беспокоить» в этот момент (переключатель или расписание): то, что показывают значки и по чему решают, всплывать ли карточке
pub fn dnd_on(s: &crate::config::Settings) -> bool {
    s.dnd_at(yarro_px::time::local_now().hour)
}

pub fn leave_s(s: &crate::config::Settings) -> f32 {
    let on = s.anim() && s.anim_close && s.reveal_for("notifs", true) != "none";
    if on { s.anim_ms("notifs") * 0.7 / 1000.0 } else { 0.0 }
}

/// кнопки действий по строкам: жадно, пока строка вмещается в `avail` (между кнопками `gap`); кнопка шире строки стоит одна
/// (при рисовании её подпись обрезается). Возвращает индексы кнопок по строкам. Высота карточки и рисование считают одним этим
pub fn pack_actions(widths: &[i32], avail: i32, gap: i32) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = vec![];
    let mut used = 0;
    for (i, w) in widths.iter().enumerate() {
        let w = (*w).min(avail.max(1));
        match rows.last_mut() {
            Some(row) if used + gap + w <= avail => {
                row.push(i);
                used += gap + w;
            }
            _ => {
                rows.push(vec![i]);
                used = w;
            }
        }
    }
    rows
}

const ACT_H: i32 = 22;
const ACT_GAP: i32 = 6;

/// ширины кнопок действий карточки (подпись по языку интерфейса + поля), `default` — это щелчок по карточке, кнопки у него нет
fn action_widths(f: &mut font::Fonts, n: &Note) -> Vec<i32> {
    n.actions.iter().filter(|a| a.0 != "default").map(|a| f.width(PX, crate::i18n::tr(&a.1)) + 20).collect()
}

/// высота карточки
fn card_h(ui_f: &mut font::Fonts, n: &Note) -> i32 {
    let (iw, ih) = n.image.as_deref().map(img_size).unwrap_or((0, 0));
    let tw = W - 24 - if iw > 0 { iw + 10 } else { 0 };
    let mut h = 18 + 6;
    let mut body = ui_f.wrap_height(PX, &n.summary, tw, 2);
    if !n.body.is_empty() {
        body += 3 + ui_f.wrap_height(PX, &n.body, tw, 4);
    }
    h += body.max(ih);
    if n.progress.is_some() {
        h += 16;
    }
    let rows = pack_actions(&action_widths(ui_f, n), W - 24, ACT_GAP).len() as i32;
    if rows > 0 {
        h += 6 + rows * ACT_H + (rows - 1) * ACT_GAP;
    }
    h + 16
}

pub fn size(st: &State, f: &mut font::Fonts) -> (i32, i32) {
    let mut h = 0;
    let island = crate::island::on(st);
    for id in &st.notifs.popups {
        if let Some(n) = st.notifs.get(*id) {
            // остров: короткие уведомления — таблетка в баре, карточкой висят только те, где есть что показать
            if island && !crate::island::rich(n) {
                continue;
            }
            h += card_h(f, n) + 8;
        }
    }
    (if island { W + 16 } else { W + 56 }, h.max(1) + 8)
}

pub fn draw(ui: &mut Ui, st: &State, w: i32, _h: i32) {
    let t = ui.t;
    let mut y = 0;
    let island = crate::island::on(st);
    let low = crate::bar::low(&st.set);
    // остров: все карточки стопки одной ширины (по самой широкой), иначе стопка ступенчатая и неровная
    let island_cw = if island {
        let rich: Vec<&Note> = st.notifs.popups.iter().filter_map(|id| st.notifs.get(*id)).filter(|n| crate::island::rich(n)).collect();
        rich.iter().map(|n| island_w(ui.f, n)).max().unwrap_or(0)
    } else {
        0
    };
    for id in &st.notifs.popups {
        let Some(n) = st.notifs.get(*id) else { continue };
        if island && !crate::island::rich(n) {
            continue;
        }
        let ch = card_h(ui.f, n);
        // въезд справа ступенями по 8 px и проявление узором группы «уведомления»; уход — наоборот
        let leaving = st.notifs.leaving_since(n.id);
        let style = st.set.reveal_for("notifs", leaving.is_some());
        let k = if !st.set.anim() || style == "none" {
            if leaving.is_some() { 0.0 } else { 1.0 }
        } else if let Some(at) = leaving {
            let t = (at.elapsed().as_secs_f32() / st.notifs.leave_s.max(0.01)).min(1.0);
            1.0 - t * t
        } else {
            (n.born.elapsed().as_secs_f32() * 1000.0 / st.set.anim_ms("notifs")).min(1.0)
        };
        let step = (k * 4.0).ceil() / 4.0;
        if k < 1.0 {
            ui.anim = true;
        }
        let moves = st.set.anims.get("notifs").is_none_or(|a| a.motion);
        let x0 = if moves { 48 - ((step * 48.0 / 8.0).round() as i32) * 8 + 4 } else { 4 };
        let pixel = !matches!(style, "fade" | "none");
        ui.cv.opacity = if pixel { (0.35 + 0.65 * k).min(1.0) } else { step };
        let z0 = ui.zones.len();
        let cw = if island { island_cw } else { W };
        // остров: карточка висит на баре, вплотную; раскрывается от бара вниз (у нижнего бара — вверх)
        let e = 1.0 - (1.0 - k) * (1.0 - k);
        let r = if island { R::new((w - cw) / 2, y, cw, ch) } else { R::new(x0, y, W, ch) };
        let vis = if island {
            let vh = ((ch as f32 * (0.35 + 0.65 * e)).ceil() as i32).min(ch);
            if low { R::new(r.x, r.bottom() - vh, r.w, vh) } else { R::new(r.x, r.y, r.w, vh) }
        } else {
            r
        };
        let hov = ui.hover(r);
        let edge = if n.critical { t.ember } else if hov { t.red } else { t.border };
        if island {
            // плоская сторона — у бара, скруглена дальняя; плашка бара и карточка читаются одной фигурой
            ui.cv.push_clip(vis);
            let (rt, rb) = if low { (14, 0) } else { (0, 14) };
            pill2(ui, r, rt, rb, t.glass_panel(), edge);
        } else {
            // срочное уведомление сохраняет свою яркую рамку; обычные — как у бара
            if n.critical || !crate::bar::follow_plate(ui, st, r) {
                ui.cv.pxbox(r, &BoxStyle::new(t.glass_panel(), edge).shadow(4));
            }
            ui.cv.fill(R::new(r.x + 2, r.y + 2, 3, r.h - 4), if n.critical { t.ember } else { t.red });
        }
        if !n.critical && n.life > 0.0 {
            // остаток — по часам, а не по тику (100 мс): полоса идёт шагами по 2 px каждый кадр;
            // под курсором время стоит, и перерисовывать нечего
            let ticking = !st.notifs.hover;
            let left = n.left - if ticking { st.notifs.last.map(|l| l.elapsed().as_secs_f32()).unwrap_or(0.0) } else { 0.0 };
            let lw = (((r.w - if island { 28 } else { 9 }) as f32 * (left / n.life).clamp(0.0, 1.0)) / 2.0).round() as i32 * 2;
            ui.cv.fill(R::new(r.x + if island { 14 } else { 5 }, r.bottom() - 4, lw.min(r.w - if island { 28 } else { 9 }), 2), t.red.fade(0.6));
            if ticking {
                ui.anim = true;
            }
        }
        ui.zone(r, Act::NotifClick(n.id), Cur::Pointer);
        if island {
            // ширина как у карточки (cw - 24): перенос строк тот же, по которому посчитана высота
            draw_card(ui, n, R::new(r.x + 14, r.y + 8, cw - 24, r.h - 16), true);
            ui.cv.pop_clip();
        } else {
            draw_card(ui, n, R::new(r.x + 14, r.y + 8, r.w - 24, r.h - 16), true);
        }
        if pixel && k < 1.0 && !island {
            ui.cv.dissolve_rect_as(R::new(r.x - 4, r.y - 4, r.w + 12, r.h + 12), k, 2, yarro_px::gfx::Reveal::from_id(style), st.set.reveal_grain);
        }
        // уходящая карточка уже не ловит нажатий
        if leaving.is_some() {
            ui.zones.truncate(z0);
        }
        y += ch + 8;
    }
    ui.cv.opacity = 1.0;
}

/// содержимое карточки (и в истории внутри календаря)
pub fn draw_card(ui: &mut Ui, n: &Note, r: R, close: bool) {
    let t = ui.t;
    let mut x = r.x;
    if !n.icon.is_empty() {
        let icon = n.icon.clone();
        ui.app_icon(&icon, x, r.y + 1, 16, 1.0);
        x += 22;
    }
    let app = if n.app.is_empty() { "система".to_string() } else { n.app.to_lowercase() };
    let aw = ui.text_in(PX, R::new(x, r.y, r.w / 2, 18), &app, if n.critical { t.ember } else { t.red });
    let tw = ui.text_in(PX, R::new(x + aw + 8, r.y, 60, 18), &n.time, t.text_faint);
    if n.count > 1 {
        ui.text_in(PX, R::new(x + aw + 8 + tw + 8, r.y, 50, 18), &format!("×{}", n.count), t.red);
    }
    if close {
        ui.button(R::new(r.right() - 18, r.y, 18, 18), "", "close", Tone::Ghost, false, true, Act::NotifDel(n.id));
    }
    let mut y = r.y + 24;
    let mut tx = r.x;
    let (iw, ih) = n.image.as_deref().map(img_size).unwrap_or((0, 0));
    if let Some(img) = &n.image {
        if (iw, ih) == (img.w, img.h) {
            ui.cv.image(img, r.x, y, 1.0);
        } else {
            ui.cv.image_scaled(img, R::new(r.x, y, iw, ih), 1.0);
        }
        tx += iw + 10;
    }
    let tw = r.right() - tx;
    y += ui.wrap(PX, R::new(tx, y, tw, 40), &n.summary, t.text, 2);
    if !n.body.is_empty() {
        y += 3;
        y += ui.wrap(PX, R::new(tx, y, tw, 80), &n.body, t.text_dim, 4);
    }
    y = y.max(r.y + 24 + ih);
    // для чтеца с экрана: карточка — заголовок с текстом
    ui.note(yarro_px::a11y::Role::Heading, &n.summary, &n.body, r, false, false, true, 0.0);
    if let Some(p) = n.progress {
        // ход дела: полоса и число справа
        y += 6;
        let pct = format!("{p}%");
        let lw = ui.w(PX, "100%") + 6;
        let bar = R::new(r.x, y + 1, r.w - lw - 6, 8);
        ui.cv.fill(bar, t.bg.alpha(0.7));
        ui.cv.outline(bar, t.border, 1);
        ui.cv.fill(R::new(bar.x + 1, bar.y + 1, (bar.w - 2) * p as i32 / 100, bar.h - 2), if n.critical { t.ember } else { t.red });
        ui.text_right(PX, R::new(r.right() - lw, y - 4, lw, 18), &pct, t.text_dim);
        y += 10;
    }
    let acts: Vec<&(String, String)> = n.actions.iter().filter(|a| a.0 != "default").collect();
    if !acts.is_empty() {
        y += 6;
        let widths: Vec<i32> = acts.iter().map(|(_, label)| ui.w(PX, label) + 20).collect();
        // кнопки встают в столько строк, сколько нужно, и не выходят за край карточки; подпись шире карточки обрезается
        for row in pack_actions(&widths, r.w, ACT_GAP) {
            let mut ax = r.x;
            for i in row {
                let (k, label) = acts[i];
                let bw = widths[i].min(r.w);
                let shown = if widths[i] > bw { ui.f.elide(PX, crate::i18n::tr(label), bw - 20) } else { label.clone() };
                ui.button(R::new(ax, y, bw, ACT_H), &shown, "", Tone::Plain, false, true, Act::NotifAct(n.id, k.clone()));
                ax += bw + ACT_GAP;
            }
            y += ACT_H + ACT_GAP;
        }
    }
}

/// заглушена ли программа: в списке настроек (через запятую, без учёта регистра и пробелов по краям)
pub fn is_muted(list: &str, app: &str) -> bool {
    let app = app.trim();
    !app.is_empty() && list.split(',').map(str::trim).any(|x| !x.is_empty() && x.eq_ignore_ascii_case(app))
}

/// то же самое сообщение: отправитель, заголовок и текст совпадают, и прошлое пришло не больше двух минут назад
pub fn same_message(old: &Note, new: &Note) -> bool {
    old.id != new.id && old.app == new.app && old.summary == new.summary && old.body == new.body && old.born.elapsed().as_secs() < 120
}

/// левый край острова шириной `sw` с центром в `cx` на экране шириной `ow`: не выходит за экран
pub fn island_left_of(cx: i32, sw: i32, ow: i32) -> i32 {
    (cx - sw / 2).clamp(0, (ow - sw).max(0))
}

/// ширина карточки-острова: по самому длинному, что в ней есть (шапка, строки текста, кнопки, картинка), не уже
/// 260 и не шире W; перенос строк считается по полной ширине, так что сужение его не меняет
fn island_w(f: &mut font::Fonts, n: &Note) -> i32 {
    let (iw, _) = n.image.as_deref().map(img_size).unwrap_or((0, 0));
    let img = if iw > 0 { iw + 10 } else { 0 };
    let tw = W - 24 - img;
    let app = if n.app.is_empty() { "система".to_string() } else { n.app.to_lowercase() };
    let head = if n.icon.is_empty() { 0 } else { 22 } + f.width(PX, &app) + 8 + f.width(PX, &n.time).min(60) + 24 + if n.count > 1 { 44 } else { 0 };
    let mut text = 0;
    for l in f.wrap(PX, &n.summary, tw, 2) {
        text = text.max(f.width(PX, &l));
    }
    for l in f.wrap(PX, &n.body, tw, 4) {
        text = text.max(f.width(PX, &l));
    }
    // кнопки больше не обязаны уместиться в одну строку: шире карточки они всё равно перенесутся
    let acts: i32 = n.actions.iter().filter(|a| a.0 != "default").map(|a| f.width(PX, crate::i18n::tr(&a.1)) + 26).sum();
    ((text + img).max(head).max(acts) + 32).clamp(260, W)
}

/// плашка с разными радиусами сверху (`rt`) и снизу (`rb`): строки с отступом по окружности (ступени в пиксель, как всё
/// в yarro), заливка и тонкая кромка. Радиус 0 со стороны бара — плоский край, кромки там нет
pub fn pill2(ui: &mut Ui, r: R, rt: i32, rb: i32, fill: crate::gfx::C, edge: crate::gfx::C) {
    // форма углов — из темы, как у всех панелей: скругление — капсула, фаска — пиксельная лесенка (до 5 px), прямые — коробка.
    // Остров раньше всегда был гладкой капсулой и выбивался из пиксельного вида
    use yarro_px::style::Corners;
    let spans = match ui.cv.style.corners {
        Corners::Round => round_spans(r.h, rt, rb),
        Corners::Notch => chamfer_spans(r.h, rt.min(CHAMFER), rb.min(CHAMFER)),
        Corners::Square => vec![(0, 0); r.h.max(0) as usize],
    };
    for (dy, (a, b)) in spans.iter().enumerate() {
        ui.cv.fill(R::new(r.x + a, r.y + dy as i32, r.w - a - b, 1), fill);
    }
    for (dy, (a, b)) in spans.iter().enumerate() {
        let y = r.y + dy as i32;
        let top = dy < spans.len() / 2;
        let first = dy == 0 && rt > 0;
        let last = dy + 1 == spans.len() && rb > 0;
        // кромка: на круглом крае первой/последней строки — вся длина, дальше — ровно столько, сколько ступенька
        if first || last {
            ui.cv.fill(R::new(r.x + a, y, r.w - a - b, 1), edge);
            continue;
        }
        let near = if top && dy > 0 { spans[dy - 1] } else if !top && dy + 1 < spans.len() { spans[dy + 1] } else { (*a, *b) };
        let (w_l, w_r) = ((near.0 - a).max(1), (near.1 - b).max(1));
        ui.cv.fill(R::new(r.x + a, y, w_l, 1), edge);
        ui.cv.fill(R::new(r.right() - b - w_r, y, w_r, 1), edge);
    }
}

/// круглая со всех сторон плашка
pub fn pill(ui: &mut Ui, r: R, rad: i32, fill: crate::gfx::C, edge: crate::gfx::C) {
    pill2(ui, r, rad, rad, fill, edge)
}

/// самая крупная фаска плашки в пиксельной теме
const CHAMFER: i32 = 5;

/// отступы для плашки с фасками: на `rt` верхних строках отступ убывает на пиксель на строку (45°, лесенка), так же снизу
pub fn chamfer_spans(h: i32, rt: i32, rb: i32) -> Vec<(i32, i32)> {
    let (rt, rb) = (rt.clamp(0, h / 2), rb.clamp(0, h / 2));
    (0..h)
        .map(|dy| {
            let i = if dy < rt { rt - dy } else if dy >= h - rb { rb - (h - 1 - dy) } else { 0 };
            (i, i)
        })
        .collect()
}

/// отступы слева и справа для каждой строки плашки высотой `h` с радиусами `rt` сверху и `rb` снизу
pub fn round_spans(h: i32, rt: i32, rb: i32) -> Vec<(i32, i32)> {
    let (rt, rb) = (rt.clamp(0, h / 2), rb.clamp(0, h / 2));
    let inset = |rad: i32, d: i32| if d <= 0 || rad == 0 { 0 } else { rad - (((rad * rad - (d - 1) * (d - 1)) as f32).sqrt().floor() as i32).clamp(0, rad) };
    (0..h)
        .map(|dy| {
            let i = if dy < rt { inset(rt, rt - dy) } else if dy >= h - rb { inset(rb, dy - (h - rb - 1)) } else { 0 };
            (i, i)
        })
        .collect()
}

pub fn draw_osd(ui: &mut Ui, st: &State, w: i32, _h: i32) {
    let t = ui.t;
    let Some((kind, _)) = st.osd else { return };
    let fr = R::new(0, 0, w - 8, 56);
    if !crate::bar::follow_plate(ui, st, fr) {
        ui.cv.pxbox(fr, &BoxStyle::new(t.glass_panel(), t.border).shadow(4));
    }
    if kind == "volume" {
        let a = &st.audio;
        ui.cv.icon(if a.muted { "mute" } else { "speaker" }, 12, 11, 2, t.red);
        ui.text_in(PX, R::new(34, 8, 100, 20), "звук", t.text_dim);
        let v = if a.muted { "тишина".to_string() } else { format!("{}%", (a.volume * 100.0).round()) };
        ui.text_right(PX, R::new(12, 8, fr.w - 24, 20), &v, if a.muted { t.text_faint } else { t.text });
        ui.cv.gauge(R::new(12, 34, fr.w - 24, 10), 20, if a.muted { 0.0 } else { a.volume as f32 }, if a.volume > 1.0 { t.ember } else { t.red }, t.surface_hi.lerp(t.border, 0.45), 2);
    } else if kind == "bright" {
        let v = st.bright.unwrap_or(0.0);
        ui.cv.icon("sun", 12, 11, 2, t.red);
        ui.text_in(PX, R::new(34, 8, 120, 20), "яркость", t.text_dim);
        ui.text_right(PX, R::new(12, 8, fr.w - 24, 20), &format!("{}%", (v * 100.0).round()), t.text);
        ui.cv.gauge(R::new(12, 34, fr.w - 24, 10), 20, v, t.red, t.surface_hi.lerp(t.border, 0.45), 2);
    } else if kind == "curtain" {
        let on = st.curtain.is_some();
        ui.cv.icon(if on { "lock" } else { "eye" }, 12, 11, 2, t.red);
        ui.text_in(PX, R::new(34, 8, fr.w - 46, 20), if on { "экран скрыт в трансляции" } else { "экран снова виден" }, t.text);
        ui.text_in(PX, R::new(12, 32, fr.w - 24, 18), if on { "зрители видят шторку, ты — экран" } else { "трансляция показывает рабочий стол" }, t.text_faint);
    } else {
        let b = R::new(10, 12, 44, 32);
        ui.cv.pxbox(b, &BoxStyle::new(t.red, t.ember).bevel(true));
        ui.text_center(font::PX24, b, &st.niri.kb_short(), t.on_accent);
        let name = st.niri.kb_names.get(st.niri.kb_idx).cloned().unwrap_or_default();
        ui.text_in(PX, R::new(66, 10, fr.w - 76, 20), &name, t.text);
        let mut x = 66;
        for i in 0..st.niri.kb_names.len() {
            let on = i == st.niri.kb_idx;
            ui.cv.fill(R::new(x, 36, if on { 16 } else { 8 }, 4), if on { t.red } else { t.border });
            x += if on { 20 } else { 12 };
        }
    }
}

impl App {
    pub fn on_notif(&mut self, n: Incoming) {
        let tm = local_now();
        let critical = n.urgency >= 2;
        let life = if n.timeout > 0 { n.timeout as f32 / 1000.0 } else { self.st.set.notif_timeout as f32 };
        let note = Note {
            id: n.id,
            app: n.app,
            icon: n.icon,
            summary: n.summary,
            body: n.body,
            actions: n.actions,
            critical,
            image: n.image.filter(|_| self.st.set.notif_images).map(Rc::new),
            born: Instant::now(),
            time: format!("{:02}:{:02}", tm.hour, tm.min),
            life,
            left: life,
            count: 1,
            progress: n.progress,
        };
        let quiet = self.quiet();
        let muted = is_muted(&self.st.set.notif_muted, &note.app);
        let show = ((!quiet && !muted) || critical) && !self.st.locked;
        let (cap, max) = (self.st.set.notif_history.clamp(10, 500) as usize, self.st.set.notif_max.clamp(1, 8) as usize);
        self.st.notifs.add(note, cap, show, max);
        self.sync_notifs();
        self.dirty(&SKind::Bar);
        self.dirty(&SKind::Popup);
    }

    /// таймер: жизнь карточек; true — что-то истекло
    pub fn notif_tick(&mut self) -> bool {
        let ns = &mut self.st.notifs;
        if ns.popups.is_empty() {
            ns.last = None;
            return false;
        }
        let now = Instant::now();
        let dt = ns.last.map(|l| now.duration_since(l).as_secs_f32()).unwrap_or(0.0);
        ns.last = Some(now);
        let mut gone = vec![];
        // ушедшие до конца — из стопки
        let left: Vec<u32> = ns.leaving.iter().filter(|x| x.1.elapsed().as_secs_f32() >= ns.leave_s).map(|x| x.0).collect();
        let shrunk = !left.is_empty();
        for id in left {
            ns.popups.retain(|x| *x != id);
            ns.leaving.retain(|x| x.0 != id);
        }
        if !ns.hover {
            for id in ns.popups.clone() {
                if ns.leaving.iter().any(|x| x.0 == id) {
                    continue;
                }
                if let Some(n) = ns.history.iter_mut().find(|n| n.id == id) {
                    if n.critical {
                        continue;
                    }
                    n.left -= dt;
                    if n.left <= 0.0 {
                        gone.push(id);
                    }
                }
            }
        }
        for id in &gone {
            ns.remove(*id, false);
            crate::dbus::notif_closed(*id, 1);
        }
        let changed = shrunk || (!gone.is_empty() && ns.leave_s <= 0.0);
        // уход идёт, пока что-то в `leaving`: таблетка острова рисуется баром, и его нужно перерисовывать, иначе она висит во всю ширину
        // до самого исчезновения (сквозная проверка показала именно это)
        let leaving_now = !ns.leaving.is_empty() || !gone.is_empty();
        self.dirty(&SKind::Notifs);
        if leaving_now {
            self.dirty(&SKind::Bar);
        }
        changed
    }

    /// карточки на своём месте (notifPos): у края, с отступом 10; исключённые зоны бара и дока
    /// niri учитывает сам (exclusive 0), поэтому сверху — под баром, снизу — над доком
    fn notif_place(&self, out: &str, sw: i32) -> (Anchor, (i32, i32, i32, i32)) {
        // от края — notifOffset; бар niri сам вычитает (исключительная зона), карточки — под ним
        let o = self.st.set.num("notif_offset");
        if crate::island::on(&self.st) {
            // остров: карточка висит на баре, вплотную, по его середине (у нижнего бара — над ним)
            if let Some(br) = self.bar_rect(out) {
                let (ow, oh) = self.output_size(out);
                let (bt, _, bb, _) = self.bar_reserve(out);
                let left = island_left_of(br.x + br.w / 2, sw, ow);
                return if crate::bar::low(&self.st.set) {
                    (Anchor::BOTTOM | Anchor::LEFT, (0, 0, bb - (oh - br.y), left))
                } else {
                    (Anchor::TOP | Anchor::LEFT, (br.bottom() - bt, 0, 0, left))
                };
            }
        }
        match self.st.set.notif_pos.as_str() {
            "top-left" => (Anchor::TOP | Anchor::LEFT, (o, 0, 0, 6)),
            "top" => (Anchor::TOP, (o, 0, 0, 0)),
            "bottom-right" => (Anchor::BOTTOM | Anchor::RIGHT, (0, 6, o, 0)),
            "bottom-left" => (Anchor::BOTTOM | Anchor::LEFT, (0, 0, o, 6)),
            "bottom" => (Anchor::BOTTOM, (0, 0, o, 0)),
            _ => (Anchor::TOP | Anchor::RIGHT, (o, 6, 0, 0)),
        }
    }

    /// место или отступ карточек (OSD) поменялись: поверхность — заново, якорь layer-shell на лету
    /// не меняется
    pub fn renew_notif(&mut self, kind: SKind) {
        for id in self.find(&kind) {
            self.destroy(id);
        }
        if kind == SKind::Notifs {
            self.sync_notifs();
        }
    }

    pub fn sync_notifs(&mut self) {
        let island = crate::island::on(&self.st);
        let shown = self.st.notifs.popups.iter().filter(|id| !island || self.st.notifs.get(**id).is_some_and(crate::island::rich)).count();
        if island {
            // таблетка в баре следует за списком: перерисовать бар
            self.dirty(&SKind::Bar);
        }
        let empty = shown == 0 || self.st.locked;
        let ids = self.find(&SKind::Notifs);
        if empty {
            for id in ids {
                self.destroy(id);
            }
            self.st.notifs.hover = false;
            return;
        }
        let (w, h) = size(&self.st, &mut self.res.fonts);
        if ids.is_empty() {
            let out = self.focus_out();
            let (anchor, margin) = self.notif_place(&out, w);
            self.mk(SKind::Notifs, &out, Layer::Overlay, "yarro-notif", anchor, (w, h), margin, 0, KeyboardInteractivity::None);
        } else {
            for id in ids {
                if let Some(s) = self.surfs.get_mut(&id) {
                    if s.h != h || s.w != w {
                        s.layer.set_size(w as u32, h as u32);
                        s.layer.commit();
                    }
                    s.dirty = true;
                }
            }
        }
    }

    /// карточка-пример, когда место уведомлений меняют в настройках: видно, куда они встанут
    pub fn notif_preview(&mut self) {
        self.toast_note("уведомления — здесь", "так встанут новые карточки");
    }

    /// своя карточка в обход D-Bus: короткое сообщение от самого шелла
    pub fn toast_note(&mut self, summary: &str, body: &str) {
        self.toast_note_plus(summary, body, None);
    }

    /// то же, с репликой рыбки второй строкой (personality.rs)
    pub fn toast_note_plus(&mut self, summary: &str, body: &str, quip: Option<String>) {
        // свои номера по кругу 9 500 000…9 999 999: не совпадают друг с другом и с карточкой обновления (update.rs NOTE_ID)
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let id = 9_500_000 + NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 500_000;
        let n = crate::dbus::Incoming { id, app: "yarro".into(), icon: String::new(), summary: crate::i18n::tr(summary).into(), body: match quip { Some(q) => format!("{}\n{q}", crate::i18n::tr(body)), None => crate::i18n::tr(body).into() }, actions: vec![], urgency: 1, image: None, timeout: -1, progress: None };
        self.on_notif(n);
    }

    /// всё из истории и со стола; можно вернуть (Super+Z) ещё UNDO_S секунд
    pub fn notif_clear_all(&mut self) {
        for id in self.st.notifs.history.iter().map(|n| n.id).collect::<Vec<_>>() {
            crate::dbus::notif_closed(id, 2);
        }
        self.st.notifs.take_for_undo(|_| true);
        self.st.notifs.popups.clear();
        self.st.notifs.leaving.clear();
        self.sync_notifs();
        self.resize_popup();
        self.dirty(&SKind::Popup);
        self.dirty(&SKind::Bar);
        if let Some(q) = self.quip_for(crate::personality::Event::NotifsCleared) {
            self.toast_note("yarro", &q);
        }
    }

    /// клавиша: убрать самую свежую карточку на столе (в истории она остаётся)
    pub fn notif_key_dismiss(&mut self) {
        let Some(id) = self.st.notifs.popups.first().copied() else { return };
        self.st.notifs.remove(id, false);
        crate::dbus::notif_closed(id, 2);
        self.sync_notifs();
    }

    /// клавиша: действие по умолчанию самой свежей карточки на столе (как щелчок по ней)
    pub fn notif_key_open(&mut self) {
        if let Some(id) = self.st.notifs.popups.first().copied() {
            self.notif_click(id, true);
        }
    }

    pub fn notif_click(&mut self, id: u32, default: bool) {
        if default {
            if let Some(n) = self.st.notifs.get(id) {
                if n.actions.iter().any(|a| a.0 == "default") {
                    crate::dbus::notif_action(id, "default");
                }
            }
        }
        self.st.notifs.remove(id, false);
        crate::dbus::notif_closed(id, 2);
        self.sync_notifs();
    }
}

/// места карточек уведомлений (notifPos) и OSD (osdPos) по кругу в настройках: значение, подпись
pub const POS: &[(&str, &str)] =
    &[("top-right", "справа сверху"), ("top-left", "слева сверху"), ("top", "сверху по центру"), ("bottom-right", "справа снизу"), ("bottom-left", "слева снизу"), ("bottom", "снизу по центру")];
pub const OSD_POS: &[(&str, &str)] = &[
    ("bottom", "снизу"),
    ("top", "сверху"),
    ("center", "по центру"),
    ("top-left", "слева сверху"),
    ("top-right", "справа сверху"),
    ("left", "слева"),
    ("right", "справа"),
    ("bottom-left", "слева снизу"),
    ("bottom-right", "справа снизу"),
];

impl App {
    /// OSD громкости, яркости, раскладки, таймера снимка (osdPos)
    pub fn show_osd(&mut self, kind: &'static str) {
        if self.st.locked {
            return;
        }
        let fresh = self.st.osd.is_none();
        self.st.osd = Some((kind, Instant::now()));
        // остров: громкость и яркость — таблетка в баре, отдельной поверхности нет
        if crate::island::on(&self.st) {
            self.dirty(&SKind::Bar);
            return;
        }
        if fresh || self.find(&SKind::Osd).is_empty() {
            let out = self.focus_out();
            // osdPos: у края или в углу, отступ — от бара, если он с той стороны; по центру экрана — без отступа.
            // Исключённые зоны OSD не видит (-1): место бара прибавляем сами
            let (bt, br, bb, bl) = self.bar_reserve(&out);
            let o = self.st.set.num("osd_offset");
            let p = self.st.set.osd_pos.clone();
            let mut anchor = Anchor::empty();
            let (mut mt, mut mr, mut mb, mut ml) = (0, 0, 0, 0);
            if p.starts_with("top") {
                anchor |= Anchor::TOP;
                mt = bt + o;
            } else if p.starts_with("bottom") {
                anchor |= Anchor::BOTTOM;
                mb = bb + o;
            }
            if p.ends_with("left") {
                anchor |= Anchor::LEFT;
                ml = bl + 12;
            } else if p.ends_with("right") {
                anchor |= Anchor::RIGHT;
                mr = br + 12;
            }
            let margin = (mt, mr, mb, ml);
            let id = self.mk(SKind::Osd, &out, Layer::Overlay, "yarro-osd", anchor, (308, 64 + 8), margin, -1, KeyboardInteractivity::None);
            if let Some(s) = self.surfs.get(&id) {
                if let Ok(r) = smithay_client_toolkit::compositor::Region::new(&self.compositor) {
                    s.layer.wl_surface().set_input_region(Some(r.wl_region()));
                }
            }
        }
        self.dirty(&SKind::Osd);
    }
}

#[cfg(test)]
mod pill_tests {
    use super::round_spans;

    #[test]
    fn a_pill_is_round_at_the_ends_and_straight_between() {
        let s = round_spans(56, 28, 28);
        assert_eq!(s.len(), 56);
        assert!(s[0].0 > 10, "the top row is far in: {:?}", s[0]);
        assert!(s[27].0 <= 1 && s[28].0 <= 1, "the middle rows reach the edge");
        // симметрия сверху вниз и слева направо
        for i in 0..28 {
            assert_eq!(s[i], s[55 - i], "row {i}");
            assert_eq!(s[i].0, s[i].1);
        }
        // ступени идут к краю не вспять
        assert!(s[..28].windows(2).all(|w| w[0].0 >= w[1].0));
    }

    #[test]
    fn a_short_card_never_gets_a_radius_bigger_than_half_its_height() {
        let s = round_spans(20, 18, 18);
        assert!(s[0].0 <= 10 && s.len() == 20);
        assert_eq!(round_spans(10, 0, 0).iter().filter(|x| x.0 > 0).count(), 0, "no radius: a plain box");
    }
}

#[cfg(test)]
mod island_place_tests {
    use super::island_left_of;

    /// остров шириной 386 под серединой бара: его центр — центр бара
    #[test]
    fn the_island_is_centred_under_the_bar() {
        let left = island_left_of(960, 386, 1920);
        assert_eq!(left + 386 / 2, 960);
        // бар не на весь экран и смещён: остров следует за ним
        assert_eq!(island_left_of(600, 386, 1920) + 193, 600);
    }

    /// у края экрана остров не вылезает за него ни слева, ни справа
    #[test]
    fn the_island_never_leaves_the_screen() {
        assert_eq!(island_left_of(50, 386, 1920), 0);
        assert_eq!(island_left_of(1900, 386, 1920), 1920 - 386);
        assert_eq!(island_left_of(960, 3000, 1920), 0, "wider than the screen: start at the edge");
    }
}

#[cfg(test)]
mod dup_tests {
    use super::*;

    #[test]
    fn three_identical_notifications_become_one_card_marked_x3() {
        let mut ns = Notifs::default();
        for id in 1..=3 {
            ns.add(note(id, "mail", "New mail", "From Sam"), 50, true, 5);
        }
        assert_eq!(ns.history.len(), 1, "one entry, not three");
        assert_eq!((ns.history[0].id, ns.history[0].count), (3, 3), "the newest id, counted three times");
        assert_eq!(ns.popups, vec![3], "one popup");
    }

    #[test]
    fn different_messages_stay_separate_and_keep_their_own_counts() {
        let mut ns = Notifs::default();
        ns.add(note(1, "mail", "New mail", "From Sam"), 50, true, 5);
        ns.add(note(2, "mail", "New mail", "From Alex"), 50, true, 5);
        ns.add(note(3, "mail", "New mail", "From Sam"), 50, true, 5);
        assert_eq!(ns.history.len(), 2);
        assert_eq!(ns.get(3).map(|n| n.count), Some(2));
        assert_eq!(ns.get(2).map(|n| n.count), Some(1));
        assert_eq!(ns.popups, vec![3, 2]);
    }

    #[test]
    fn a_muted_or_quiet_repeat_is_counted_in_history_without_popping_up() {
        let mut ns = Notifs::default();
        ns.add(note(1, "steam", "Download complete", ""), 50, false, 5);
        ns.add(note(2, "steam", "Download complete", ""), 50, false, 5);
        assert_eq!(ns.history.len(), 1);
        assert_eq!(ns.history[0].count, 2);
        assert!(ns.popups.is_empty());
    }

    #[test]
    fn replacing_by_the_same_id_updates_in_place_and_is_not_a_repeat() {
        let mut ns = Notifs::default();
        ns.add(note(1, "player", "Track 1", ""), 50, true, 5);
        ns.add(note(1, "player", "Track 2", ""), 50, true, 5);
        assert_eq!(ns.history.len(), 1);
        assert_eq!((ns.history[0].summary.as_str(), ns.history[0].count), ("Track 2", 1));
    }

    #[test]
    fn the_history_is_capped_and_only_the_newest_popups_stay() {
        let mut ns = Notifs::default();
        for id in 1..=12 {
            ns.add(note(id, "app", &format!("message {id}"), ""), 10, true, 3);
        }
        assert_eq!(ns.history.len(), 10);
        assert_eq!(ns.popups, vec![12, 11, 10]);
    }

    fn note(id: u32, app: &str, summary: &str, body: &str) -> Note {
        Note { id, app: app.into(), icon: String::new(), summary: summary.into(), body: body.into(), actions: vec![], critical: false, image: None, born: Instant::now(), time: "12:00".into(), life: 7.0, left: 7.0, count: 1, progress: None }
    }

    #[test]
    fn the_same_message_from_the_same_app_is_a_repeat() {
        let a = note(1, "mail", "New mail", "From Sam");
        assert!(same_message(&a, &note(2, "mail", "New mail", "From Sam")));
        assert!(!same_message(&a, &note(2, "mail", "New mail", "From Alex")), "a different text is a different message");
        assert!(!same_message(&a, &note(2, "chat", "New mail", "From Sam")), "a different app too");
        assert!(!same_message(&a, &note(1, "mail", "New mail", "From Sam")), "an update of the same id is not a repeat");
    }

    #[test]
    fn an_old_message_is_not_a_repeat() {
        let mut a = note(1, "mail", "New mail", "");
        a.born = Instant::now() - std::time::Duration::from_secs(300);
        assert!(!same_message(&a, &note(2, "mail", "New mail", "")), "after two minutes it is news again");
    }
}

#[cfg(test)]
mod mute_tests {
    use super::{chamfer_spans, is_muted};

    #[test]
    fn muting_matches_the_app_by_name_ignoring_case_and_spaces() {
        assert!(is_muted("steam, Discord ,mail", "discord"));
        assert!(is_muted("steam", "STEAM"));
        assert!(!is_muted("steam", "steam-runtime"), "whole names only");
        assert!(!is_muted("", "steam"));
        assert!(!is_muted(", ,", ""));
        assert!(!is_muted("steam", ""), "an app with no name is never muted");
    }

    #[test]
    fn a_chamfer_steps_one_pixel_per_row_on_both_ends_and_a_plain_box_has_none() {
        let s = chamfer_spans(20, 5, 5);
        assert_eq!(&s[..6], &[(5, 5), (4, 4), (3, 3), (2, 2), (1, 1), (0, 0)]);
        assert_eq!(&s[14..], &[(0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5)]);
        assert!(chamfer_spans(10, 0, 0).iter().all(|x| *x == (0, 0)));
        // сторона у бара плоская: сверху фаски нет
        assert!(chamfer_spans(30, 0, 5)[..20].iter().all(|x| *x == (0, 0)));
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    fn note(id: u32, app: &str) -> Note {
        Note { id, app: app.into(), icon: String::new(), summary: format!("s{id}"), body: String::new(), actions: vec![], critical: false, image: None, born: Instant::now(), time: String::new(), life: 5.0, left: 5.0, count: 1, progress: None }
    }

    #[test]
    fn the_history_search_wants_every_word_in_any_part() {
        let mut n = note(1, "Telegram");
        n.summary = "Ann: are we on for tonight?".into();
        n.body = "see you at eight".into();
        assert!(matches_query(&n, "ann tonight"), "words from different places");
        assert!(matches_query(&n, "TELEGRAM eight"), "case does not matter");
        assert!(!matches_query(&n, "ann tomorrow"), "one missing word fails");
        assert!(matches_query(&n, ""), "an empty query shows everything");
    }

    #[test]
    fn what_was_cleared_comes_back_once_and_clears_together_if_quick() {
        let mut ns = Notifs::default();
        for i in 1..=4 {
            ns.history.push(note(i, "app"));
        }
        assert_eq!(ns.take_for_undo(|n| n.id == 2), 1);
        assert_eq!(ns.take_for_undo(|n| n.id == 3), 1, "a second × right after joins the first");
        assert_eq!(ns.history.len(), 2);
        assert_eq!(ns.restore(50), 2, "both come back with one undo");
        assert_eq!(ns.history.len(), 4);
        assert_eq!(ns.restore(50), 0, "nothing left to undo");
    }

    #[test]
    fn history_groups_by_app_in_order_of_the_newest_member() {
        let h = vec![note(5, "Mail"), note(4, "chat"), note(3, "mail"), note(2, ""), note(1, "Chat")];
        let g = groups(&h);
        assert_eq!(g.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), vec!["mail", "chat", "система"]);
        assert_eq!(g[0].1, vec![0, 2], "mail: the newest first, case ignored");
        assert_eq!(g[1].1, vec![1, 4]);
        assert_eq!(g[2].1, vec![3], "a note with no app goes to the system group");
        assert!(groups(&[]).is_empty());
    }
}

#[cfg(test)]
mod action_tests {
    #[test]
    fn action_buttons_pack_into_rows_that_fit() {
        use super::pack_actions;
        assert!(pack_actions(&[], 300, 6).is_empty());
        assert_eq!(pack_actions(&[80], 300, 6), vec![vec![0]]);
        assert_eq!(pack_actions(&[80, 80, 80], 300, 6), vec![vec![0, 1, 2]]);
        // 4 × 90 + 3 gaps = 378 > 300: two rows
        assert_eq!(pack_actions(&[90, 90, 90, 90], 300, 6), vec![vec![0, 1, 2], vec![3]]);
        // exactly on the edge stays in one row, one pixel over wraps
        assert_eq!(pack_actions(&[147, 147], 300, 6), vec![vec![0, 1]]);
        assert_eq!(pack_actions(&[148, 147], 300, 6), vec![vec![0], vec![1]]);
        // a button wider than the card is alone and counts as the card width, the next starts a new row
        assert_eq!(pack_actions(&[500, 40], 300, 6), vec![vec![0], vec![1]]);
        // never an empty row, every button once
        let rows = pack_actions(&[60, 70, 300, 50, 50, 50, 50, 50], 300, 6);
        assert!(rows.iter().all(|r| !r.is_empty()));
        assert_eq!(rows.iter().flatten().count(), 8);
    }
}
