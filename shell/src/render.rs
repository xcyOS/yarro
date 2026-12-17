// Рисование поверхностей шелла: каждая грязная поверхность рисуется заново в логическом холсте,
// при дробном масштабе увеличивается без сглаживания в буфер, размытие и ввод — регионами.
// Кадр, совпавший с уже отданным, композитору не отдаётся (frame_hash).

use crate::app::*;
use crate::gfx::{Canvas, R};
use crate::theme::CLEAR;
use crate::ui::Ui;
use smithay_client_toolkit::{compositor::Region, shell::WaylandSurface, shm::slot::SlotPool};
use std::time::Instant;
use wayland_client::protocol::wl_shm;

impl App {
    // ── рисование ───────────────────────────────────────────────────────────
    pub fn flush(&mut self) {
        // окно на весь экран (игра): что под ним, не рисуем — останется грязным до выхода из него
        let covered = if self.st.game.fullscreen { Some(self.focus_out()) } else { None };
        let under = |s: &Surf| covered.as_deref() == Some(s.output.as_str()) && matches!(s.kind, SKind::Bar | SKind::Widget(_) | SKind::Dock | SKind::Wall | SKind::Title(_) | SKind::Grip(_));
        // всплывашка перерисовывается — значит, её данные поменялись, и размер (строки сетей, устройств,
        // программ трея, время трека) мог тоже; resize_popup ничего не делает, если он тот же
        if self.surfs.values().any(|s| s.kind == SKind::Popup && s.dirty && !s.closing) {
            self.resize_popup();
        }
        let mut ids: Vec<u32> = self.surfs.iter().filter(|(_, s)| s.dirty && s.configured && !s.frame_pending && !under(s)).map(|(i, _)| *i).collect();
        // обои отложены в копии (wall_park): поверхность обоев ждёт полную картинку, шторка
        // рисуется сразу (её видят зрители) и станет чёткой, когда та придёт
        if self.st.wall_parked && ids.iter().any(|i| matches!(self.surfs[i].kind, SKind::Wall | SKind::Curtain)) {
            self.wall_need();
            ids.retain(|i| self.surfs[i].kind != SKind::Wall);
        }
        for id in ids {
            self.draw(id);
        }
        for i in 0..self.lock_surfs.len() {
            if self.lock_surfs[i].dirty {
                self.draw_lock(i);
            }
        }
        self.save_settings_if_changed();
        crate::audio::streams_wanted(self.st.popup_is("sound"));
        self.a11y_sync();
        let _ = self.conn.flush();
    }

    pub(crate) fn draw(&mut self, id: u32) {
        let Some(mut s) = self.surfs.remove(&id) else { return };
        s.dirty = false;
        s.last_draw = Instant::now();
        if s.fresh {
            s.fresh = false;
            s.born = Instant::now();
        }
        // обои: пиксели нужны один раз
        let scaled = matches!(s.kind, SKind::Dim | SKind::Catcher);
        let (bw, bh) = if scaled { (1, 1) } else { (s.w, s.h) };
        if bw <= 0 || bh <= 0 {
            self.surfs.insert(id, s);
            return;
        }
        // HiDPI: буфер в физических пикселях, холст — логический, потом увеличение
        let (pw, ph) = if scaled || s.viewport.is_none() || s.scale == 1.0 { (bw, bh) } else { crate::gfx::phys(bw, bh, s.scale) };
        let up = (pw, ph) != (bw, bh);
        let need = (pw * ph * 4) as usize;
        if s.pool.as_ref().map(|p| p.len() < need).unwrap_or(true) {
            s.pool = SlotPool::new(need * 2, &self.shm).ok();
        }
        let Some(pool) = s.pool.as_mut() else {
            self.surfs.insert(id, s);
            return;
        };
        let Ok((buffer, bytes)) = pool.create_buffer(pw, ph, pw * 4, wl_shm::Format::Argb8888) else {
            self.surfs.insert(id, s);
            return;
        };
        let (out_ptr, out_len) = (bytes.as_mut_ptr() as *mut u32, bytes.len() / 4);
        let mut scratch = std::mem::take(&mut self.scratch);
        let buf: &mut [u32] = if up {
            scratch.clear();
            scratch.resize((bw * bh) as usize, 0);
            &mut scratch
        } else {
            unsafe { std::slice::from_raw_parts_mut(out_ptr, out_len) }
        };
        let ptr = self.ptr.filter(|p| p.0 == id).map(|p| (p.1, p.2));
        let down = self.press.as_ref().map(|p| p.sid == id && p.button == 0x110).unwrap_or(false);
        let mut done_closing = false;
        let blur: Vec<R>;
        {
            let mut ui = Ui {
                cv: {
                    let mut cv = Canvas::new(buf, bw, bh);
                    // языки с письмом справа налево: панели и меню зеркалятся; обои, виджеты на столе, шторка и затемнение — нет
                    cv.mirror = yarro_px::i18n::rtl() && mirrors(&s.kind);
                    cv
                },
                f: &mut self.res.fonts,
                ic: &mut self.res.icons,
                t: self.st.t,
                zones: vec![],
                ptr,
                down,
                anim: false,
                blink: self.st.blink,
                tr: crate::i18n::tr,
            };
            ui.cv.clear(CLEAR);
            let st = &self.st;
            // появление: проявление узором группы (настройки → анимации) + всплытие
            let group = anim_group(&s.kind);
            let style = yarro_px::gfx::Reveal::from_id(st.set.reveal_for(group, s.closing));
            let (k, finished) = match s.kind {
                SKind::Modal | SKind::Popup | SKind::Menu | SKind::Dim | SKind::Catcher | SKind::Osd | SKind::EditBar | SKind::Widget(_) | SKind::Dock | SKind::CurtainBadge => reveal_of(st, &s, group),
                _ => (1.0, true),
            };
            if !finished {
                ui.anim = true;
            }
            if s.closing && finished {
                done_closing = true;
            }
            let rise = match s.kind {
                // колода обоев — во весь экран, край в край: без всплытия (иначе сверху оставалась полоса в 12 точек)
                SKind::Modal if st.modal == Some(crate::app::Modal::Walls) => 0,
                SKind::Modal | SKind::Popup => 12,
                SKind::Widget(_) => crate::widgets::RISE,
                SKind::Osd | SKind::EditBar | SKind::Dock | SKind::CurtainBadge => 8,
                SKind::Menu => 4,
                _ => 0,
            };
            ui.cv.opacity = (0.35 + 0.65 * k).min(1.0);
            // без движения — сразу на своём месте, только проявление
            let moves = st.set.anims.get(group).is_none_or(|a| a.motion);
            ui.cv.oy = if moves { rise - ((1.0 - k) * rise as f32).round() as i32 } else { rise };
            let (w, h) = (s.w, s.h - rise);
            match &s.kind {
                SKind::Wall => crate::wall::draw(&mut ui, st, w, h),
                SKind::Bar => crate::bar::draw(&mut ui, st, &s.output, w, h),
                SKind::Dim => {
                    // затемнение цветом фона темы, а не чёрным: стол остаётся виден
                    let a = if matches!(st.modal, Some(crate::app::Modal::Settings | crate::app::Modal::Walls)) { st.set.dim * 0.7 } else { st.set.dim };
                    ui.cv.opacity = 1.0;
                    ui.cv.oy = 0;
                    ui.cv.clear(st.t.bg.alpha(a * k));
                }
                SKind::Catcher => {}
                SKind::Modal => match st.modal {
                    Some(Modal::Launcher) => crate::bar::as_panel(&mut ui, st, |ui| crate::launcher::draw(ui, st, w, h)),
                    Some(Modal::Power) => crate::bar::as_panel(&mut ui, st, |ui| crate::power::draw(ui, st, w, h)),
                    Some(Modal::Displays) => crate::displaymode::draw(&mut ui, st, w, h),
                    Some(Modal::Settings) => {
                        // окно настроек записывает своё дерево доступности: для Tab, кольца фокуса и экранного диктора
                        yarro_px::a11y::enable(true);
                        crate::settings::draw(&mut ui, st, w, h);
                        yarro_px::a11y::enable(false);
                        *st.a11y_nodes.borrow_mut() = yarro_px::a11y::take();
                        // кольцо нарисовано по рамке прошлого кадра: рамка сдвинулась (прокрутка) — ещё кадр
                        let now = st.a11y_focus.and_then(|i| st.a11y_nodes.borrow().get(i).map(|n| n.rect));
                        if now != st.a11y_ring.get() {
                            ui.anim = true;
                        }
                    }
                    Some(Modal::Reply) => crate::reply::draw(&mut ui, st, w, h),
                    Some(Modal::Walls) => crate::walls::draw(&mut ui, st, w, h),
                    Some(Modal::Cheat) => crate::cheat::draw(&mut ui, st, w, h),
                    Some(Modal::Gallery) => crate::gallery::window(&mut ui, st, w, h),
                    None => {}
                },
                SKind::Popup => crate::popups::draw(&mut ui, st, w, h),
                // меню, уведомления, громкость и подсказки — тоже от бара: его цвета и шрифт, пока «как у бара» включено
                SKind::Menu => crate::bar::as_panel(&mut ui, st, |ui| crate::menu::draw(ui, st, w, h)),
                SKind::Notifs => crate::bar::as_panel(&mut ui, st, |ui| crate::notif::draw(ui, st, w, h)),
                SKind::Osd => crate::bar::as_panel(&mut ui, st, |ui| crate::notif::draw_osd(ui, st, w, h)),
                SKind::Tip => crate::bar::as_panel(&mut ui, st, |ui| crate::tips::draw(ui, st, w, h)),
                SKind::Widget(wid) => crate::widgets::draw(&mut ui, st, *wid, w, h),
                SKind::Title(win) => crate::titles::draw(&mut ui, st, *win, w, h),
                SKind::Grip(win) => crate::titles::draw_grip(&mut ui, st, *win, w, h),
                SKind::EditBar => crate::widgets::draw_editbar(&mut ui, st, w, h),
                SKind::EditGrid => crate::widgets::draw_grid(&mut ui, st, w, h),
                SKind::Dock => crate::dock::draw(&mut ui, st, w, h),
                SKind::DockEdge => {}
                SKind::Curtain => crate::curtain::draw(&mut ui, st, &s.output, w, h),
                SKind::CurtainBadge => crate::curtain::draw_badge(&mut ui, w, h),
            }
            // развёртка — только панели: не обои, не оверлей скриншота, не шторка; виджеты кладут её сами на подложку (widgets::panel_box), чтобы строки не резали цифры
            if st.set.scanlines && !matches!(s.kind, SKind::Dim | SKind::Catcher | SKind::Wall | SKind::EditGrid | SKind::Curtain | SKind::CurtainBadge | SKind::DockEdge | SKind::Dock | SKind::Title(_) | SKind::Grip(_) | SKind::Widget(_)) {
                ui.cv.scanlines(if st.t.light { 0.06 } else { 0.22 });
            }
            if k < 1.0 && !matches!(s.kind, SKind::Dim | SKind::Catcher) {
                ui.cv.dissolve_as(k, 2, style, st.set.reveal_grain);
            }
            // размытие — с первой трети проявления (#18: раньше ждало конца анимации и появлялось
            // рывком): под почти пустыми клетками ещё не нужно, дальше идёт вместе с панелью
            // (прямоугольники размытия сдвигаются с её всплытием); при закрытии гаснет так же
            blur = if !st.set.blur_on() || k < 0.35 {
                vec![]
            } else if let SKind::Title(_) = s.kind {
                s.input.clone().unwrap_or_else(|| vec![R::new(0, 0, s.w, s.h)])
            } else {
                std::mem::take(&mut ui.cv.blur)
            };
            s.zones = std::mem::take(&mut ui.zones);
            // у бара с прозрачными местами (hug, notch) щелчки принимает только сама фигура
            if matches!(s.kind, SKind::Bar) {
                s.input = crate::bar::take_input();
            }
            s.tips = Ui::take_tips();
            s.anim = ui.anim;
        }
        let tiles = if matches!(s.kind, SKind::Wall | SKind::Curtain | SKind::Dim | SKind::Catcher) {
            Vec::new()
        } else {
            // первое слово — размеры: сменились (масштаб, configure) — повреждается всё
            let mut t = vec![frame_hash(&[], [bw, bh, pw, ph])];
            t.extend(tile_hashes(buf, bw, bh));
            t
        };
        // тот же кадр, что уже у композитора (часы без секунд, датчики не сдвинулись): не отдавать —
        // композитору нечего пересобирать. Обои, скриншот и шторка рисуются один раз и так
        let hash = if s.anim || done_closing || matches!(s.kind, SKind::Wall | SKind::Curtain) { 0 } else { frame_hash(buf, [s.w, s.h, pw, ph]) };
        if hash != 0 && hash == s.drawn && s.input == s.input_set && blur == s.blur_set {
            drop(buffer);
            self.scratch = if scratch.capacity() > 1 << 20 { Vec::new() } else { scratch };
            self.surfs.insert(id, s);
            return;
        }
        s.drawn = hash;
        if up {
            let dst = unsafe { std::slice::from_raw_parts_mut(out_ptr, out_len) };
            crate::gfx::upscale(&scratch, bw, bh, dst, pw, ph);
        }
        // большой холст (обои, скриншот) не держим
        self.scratch = if scratch.capacity() > 1 << 20 { Vec::new() } else { scratch };
        let surf = s.layer.wl_surface().clone();
        if let Some(vp) = &s.viewport {
            vp.set_destination(s.w.max(1), s.h.max(1));
        }
        // повреждение — только сменившиеся плитки: часы бара меняют сотню пикселей, а не весь бар,
        // и композитор перезаливает и пересобирает (с размытием под баром) только их
        match (!tiles.is_empty() && tiles.len() == s.tiles.len() && tiles[0] == s.tiles[0]).then(|| changed_rects(&s.tiles[1..], &tiles[1..], bw, bh)) {
            Some(rects) => {
                for r in rects {
                    let q = to_phys(r, bw, bh, pw, ph);
                    surf.damage_buffer(q.x, q.y, q.w, q.h);
                }
            }
            None => surf.damage_buffer(0, 0, pw, ph),
        }
        s.tiles = tiles;
        // поверхность ввода (заголовки окон: только видимые куски)
        if s.input != s.input_set {
            if let Ok(r) = Region::new(&self.compositor) {
                if let Some(rects) = &s.input {
                    for q in rects {
                        r.add(q.x, q.y, q.w, q.h);
                    }
                    surf.set_input_region(Some(r.wl_region()));
                } else {
                    surf.set_input_region(None);
                }
            }
            s.input_set = s.input.clone();
        }
        if blur != s.blur_set {
            if let Some(mgr) = &self.fx_mgr {
                let fx = s.fx.get_or_insert_with(|| mgr.get_background_effect(&surf, &self.qh, ()));
                if blur.is_empty() {
                    fx.set_blur_region(None);
                } else if let Ok(r) = Region::new(&self.compositor) {
                    for q in &blur {
                        r.add(q.x, q.y, q.w, q.h);
                    }
                    fx.set_blur_region(Some(r.wl_region()));
                }
            }
            s.blur_set = blur;
        }
        let wants_frame = s.anim || s.kind == SKind::Wall;
        if wants_frame {
            surf.frame(&self.qh, surf.clone());
            s.frame_pending = true;
        }
        let _ = buffer.attach_to(&surf);
        s.layer.commit();
        // обои и шторка рисуются один раз: буфер у композитора, свой не держим. Пока идёт переход обоев (s.anim), буфер
        // остаётся: иначе обратный вызов кадра отпускал его и выходил, и переход замирал на первом кадре
        if matches!(s.kind, SKind::Wall | SKind::Curtain) && !s.anim {
            s.release_pool = true;
        }
        if done_closing {
            return;
        }
        let curtain = (s.kind == SKind::Curtain).then(|| s.output.clone());
        self.surfs.insert(id, s);
        if let Some(out) = curtain {
            self.curtain_drawn(id, &out);
        }
    }
}

/// отпечаток кадра: размер и пиксели (FNV по 64-битным словам — на бар ~30 мкс)
fn frame_hash(px: &[u32], dims: [i32; 4]) -> u64 {
    // FNV-1a по 8-байтным словам, а не по байтам: кадр — сотни килобайт, умножений в 8 раз меньше
    let mut h = yarro_px::FNV0;
    let mut eat = |v: u64| h = (h ^ v).wrapping_mul(0x0000_0100_0000_01b3);
    for d in dims {
        eat(d as u32 as u64);
    }
    let mut it = px.chunks_exact(2);
    for c in &mut it {
        eat(c[0] as u64 | (c[1] as u64) << 32);
    }
    for c in it.remainder() {
        eat(*c as u64);
    }
    h | 1
}

/// плитка повреждения в логических точках: строка бара — 4 плитки в высоту, часы — 2-3 в ширину
const TILE_W: i32 = 64;
const TILE_H: i32 = 16;
/// больше прямоугольников повреждения — один общий: композитору дешевле один большой, чем сотня мелких
const MAX_RECTS: usize = 16;

/// FNV каждой плитки TILE_W×TILE_H холста w×h, построчно
pub(crate) fn tile_hashes(px: &[u32], w: i32, h: i32) -> Vec<u64> {
    let (cols, rows) = ((w + TILE_W - 1) / TILE_W, (h + TILE_H - 1) / TILE_H);
    let mut out = vec![yarro_px::FNV0; (cols * rows) as usize];
    for y in 0..h {
        let row = &px[(y * w) as usize..((y + 1) * w) as usize];
        let base = ((y / TILE_H) * cols) as usize;
        for (c, chunk) in row.chunks(TILE_W as usize).enumerate() {
            let mut hh = out[base + c];
            for v in chunk {
                hh = (hh ^ *v as u64).wrapping_mul(0x0000_0100_0000_01b3);
            }
            out[base + c] = hh;
        }
    }
    out
}

/// сменившиеся плитки — прямоугольниками: подряд идущие в строке сливаются, одинаковые
/// соседние строки — тоже; больше MAX_RECTS — их общая рамка
pub(crate) fn changed_rects(old: &[u64], new: &[u64], w: i32, h: i32) -> Vec<R> {
    let cols = (w + TILE_W - 1) / TILE_W;
    let mut rects: Vec<R> = vec![];
    for (ri, (o, n)) in old.chunks(cols as usize).zip(new.chunks(cols as usize)).enumerate() {
        let y = ri as i32 * TILE_H;
        let th = TILE_H.min(h - y);
        let mut c = 0;
        while c < cols as usize {
            if o[c] == n[c] {
                c += 1;
                continue;
            }
            let start = c;
            while c < cols as usize && o[c] != n[c] {
                c += 1;
            }
            let x = start as i32 * TILE_W;
            let rw = (c as i32 * TILE_W).min(w) - x;
            // та же полоса строкой выше — продлить её вниз
            if let Some(up) = rects.iter_mut().find(|q| q.x == x && q.w == rw && q.y + q.h == y) {
                up.h += th;
            } else {
                rects.push(R::new(x, y, rw, th));
            }
        }
    }
    if rects.len() > MAX_RECTS {
        let (x0, y0) = (rects.iter().map(|q| q.x).min().unwrap_or(0), rects.iter().map(|q| q.y).min().unwrap_or(0));
        let (x1, y1) = (rects.iter().map(|q| q.x + q.w).max().unwrap_or(w), rects.iter().map(|q| q.y + q.h).max().unwrap_or(h));
        rects = vec![R::new(x0, y0, x1 - x0, y1 - y0)];
    }
    rects
}

/// логический прямоугольник холста bw×bh — в пиксели буфера pw×ph, с запасом в пиксель
/// (увеличение ближайшим соседом сдвигает края на долю пикселя)
pub(crate) fn to_phys(r: R, bw: i32, bh: i32, pw: i32, ph: i32) -> R {
    if (pw, ph) == (bw, bh) {
        return r;
    }
    let (sx, sy) = (pw as f64 / bw as f64, ph as f64 / bh as f64);
    let x0 = ((r.x as f64 * sx).floor() as i32 - 1).max(0);
    let y0 = ((r.y as f64 * sy).floor() as i32 - 1).max(0);
    let x1 = (((r.x + r.w) as f64 * sx).ceil() as i32 + 1).min(pw);
    let y1 = (((r.y + r.h) as f64 * sy).ceil() as i32 + 1).min(ph);
    R::new(x0, y0, x1 - x0, y1 - y0)
}

/// группа анимаций поверхности (config::ANIM_GROUPS); шторка — как окна
pub fn anim_group(k: &SKind) -> &'static str {
    match k {
        SKind::Popup | SKind::Catcher => "popups",
        SKind::Menu => "menus",
        SKind::Osd => "notifs",
        SKind::Widget(_) | SKind::EditBar => "widgets",
        SKind::Dock => "dock",
        _ => "windows",
    }
}

pub fn reveal_of(st: &State, s: &Surf, group: &str) -> (f32, bool) {
    if !st.set.anim() || st.set.reveal_for(group, s.closing) == "none" {
        return (if s.closing { 0.0 } else { 1.0 }, true);
    }
    // закрытие быстрее открытия
    let dur = st.set.anim_ms(group) * if s.closing { 0.7 } else { 1.0 };
    let t = (s.born.elapsed().as_secs_f32() * 1000.0 / dur).min(1.0);
    // открытие: быстро и мягко садится (ease-out cubic); закрытие: разгоняется (ease-in)
    let k = if s.closing { 1.0 - t * t } else { 1.0 - (1.0 - t).powi(3) };
    (k, t >= 1.0)
}

/// зеркалятся поверхности с интерфейсом (бар, окна, меню, уведомления, док); картинка рабочего стола и его виджеты остаются как есть
pub fn mirrors(k: &SKind) -> bool {
    matches!(k, SKind::Bar | SKind::Modal | SKind::Popup | SKind::Menu | SKind::Notifs | SKind::Osd | SKind::Tip | SKind::Dock)
}

#[cfg(test)]
mod tests {
    use super::{R, changed_rects, tile_hashes, to_phys};

    /// a commit damaged the whole buffer, so a clock tick made the compositor
    /// re-upload and recompose (and re-blur) the full bar every minute
    #[test]
    fn a_changed_clock_damages_only_its_tiles() {
        let (w, h) = (640, 32);
        let mut px = vec![0u32; (w * h) as usize];
        let before = tile_hashes(&px, w, h);
        // «часы»: 20×10 точек в x 600..620, y 10..20 — последняя колонка плиток
        for y in 10..20 {
            for x in 600..620 {
                px[(y * w + x) as usize] = 0xffff_ffff;
            }
        }
        let after = tile_hashes(&px, w, h);
        assert_eq!(changed_rects(&before, &after, w, h), vec![R::new(576, 0, 64, 32)]);
        assert!(changed_rects(&after, &after, w, h).is_empty(), "the same frame damages nothing");
    }

    #[test]
    fn many_scattered_tiles_become_one_bounding_rect() {
        let (w, h) = (64 * 40, 16);
        let mut px = vec![0u32; (w * h) as usize];
        let before = tile_hashes(&px, w, h);
        for c in (0..40).step_by(2) {
            px[(c * 64) as usize] = 1;
        }
        let rects = changed_rects(&before, &tile_hashes(&px, w, h), w, h);
        assert_eq!(rects, vec![R::new(0, 0, 64 * 39, 16)]);
    }

    #[test]
    fn a_partial_last_tile_and_fractional_scale_stay_inside_the_buffer() {
        let (w, h) = (100, 20);
        let px = vec![0u32; (w * h) as usize];
        let mut other = px.clone();
        other[(19 * w + 99) as usize] = 7;
        let rects = changed_rects(&tile_hashes(&px, w, h), &tile_hashes(&other, w, h), w, h);
        assert_eq!(rects, vec![R::new(64, 16, 36, 4)]);
        let q = to_phys(rects[0], w, h, 125, 25);
        assert!(q.x >= 0 && q.y >= 0 && q.x + q.w <= 125 && q.y + q.h <= 25, "{q:?}");
        assert!(q.x <= 80 && q.x + q.w >= 125, "covers the scaled tile: {q:?}");
    }
}
