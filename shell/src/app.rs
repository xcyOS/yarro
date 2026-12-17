// Ядро: Wayland (layer-shell, ввод, кадры), поверхности шелла, цикл событий, маршрутизация
// кликов в действия. Состояние, которое рисуется, — в State; ресурсы (шрифты, иконки) — в Res.

use crate::config::{self, Settings};
use crate::gfx::R;
use crate::icons::{self, Icons};
use crate::niri::{self, Niri};
use crate::sys::Sys;
use crate::theme::Theme;
use crate::ui::{Act, Field, Zone};
use crate::{audio, dbus, font::Fonts, launcher, media, menu, net, notif};

use calloop::{
    channel::{self, Sender},
    timer::{TimeoutAction, Timer},
    EventLoop, LoopHandle,
};
use calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::{
    compositor::{CompositorState, Region},
    output::OutputState,
    registry::RegistryState,
    seat::{
        keyboard::Modifiers,
        pointer::cursor_shape::CursorShapeManager, SeatState,
    },
    session_lock::{SessionLock, SessionLockState, SessionLockSurface},
    shell::{
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface},
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm},
};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer},
    Connection, QueueHandle,
};
use wayland_protocols::ext::background_effect::v1::client::{ext_background_effect_manager_v1, ext_background_effect_surface_v1};
use wayland_protocols::ext::idle_notify::v1::client::{ext_idle_notification_v1, ext_idle_notifier_v1};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1};
use wayland_protocols::wp::fractional_scale::v1::client::{wp_fractional_scale_manager_v1 as frac_mgr, wp_fractional_scale_v1 as frac};
use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::{zwp_keyboard_shortcuts_inhibit_manager_v1 as ksi_mgr, zwp_keyboard_shortcuts_inhibitor_v1 as ksi};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};

pub const BAR_H: i32 = 32;
pub const TITLE_H: i32 = 26;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modal {
    Launcher,
    Power,
    Settings,
    /// ответ из уведомления (reply.rs)
    Reply,
    /// выбор обоев (walls.rs)
    Walls,
    /// шпаргалка по клавишам (cheat.rs)
    Cheat,
    /// галерея компонентов (gallery.rs): `yarro open gallery`
    Gallery,
    /// режимы экранов (displaymode.rs): Super+P
    Displays,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SKind {
    Wall,
    Bar,
    Dim,
    Catcher,
    Modal,
    Popup,
    Menu,
    Notifs,
    Osd,
    Widget(u32),
    Title(u64),
    /// ручка размера в правом нижнем углу плавающего окна (titles.rs)
    Grip(u64),
    EditBar,
    /// сетка под виджетами, пока их расставляют (widgets.rs)
    EditGrid,
    /// шторка для трансляций и значок «скрыто» (curtain.rs)
    Curtain,
    CurtainBadge,
    Dock,
    DockEdge,
    /// подсказка у значка бара (tips.rs)
    Tip,
}

pub struct Surf {
    pub kind: SKind,
    pub layer: LayerSurface,
    pub output: String,
    pub w: i32,
    pub h: i32,
    pub configured: bool,
    pub pool: Option<SlotPool>,
    pub dirty: bool,
    pub frame_pending: bool,
    /// когда поверхность рисовалась в последний раз: анимация не чаще ~70 кадров в секунду на любом мониторе
    pub last_draw: Instant,
    pub anim: bool,
    pub zones: Vec<Zone>,
    /// подсказки поверхности (рамка, ключ): заполняются при отрисовке
    pub tips: Vec<(R, &'static str)>,
    pub closing: bool,
    pub born: Instant,
    pub viewport: Option<wp_viewport::WpViewport>,
    pub margin: (i32, i32),
    /// где поверхность сейчас у композитора (подтверждено wl_display.sync): события
    /// курсора приходят относительно именно этого места, а не только что запрошенного
    pub applied: (i32, i32),
    pub input: Option<Vec<R>>,
    pub input_set: Option<Vec<R>>,
    /// обои: буфер отдан и больше не нужен
    pub release_pool: bool,
    /// ещё ни разу не рисовалась: анимация появления считается от первого кадра
    pub fresh: bool,
    /// размытие фона через ext-background-effect: объект и отданный композитору регион
    pub fx: Option<ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1>,
    pub blur_set: Vec<R>,
    /// док: у какого края стоит
    pub anchor_side: String,
    /// физических пикселей на логический (wp_fractional_scale): буфер рисуется в нём,
    /// логический холст увеличивается ближайшим соседом — на HiDPI пиксели чёткие
    pub scale: f64,
    pub frac: Option<frac::WpFractionalScaleV1>,
    /// отпечаток последнего отданного кадра (0 — не было): тот же кадр второй раз не отдаётся —
    /// бар перерисовывается раз в секунду, а меняется обычно раз в минуту
    pub drawn: u64,
    /// хэши плиток последнего отданного кадра (render::tile_hashes): коммит повреждает только
    /// сменившиеся плитки, композитор пересобирает и перезаливает только их; пусто — всё
    pub tiles: Vec<u64>,
}

pub struct LockSurf {
    pub s: SessionLockSurface,
    /// монитор: по нему видно, у какого вывода экрана блокировки ещё нет
    pub wl: wl_output::WlOutput,
    pub output: String,
    pub w: i32,
    pub h: i32,
    pub pool: Option<SlotPool>,
    pub zones: Vec<Zone>,
    pub dirty: bool,
    pub scale: f64,
    pub frac: Option<frac::WpFractionalScaleV1>,
    pub vp: Option<wp_viewport::WpViewport>,
}

pub enum Msg {
    /// файлы или ядро: что-то поменялось (watch.rs)
    Watch(crate::watch::Event),
    /// ответ yarro-updates (updpage.rs): что ждёт обновления, или почему не вышло спросить
    Ups(Result<yarro_updates::model::UpdState, String>),
    /// what the health service found (health.rs): every five minutes and on request
    Health(Vec<crate::health::Finding>),
    /// список устройств KDE Connect (phone.rs)
    Phone(crate::phone::Found),
    /// итог записи регулятора железа (hw.rs): Err — текст для уведомления
    Hw(Result<(), String>),
    /// просьба экранного диктора (a11y.rs): узел и нажать ли его (иначе — только фокус)
    A11y(usize, bool),
    Niri(serde_json::Value),
    /// logind: система засыпает (sleep.rs)
    PrepareSleep,
    Ipc(String),
    Audio(audio::AudioState),
    Viz(Vec<f32>),
    Media(media::MediaState),
    /// живые плееры MPRIS (имена без «org.mpris.MediaPlayer2.»)
    Players(Vec<String>),
    Notif(notif::Incoming),
    NotifClose(u32),
    Tray(dbus::TrayEv),
    /// the games of the list, read in a thread (the games page)
    GameList(Vec<crate::games::GameRow>),
    /// the settings of one game, read in a thread
    GameItems(String, Vec<(String, String)>),
    TrayMenu(String, Vec<menu::MItem>),
    Net(net::NetState),
    Bt(net::BtState),
    /// индикатор приватности: кто пишет микрофон, кто держит камеру, кто смотрит трансляцию
    Mic(Vec<String>),
    /// яркость подсветки 0..1 (bright.rs); true — сменилась, показать OSD
    Bright(f32, bool),
    Camera(Vec<String>),
    CastWho(u64, String),
    /// прицел niri: app-id выбранного окна (пусто — отменили)
    CastPicked(String),
    Pam(bool),
    Prof(crate::profile::Prof),
    Clip(Vec<String>),
    /// миниатюра картинки из буфера (launcher.rs thumbs_start)
    ClipThumb(String, Option<crate::gfx::Img>),
    /// строка модуля-скрипта бара (plugins.rs)
    Plugin(String, crate::plugins::Plug),
    /// файлы для «/» в лаунчере: запрос и найденное
    Stability(crate::stability::Report),
    LFiles(String, Vec<std::path::PathBuf>),
    LauncherEntry(String, crate::launcher_entry::Entry),
    Art(String, Option<crate::gfx::Img>),
    /// текст песни нашёлся (или нет) для трека Lyrics.key
    Lyrics(crate::lyrics::Lyrics),
    /// ответ Open-Meteo (weather.rs)
    Weather(crate::weather::Weather),
    /// свои темы (themetab.rs): список, что сделано, применена ли тема (перечитать настройки)
    Themes(Vec<crate::bundle::Card>, String, bool),
    /// yarro подключён к конфигу niri или убран из него (нить кнопки во вкладке «система»)
    NiriLink(crate::niricfg::Status, String),
    /// ход установки модулей из первой настройки (wizinst.rs)
    Install(crate::wizinst::Ev),
    Theme,
    /// recolor --templates закончил: итог в restyle.json (restyle.rs)
    Restyled,
    /// превью наборов значков и курсоров (iconsets.rs)
    Sets(Box<crate::iconsets::Sets>),
    /// свой набор поставлен (имена) или нет; None — выбор отменён
    SetAdded(Option<Result<Vec<String>, String>>),
    /// кадры шторки готовы: номер включения, картинки по мониторам
    Curtain(u64, HashMap<String, crate::gfx::Img>),
    /// обои готовы (wall.rs): номер задания, картинка, акцент из неё
    Wall(u64, Option<crate::gfx::Img>, Option<u32>),
    /// папка выбора обоев прочитана (walls.rs): номер открытия, папка, картинки, сколько сверх MAX
    WallsListed(u64, std::path::PathBuf, Vec<std::path::PathBuf>, usize),
    /// миниатюра для выбора обоев (walls.rs): номер открытия, клетка, картинка
    WallThumb(u64, usize, Option<crate::gfx::Img>),
    /// ответ окна выбора xcy-files из выбора обоев: папка ли, что выбрано, вернуться ли в настройки
    WallsAsked(bool, Option<String>, bool),
    /// папка обоев из окна выбора, открытого из настроек (None — отменили)
    WallDir(Option<String>),
    /// мониторы, где обои рисует skwd-paper (skwd.rs, слои niri)
    SkwdLayers(Vec<String>),
    /// проверка обновлений (update.rs)
    Update(crate::update::Info),
}

pub struct Res {
    pub fonts: Fonts,
    pub icons: Icons,
    /// семейство, из которого собраны fonts (fontShell)
    pub font: String,
    /// набор, из которого собраны icons (iconTheme, «авто» — уже разрешённый в системный)
    pub iset: String,
}

pub struct Popup {
    pub kind: &'static str,
    /// откуда открыта: монитор и точка у модуля бара (panels.rs `popup_place`)
    pub at: (String, i32, i32),
}

pub struct State {
    pub set: Settings,
    pub t: Theme,
    pub niri: Niri,
    pub sys: Sys,
    pub apps: Vec<icons::App>,
    pub modal: Option<Modal>,
    pub popup: Option<Popup>,
    pub menu: Option<menu::MenuState>,
    pub bar_hidden: bool,
    pub launcher: launcher::LState,
    pub power_cur: usize,
    /// панель режимов экранов (Super+P)
    pub dm: crate::displaymode::Dm,
    pub stab: &'static str,
    /// прокрутка содержимого настроек: сдвиг и вкладка, к которой он относится
    pub sscroll: (i32, &'static str),
    /// высота содержимого открытой вкладки и списка вкладок с прошлого кадра
    pub sscroll_h: std::cell::Cell<i32>,
    pub stab_scroll: i32,
    pub stab_h: std::cell::Cell<i32>,
    pub hex: Field,
    pub field_focus: Option<&'static str>,
    pub prof: crate::profile::Prof,
    pub disp: crate::displays::Disp,
    pub syn: crate::syntab::SynPage,
    pub bar_ed: crate::settings::BarEd,
    pub sel_widget: u32,
    /// id раскладки, применённой последней (подсказка в настройках виджетов)
    pub layout_note: Option<String>,
    /// вкладка «виджеты»: справа список готовых скриптов вместо параметров виджета
    pub widget_scripts: bool,
    /// справа в настройках виджетов — раскладки, а не параметры виджета
    pub widget_layouts: bool,
    /// справа в настройках виджетов — стили подложек и отделка
    pub widget_panels: bool,
    /// справа в настройках виджетов — обзор видов с образцами
    pub widget_gallery: bool,
    /// уровень подсветки клавиатуры до простоя (kbdlight.rs); None — не гасили
    pub kbd_saved: Option<u32>,
    pub editing: bool,
    /// расстановка модулей бара («свободно»): своя, отдельная от расстановки виджетов — виджеты при ней не трогаются
    pub bar_editing: bool,
    /// к какой линии креста (по x, по y) прилип виджет, который тащат: она горит на сетке
    pub snap_cross: (bool, bool),
    pub notifs: notif::Notifs,
    /// образец во вкладке анимаций: группа и когда пошёл (animtab.rs)
    pub anim_demo: Option<(u8, std::time::Instant)>,
    pub osd: Option<(&'static str, Instant)>,
    /// подсказка бара: ждёт или показана
    pub tip: Option<crate::tips::Tip>,
    /// характер (personality.rs): лимиты реплик, последнее известное «от сети», «полная» уже сказана
    pub quip: crate::personality::Gate,
    /// the latest findings of the health service (the bar indicator and the diagnostics page read them)
    pub health: Vec<crate::health::Finding>,
    /// телефон через KDE Connect (phone.rs)
    pub phone: crate::phone::Phone,
    /// страница «обновлений»: 0 — рабочий стол (сам yarro), 1 — софт (пакеты дистрибутива)
    pub upd_page: u8,
    /// шпаргалка по клавишам: поиск и прокрутка
    pub cheat: crate::cheat::Cheat,
    pub ac_prev: Option<bool>,
    /// питание в прошлый раз для правил профиля (profile.rs); None — ещё не смотрели
    pub pol_prev: Option<bool>,
    pub full_said: bool,
    /// шторка для трансляций опущена
    pub curtain: Option<crate::curtain::Curtain>,
    /// плитка, которую только что нажали: ключ, каким она должна стать, когда (Y4: ждём, получилось, не вышло)
    pub tile_pending: Option<(&'static str, bool, std::time::Instant)>,
    /// выход, перезагрузка, выключение — вторым нажатием (DH13): что взведено первым и когда
    pub power_arm: Option<(String, std::time::Instant)>,
    /// индикатор приватности (privacy.rs): кто пишет микрофон, кто держит камеру, у каких потоков
    /// PipeWire уже спрошено, кто смотрит
    pub mic: Vec<String>,
    /// идёт запись экрана (recording.rs): красная точка в баре
    pub recording: bool,
    /// какая группа программы развёрнута в истории уведомлений (ключ notif::group_key)
    pub notif_open: Option<String>,
    /// «не беспокоить» на прошлой проверке (с учётом расписания): сменилось — перерисовать значки
    pub dnd_shown: bool,
    /// дерево доступности последней отрисовки окна настроек (yarro_px::a11y) и выбранный клавишей Tab узел; кольцо фокуса рисует settings.rs
    pub a11y_nodes: std::cell::RefCell<Vec<yarro_px::a11y::Node>>,
    pub a11y_focus: Option<usize>,
    /// где кольцо фокуса нарисовано в этом кадре: расходится с рамкой узла (прокрутка) — нужен ещё кадр
    pub a11y_ring: std::cell::Cell<Option<yarro_px::gfx::R>>,
    /// снимки настроек до каждого изменения, последний — перед самым свежим (отмена в окне настроек, Ctrl+Z); в памяти, до 40
    pub set_history: Vec<String>,
    /// доля яркости экрана (ноутбук; None — подсветки нет или ещё не менялась)
    pub bright: Option<f32>,
    pub camera: Vec<String>,
    pub cast_asked: Vec<(u64, u32)>,
    pub audio: audio::AudioState,
    /// показанный плеер (media_pick_sync), все живые и выбранный в шапке всплывашки (#24)
    pub media: media::MediaState,
    pub players: Vec<media::MediaState>,
    pub media_pick: String,
    pub art: HashMap<String, Option<std::rc::Rc<crate::gfx::Img>>>,
    /// текст песни текущего трека (#13): ищется, только когда всплывашка его показывает
    pub lyrics: crate::lyrics::Lyrics,
    /// погода (weather.rs): последний ответ, идёт ли запрос, когда спрашивали, поле города
    pub weather: crate::weather::Weather,
    pub weather_busy: bool,
    pub weather_try: Option<Instant>,
    pub weather_field: Field,
    /// вкладка «цвет»: страница «темы», свои темы и последнее действие с ними (themetab.rs)
    /// раздел вкладки «цвет»: 0 — палитра, 1 — свои темы, 2 — программы (#17)
    pub color_page: u8,
    /// итог перекраски программ и своих шаблонов (restyle.rs) и слепок папки шаблонов
    pub restyle: crate::restyle::Status,
    pub tpl_stamp: Option<u64>,
    /// наборы значков и курсоров для настроек → вид (None — не собраны), сборка идёт, итог установки своего
    pub sets: Option<crate::iconsets::Sets>,
    pub sets_busy: bool,
    pub sets_note: String,
    pub themes: Vec<crate::bundle::Card>,
    pub theme_note: String,
    pub viz: Vec<f32>,
    /// куда тянут полосу позиции (доля трека); перемотка — когда отпустят
    pub seek: Option<f32>,
    pub net: net::NetState,
    pub bt: net::BtState,
    pub wifi_pass: Field,
    /// поиск по истории уведомлений (календарь → справа)
    pub notif_q: Field,
    pub wifi_target: String,
    /// о низком заряде уже сказали: 1 — на 10%, 2 — на 5%; сбрасывается на зарядке
    pub bat_warn: u8,
    pub tray: Vec<dbus::TrayItem>,
    pub locked: bool,
    /// когда заперли: медуза на экране блокировки двигается только первые секунды (потом не будит ради украшения)
    pub locked_at: Option<Instant>,
    pub lock_field: Field,
    pub lock_status: String,
    pub lock_fails: u32,
    pub lock_shake: Option<Instant>,
    pub cal_month: i32,
    pub blink: bool,
    /// кадр движения знака yarro (0..brand::FRAMES): идёт только там, где знак виден (tick.rs)
    pub jelly: u8,
    pub wall: Option<std::rc::Rc<crate::gfx::Img>>,
    /// прежние обои на время перехода к новым (DH2): клетки старой картинки тают узором Байера; после перехода — None
    pub wall_prev: Option<std::rc::Rc<crate::gfx::Img>>,
    /// выбор обоев показывает карточку на самом рабочем столе, пока её не выбрали (Some(None) — пиксельные из палитры);
    /// Esc или закрытие возвращают свои обои, выбор оставляет показанные
    pub wall_preview: Option<Option<std::path::PathBuf>>,
    /// следующая смена обоев — сразу, без таяния (колода: и примерка, и выбор — мгновенно, как просил человек)
    pub wall_instant: bool,
    /// акцент примеряемых обоев (колода, «цвета по обоям»): тема стола уже в нём, но в настройки он ещё не записан
    pub accent_preview: Option<u32>,
    /// когда сменились обои (начало перехода)
    pub wall_changed: std::time::Instant,
    /// в wall лежит уменьшенная копия (wall_park): полная уже у niri
    pub wall_parked: bool,
    pub wall_stamp: u64,
    pub started: Instant,
    pub rss: f32,
    pub titles: HashMap<u64, crate::titles::TitleGeo>,
    pub wall_field: Field,
    pub keys: crate::keys::KeysUi,
    pub game: crate::games::GameMode,
    /// что есть для игр (проверяется при открытии вкладки «игры»)
    pub game_probe: crate::gameboost::Probe,
    /// the games of the list (yarro-game), read when the games page opens
    pub game_list: Vec<crate::games::GameRow>,
    /// the game whose settings are open on the page (its id) and the settings: (key, value)
    pub game_open: Option<(String, Vec<(String, String)>)>,
    /// конфиг niri: подключён ли yarro (вкладка «система» открылась — tab_probe) и что вышло из кнопки
    pub niri_link: crate::niricfg::Status,
    /// первая настройка открыта (окно настроек в виде шагов) и пора ли её открыть (первый вход)
    pub welcome: Option<crate::welcome::Welcome>,
    /// мастер закрыт, но не пройден: следующее открытие настроек вернётся в него, на тот же шаг
    pub welcome_parked: Option<crate::welcome::Welcome>,
    pub welcome_due: bool,
    /// какие модули стоят: вкладки без своего модуля прячутся
    pub mods_here: crate::welcome::Here,
    pub niri_note: String,
    pub night: crate::night::Night,
    pub caffeine: crate::caffeine::Caffeine,
    /// модули бара из скриптов (~/.config/yarro/scripts)
    pub plugins: crate::plugins::Plugins,
    pub session: crate::session::Session,
    /// skwd-wall: что выбрано, его палитра, где рисует сам (skwd.rs)
    pub skwd: crate::skwd::Skwd,
    /// skwd-wall стоит на машине (проверяется при открытии настроек)
    pub skwd_here: bool,
    /// экран входа: стоит ли, включён ли greetd, как прошёл последний запуск (вкладка «экран входа»)
    pub login_probe: crate::login::Probe,
    /// виджет без подложки стоит на светлых обоях (widgets.rs, widget_contrast)
    pub widget_bg: HashMap<u32, bool>,
    pub game_field: Field,
    /// окно ответа из уведомления
    pub reply: crate::reply::Reply,
    /// координаты для ночного света
    pub geo_field: Field,
    /// поиск по вкладкам настроек (поле над списком вкладок)
    pub search_field: Field,
    /// выбранная строка результатов поиска настроек: (запрос, номер)
    pub search_sel: (String, usize),
    /// сдвиг списка результатов поиска (страница под ним листается отдельно: sscroll)
    pub search_scroll: i32,
    /// «сбросить страницу» нажата один раз: вкладка и когда (второй щелчок в течение пяти секунд сбрасывает)
    pub reset_armed: Option<(&'static str, Instant)>,
    /// настройки xcy-shot (вкладка «скриншоты»)
    pub shot_cfg: crate::shotcfg::ShotCfg,
    pub shot_field: Field,
    pub rec_field: Field,
    pub float_field: Field,
    /// имя нового дизайна бара (и переименования своего)
    pub bar_name: Field,
    /// поле «тихие программы» (настройки → уведомления)
    pub muted_field: Field,
    pub cast_field: Field,
    /// идёт прицел niri «какое окно спрятать из трансляций»; true — потом вернуть настройки
    pub cast_pick: Option<bool>,
    pub dock_hover: bool,
    pub dock_leave: Option<Instant>,
    pub dock_bounce: Vec<(String, Instant)>,
    /// числа и прогресс от программ (ключ — id программы без .desktop, в нижнем регистре), launcher_entry.rs
    /// отпечаток папок программ, при котором прочитан список apps (px::icons::apps_stamp)
    pub apps_stamp: u128,
    /// что показывает вкладка «состояние» (diagtab.rs); собирается при открытии вкладки
    pub diag: Option<crate::diagtab::Diag>,
    pub launcher_entries: std::collections::HashMap<String, crate::launcher_entry::Entry>,
    /// наведение в доке для анимации: (сейчас, до этого, когда сменилось)
    pub dock_hov: std::cell::Cell<(Option<usize>, Option<usize>, Instant)>,
    pub trash_full: bool,
    pub upd: crate::update::Upd,
    /// новая страница обновлений (updpage.rs): ответ yarro-updates, раскрытая группа
    pub ups: crate::updpage::Ups,
    /// выбор обоев: папка, клетки, миниатюры видимых строк
    pub walls: crate::walls::Walls,
}

pub struct Press {
    pub sid: u32,
    pub act: Act,
    pub button: u32,
    pub x: f64,
    pub y: f64,
    pub zone: R,
    /// абсолютная позиция на экране в момент нажатия (для перетаскивания)
    pub ax: f64,
    pub ay: f64,
    pub moved: bool,
    pub start: (i32, i32),
    /// где стояла поверхность при нажатии: пока кнопка зажата, композитор (smithay
    /// ClickGrab) считает координаты курсора от этого места, даже если поверхность уехала
    pub origin: (i32, i32),
    /// размер поверхности при нажатии (ручки размера виджета считают от него); у модуля бара в режиме «свободно» — его прежний сдвиг
    pub size0: (i32, i32),
}

pub struct App {
    pub conn: Connection,
    pub qh: QueueHandle<App>,
    pub handle: LoopHandle<'static, App>,
    pub tx: Sender<Msg>,
    pub(crate) registry: RegistryState,
    pub(crate) seat: SeatState,
    pub outputs: OutputState,
    pub(crate) compositor: CompositorState,
    pub(crate) layer_shell: LayerShell,
    pub(crate) shm: Shm,
    pub(crate) cursor_mgr: Option<CursorShapeManager>,
    pub(crate) cursor_dev: Option<WpCursorShapeDeviceV1>,
    pub(crate) cursor_now: Option<Shape>,
    pub(crate) viewporter: Option<wp_viewporter::WpViewporter>,
    pub(crate) fx_mgr: Option<ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1>,
    /// запись сочетаний во вкладке «клавиши»: niri отдаёт шеллу все клавиши
    pub(crate) ksi_mgr: Option<ksi_mgr::ZwpKeyboardShortcutsInhibitManagerV1>,
    pub(crate) ksi: Option<ksi::ZwpKeyboardShortcutsInhibitorV1>,
    pub(crate) frac_mgr: Option<frac_mgr::WpFractionalScaleManagerV1>,
    /// логический холст перед увеличением (HiDPI); большой — освобождается сразу
    pub(crate) scratch: Vec<u32>,
    /// когда отдать ядру код, который больше не исполняется (yarro_px::shed_code): через 30 с после
    /// старта и после закрытия настроек или выбора обоев (их код велик, а нужен изредка)
    pub(crate) shed_at: Option<Instant>,
    /// когда в последний раз проверяли, жива ли служба yarro-agents
    pub(crate) agents_seen: Instant,
    /// копилка шагов колеса и тачпада (yarro_px::wheel)
    pub(crate) wheel: yarro_px::wheel::Steps,
    /// нить сна ждёт здесь «заперто», чтобы отпустить сон (sleep.rs)
    pub(crate) sleep_ack: Option<std::sync::mpsc::Sender<()>>,
    pub(crate) lock_state: SessionLockState,
    pub lock: Option<SessionLock>,
    pub lock_surfs: Vec<LockSurf>,
    pub(crate) idle: Option<ext_idle_notifier_v1::ExtIdleNotifierV1>,
    pub(crate) idle_notes: Vec<ext_idle_notification_v1::ExtIdleNotificationV1>,
    pub(crate) idle_cfg: (u32, u32, u32),
    pub(crate) pointer: Option<wl_pointer::WlPointer>,
    pub(crate) keyboard: Option<wl_keyboard::WlKeyboard>,
    pub(crate) enter_serial: u32,
    pub surfs: HashMap<u32, Surf>,
    pub(crate) next_id: u32,
    /// курсор: (поверхность, x, y); для экрана блокировки sid = u32::MAX - n
    pub ptr: Option<(u32, f64, f64)>,
    pub press: Option<Press>,
    pub(crate) last_click: Option<(Act, Instant)>,
    pub kb_surf: Option<u32>,
    pub mods: Modifiers,
    pub res: Res,
    pub st: State,
    pub set_saved: String,
    /// мост к экранному диктору (a11y.rs, feature `a11y`)
    #[cfg(feature = "a11y")]
    pub a11y: yarro_px::a11y_bridge::Sync,
    /// следующая запись настроек — это сама отмена: её состояние в историю не кладём
    pub(crate) set_undoing: bool,
    /// настройки на момент последней сверки с файлом: пока они те же, JSON не собирается
    /// (flush идёт на каждом проходе цикла — при эквалайзере 30 раз в секунду)
    pub(crate) set_seen: Settings,
    pub(crate) set_mtime: Option<std::time::SystemTime>,
    pub(crate) last_sample: Instant,
    pub(crate) last_min: u32,
    /// когда тик: в покое — к началу следующей минуты (tick.rs); событие может приблизить его, не отдалить
    pub(crate) next_tick: Instant,
    pub(crate) every: crate::tick::Every,
    /// что показывали несекундные модули бара на прошлом замере (tick.rs)
    pub(crate) bar_seen: crate::tick::BarSeen,
    pub(crate) palette_written: String,
    /// обои: ключ того, из чего собрана текущая картинка, и номер последнего задания
    pub wall_key: String,
    pub wall_job: u64,
    /// когда пришла последняя картинка обоев; идёт пересчёт отложенной (wall_need)
    pub wall_at: Instant,
    pub wall_reload: bool,
    /// иероглиф рисуется поверх готовой картинки: его переключение — только перерисовка
    pub wall_kanji: bool,
    /// номер последнего включения шторки (поздний кадр от прошлого — мимо)
    pub curtain_wanted: u64,
    pub quit: bool,
    /// выйти и запустить себя заново (тот же путь: после обновления — новый бинарь)
    pub restart: bool,
    /// где открыть меню программы трея: монитор, x, y
    pub tray_anchor: Option<(String, i32, i32)>,
    /// окно, которое тянут за заголовок или угол, и сколько сдвига (размера) niri уже отправлено
    pub tdrag: Option<(u64, (f64, f64))>,
    /// окно настроек сдвинуто за заголовок: его поверхность и левый верхний угол; mdrag —
    /// угол в начале текущего перетаскивания
    pub modal_at: Option<(u32, (i32, i32))>,
    pub mdrag: Option<(i32, i32)>,
    /// ползунок пиксельности сменил шрифт программ / курсор, recolor ещё не звали
    pub look_pending: (bool, bool),
}

pub(crate) const LOCK_BASE: u32 = u32::MAX - 64;

impl State {
    pub fn new(set: Settings, niri: Niri) -> State {
        let _ = yarro_px::look::Look::from_json(&set.style_value(), Some(set.light));
        State {
            t: set.theme().apply(),
            niri,
            sys: Sys::new(),
            apps: icons::load_apps(),
            modal: None,
            popup: None,
            menu: None,
            bar_hidden: false,
            launcher: launcher::LState::default(),
            power_cur: 0,
            dm: Default::default(),
            stab: "color",
            sscroll: (0, ""),
            sscroll_h: Default::default(),
            stab_scroll: 0,
            stab_h: Default::default(),
            hex: Field::default(),
            field_focus: None,
            prof: Default::default(),
            disp: Default::default(),
            syn: Default::default(),
            bar_ed: Default::default(),
            sel_widget: 0,
            layout_note: None,
            widget_scripts: false,
            widget_layouts: false,
            widget_panels: false,
            widget_gallery: false,
            kbd_saved: None,
            editing: false,
            bar_editing: false,
            snap_cross: (false, false),
            notifs: notif::Notifs::default(),
            anim_demo: None,
            osd: None,
            tip: None,
            quip: Default::default(),
            health: vec![],
            phone: Default::default(),
            upd_page: 0,
            cheat: Default::default(),
            ac_prev: None,
            pol_prev: None,
            full_said: false,
            curtain: None,
            tile_pending: None,
            power_arm: None,
            mic: vec![],
            recording: crate::recording::running().is_some(),
            notif_open: None,
            dnd_shown: false,
            a11y_nodes: std::cell::RefCell::new(Vec::new()),
            a11y_focus: None,
            a11y_ring: std::cell::Cell::new(None),
            set_history: Vec::new(),
            bright: None,
            camera: vec![],
            cast_asked: vec![],
            audio: audio::AudioState::default(),
            media: media::MediaState::default(),
            players: Vec::new(),
            media_pick: String::new(),
            art: HashMap::new(),
            lyrics: Default::default(),
            weather: crate::weather::cached(),
            weather_busy: false,
            weather_try: None,
            weather_field: Field::default(),
            color_page: 0,
            restyle: crate::restyle::load(),
            tpl_stamp: None,
            sets: None,
            sets_busy: false,
            sets_note: String::new(),
            themes: vec![],
            theme_note: String::new(),
            viz: vec![],
            seek: None,
            net: net::NetState::default(),
            bt: net::BtState::default(),
            wifi_pass: Field::default(),
            notif_q: Field::default(),
            wifi_target: String::new(),
            bat_warn: 0,
            tray: vec![],
            locked: false,
            lock_field: Field::default(),
            lock_status: String::new(),
            lock_fails: 0,
            lock_shake: None,
            cal_month: 0,
            blink: true,
            locked_at: None,
            jelly: 0,
            wall: None,
            wall_prev: None,
            wall_preview: None,
            wall_instant: false,
            accent_preview: None,
            wall_changed: std::time::Instant::now(),
            wall_parked: false,
            wall_stamp: 0,
            started: Instant::now(),
            rss: 0.0,
            titles: HashMap::new(),
            wall_field: Field::default(),
            keys: Default::default(),
            game: Default::default(),
            game_probe: Default::default(),
            game_list: vec![],
            game_open: None,
            niri_link: Default::default(),
            welcome: None,
            welcome_parked: None,
            welcome_due: false,
            mods_here: crate::welcome::Here::probe(),
            niri_note: String::new(),
            night: Default::default(),
            caffeine: Default::default(),
            plugins: Default::default(),
            session: Default::default(),
            skwd: Default::default(),
            skwd_here: false,
            login_probe: Default::default(),
            widget_bg: HashMap::new(),
            game_field: Field::default(),
            reply: Default::default(),
            geo_field: Field::default(),
            search_field: Field::default(),
            search_sel: (String::new(), 0),
            search_scroll: 0,
            reset_armed: None,
            shot_cfg: crate::shotcfg::ShotCfg::load(),
            shot_field: Field::default(),
            rec_field: Field::default(),
            float_field: Field::default(),
            bar_name: Field::default(),
            muted_field: Field::default(),
            cast_field: Field::default(),
            cast_pick: None,
            dock_hover: false,
            dock_leave: None,
            dock_bounce: vec![],
            diag: None,
            apps_stamp: 0,
            launcher_entries: Default::default(),
            dock_hov: std::cell::Cell::new((None, None, Instant::now())),
            trash_full: false,
            upd: crate::update::Upd::load(),
            ups: Default::default(),
            walls: Default::default(),
            set,
        }
    }
}

/// набор значков шелла: выбранный (iconTheme) или, при «авто», тот, что сейчас у системы
pub fn icon_set(theme: &str) -> String {
    if theme.is_empty() {
        crate::icons::system_theme()
    } else {
        theme.to_string()
    }
}

pub fn run() {
    crate::proc::note_inherited();
    // настроек ещё нет совсем (шелл поставлен пакетом, установщик не запускался): первый вход —
    // с первой настройкой, как после install.sh
    if !yarro_px::paths::shell_settings().exists() && !crate::config::state_dir().join("install.json").exists() {
        let _ = std::fs::create_dir_all(crate::config::state_dir());
        let _ = std::fs::write(crate::config::state_dir().join("first-run"), "");
    }
    // файлы старых версий — в ~/.config/yarro (dirs.rs); команды читают и старые, пока шелл их не перенёс
    crate::dirs::migrate();
    // из TTY или по ssh: понятная строка вместо паники
    // No compositor to run in (a TTY, ssh, or a logout that left the socket FILE behind with nobody listening) is not a crash: the shell
    // ends cleanly, so niri's start loop stops and nothing is recorded that would later start the next session in safe mode.
    let Ok(conn) = Connection::connect_to_env() else {
        eprintln!("yarrod: no Wayland display (start it inside niri, or set WAYLAND_DISPLAY)");
        std::process::exit(0);
    };
    // the compositor can also go away between the connection and the first answer
    let Ok((globals, mut queue)) = registry_queue_init::<App>(&conn) else {
        eprintln!("yarrod: the compositor went away");
        std::process::exit(0);
    };
    let qh = queue.handle();
    let mut ev: EventLoop<'static, App> = EventLoop::try_new().expect("event loop");
    let handle = ev.handle();

    let (tx, rx) = channel::channel::<Msg>();
    handle
        .insert_source(rx, |e, _, app: &mut App| {
            if let channel::Event::Msg(m) = e {
                app.on_msg(m);
            }
        })
        .expect("message channel");

    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("layer-shell");
    let shm = Shm::bind(&globals, &qh).expect("wl_shm");
    let cursor_mgr = CursorShapeManager::bind(&globals, &qh).ok();
    let viewporter: Option<wp_viewporter::WpViewporter> = globals.bind(&qh, 1..=1, ()).ok();
    let fx_mgr: Option<ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1> = globals.bind(&qh, 1..=1, ()).ok();
    let idle: Option<ext_idle_notifier_v1::ExtIdleNotifierV1> = globals.bind(&qh, 1..=1, ()).ok();
    let ksi_mgr: Option<ksi_mgr::ZwpKeyboardShortcutsInhibitManagerV1> = globals.bind(&qh, 1..=1, ()).ok();
    let frac_mgr: Option<frac_mgr::WpFractionalScaleManagerV1> = globals.bind(&qh, 1..=1, ()).ok();

    let set = Settings::load();
    crate::i18n::set(&set.lang);
    yarro_px::rtl::set_digits(set.arabic_digits);
    yarro_px::time::set_hour12(set.clock12);
    yarro_px::gfx::set_vector_icons(set.vector_icons());
    let iset = icon_set(&set.icon_theme);
    let mut icons = Icons::new(&iset);
    icons.set_style(set.theme().icon_ramp(), set.icon_pixel, set.icon_tint);
    let set_saved = set.to_json();
    let set_font = set.font_family();

    let mut niri = Niri::new();
    niri.stacking = niri.stacking || set.stacking;

    let mut st = State::new(set, niri);
    st.notifs.leave_s = crate::notif::leave_s(&st.set);

    let mut app = App {
        conn: conn.clone(),
        qh: qh.clone(),
        handle: handle.clone(),
        tx: tx.clone(),
        registry: RegistryState::new(&globals),
        seat: SeatState::new(&globals, &qh),
        outputs: OutputState::new(&globals, &qh),
        compositor,
        layer_shell,
        shm,
        cursor_mgr,
        cursor_dev: None,
        cursor_now: None,
        viewporter,
        fx_mgr,
        ksi_mgr,
        ksi: None,
        frac_mgr,
        scratch: vec![],
        shed_at: Some(Instant::now() + Duration::from_secs(30)),
        agents_seen: Instant::now(),
        wheel: Default::default(),
        sleep_ack: None,
        lock_state: SessionLockState::new(&globals, &qh),
        lock: None,
        lock_surfs: vec![],
        idle,
        idle_notes: vec![],
        idle_cfg: (0, 0, 0),
        pointer: None,
        keyboard: None,
        enter_serial: 0,
        surfs: HashMap::new(),
        next_id: 1,
        ptr: None,
        press: None,
        last_click: None,
        kb_surf: None,
        mods: Modifiers::default(),
        res: Res { fonts: Fonts::with(&set_font), icons, font: set_font, iset },
        st,
        set_saved,
        #[cfg(feature = "a11y")]
        a11y: Default::default(),
        set_undoing: false,
        set_seen: Settings::default(),
        set_mtime: std::fs::metadata(config::settings_path()).and_then(|m| m.modified()).ok(),
        last_sample: Instant::now(),
        last_min: 99,
        next_tick: Instant::now() + Duration::from_millis(300),
        every: crate::tick::Every::new(Instant::now()),
        bar_seen: Default::default(),
        palette_written: String::new(),
        wall_key: String::new(),
        wall_job: 0,
        wall_at: Instant::now(),
        wall_reload: false,
        wall_kanji: true,
        curtain_wanted: 0,
        quit: false,
        restart: false,
        tray_anchor: None,
        tdrag: None,
        look_pending: (false, false),
        modal_at: None,
        mdrag: None,
    };

    // нити: niri, IPC, D-Bus (уведомления, трей), звук, музыка
    {
        let tx = tx.clone();
        // under syndr the same events come from its state (syndrwin.rs): bar, dock and titles need no second path
        let send = move |v| {
            let _ = tx.send(Msg::Niri(v));
        };
        if crate::syndr::active() {
            crate::syndrwin::spawn_stream(send);
        } else {
            niri::spawn_stream(send);
        }
    }
    crate::ipc::serve(tx.clone());
    crate::launcher_entry::spawn(tx.clone());
    dbus::spawn(tx.clone(), app.st.set.agent_notif, app.st.set.agent_tray);
    // первый вход после установки: первая настройка в окне настроек (welcome_tick откроет её, как
    // только есть экран; закрытие снимает метку)
    app.st.welcome_due = crate::config::state_dir().join("first-run").exists();
    // окна паролей, показ экрана и автоподключение — отдельная служба; второй экземпляр выйдет сам
    if crate::proc::have("yarro-agents") {
        App::spawn(&["yarro-agents".to_string()]);
    }
    crate::profile::refresh(None, tx.clone());
    crate::profile::spawn_watch(tx.clone());
    audio::spawn(tx.clone());
    media::spawn(tx.clone());
    net::spawn_bt(tx.clone());
    crate::bright::spawn(tx.clone());
    app.sleep_ack = Some(crate::sleep::spawn(tx.clone()));
    app.write_palette();
    crate::prefs::write_style(&app.st.set);
    // экрану входа — вид сейчас: после обновления шелла файл иначе ждал бы первой смены настроек
    crate::login::publish(&app.st.set);
    // кто отвечает за порталы, зависит от поставленных модулей
    crate::agents::write_portals(&app.st.set);
    // обои: при старте палитра обычно та же, recolor не запускается — готовим картинку сами
    app.sync_wall();
    app.write_fx();
    crate::keys::write(&app.st.set);
    app.setup_idle();
    app.side_sync();
    // «стол» при входе включится, когда придёт список окон (см. on_msg)

    // 90 s of running well: this configuration is the last good one (cfgsnap.rs; not in safe mode, that run proves nothing)
    handle
        .insert_source(Timer::from_duration(Duration::from_secs(90)), |_, _, _app: &mut App| {
            if !crate::crashlog::safe() {
                crate::cfgsnap::mark_good();
            }
            TimeoutAction::Drop
        })
        .expect("timer");
    // how long the shell took from its first line to a loop that serves the screen; kept for the problem report and the soak script
    if let Some(t) = crate::STARTED.get() {
        let ms = t.elapsed().as_millis();
        eprintln!("yarrod: ready in {ms} ms");
        let d = yarro_px::paths::cache_dir().join("yarro");
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("startup-ms"), ms.to_string());
    }
    // started by systemd (Type=notify): ready now, and a ping every 20 s so the watchdog knows the shell is not frozen
    if crate::sdnotify::wanted() {
        crate::sdnotify::ready();
        handle
            .insert_source(Timer::from_duration(Duration::from_secs(20)), |_, _, _app: &mut App| {
                crate::sdnotify::watchdog();
                TimeoutAction::ToDuration(Duration::from_secs(20))
            })
            .expect("timer");
    }
    crate::watch::spawn(app.tx.clone());
    // the health service: a first look 20 s after the start, then every five minutes; a thread does the looking (a few small programs),
    // the shell only receives the findings
    handle
        .insert_source(Timer::from_duration(Duration::from_secs(20)), |_, _, app: &mut App| {
            let tx = app.tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Msg::Health(crate::health::evaluate(&crate::health::probe())));
            });
            TimeoutAction::ToDuration(Duration::from_secs(300))
        })
        .expect("timer");

    // мониторы, сиденье: первые события — сразу, до цикла
    let _ = queue.roundtrip(&mut app);
    let _ = queue.roundtrip(&mut app);
    WaylandSource::new(conn.clone(), queue).insert(handle.clone()).expect("wayland source");
    // перезапуск или падение под замком: сеанс у niri заперт, а замка нет — запираем снова, до первого кадра
    if crate::lock::was_locked() {
        app.lock_now();
    } else {
        // метки нет или она от прошлого niri (шелл упал под замком, потом новый вход): yarro-agents не должен
        // считать этот сеанс запертым
        crate::lock::flag(false);
    }
    app.flush();
    loop {
        // the tick is the loop's own deadline, not a timer source: an event that wants it sooner (a popup opened while the
        // idle tick waits for the next minute) brings it forward without re-arming anything
        let wait = app.next_tick.saturating_duration_since(Instant::now());
        if ev.dispatch(Some(wait), &mut app).is_err() {
            break;
        }
        let now = Instant::now();
        if now >= app.next_tick {
            app.tick();
            app.next_tick = Instant::now() + app.tick_interval();
        } else {
            app.next_tick = app.next_tick.min(now + app.tick_interval());
        }
        app.flush();
        if app.quit || app.restart {
            break;
        }
    }
    if app.restart {
        app.save_now();
        // exec вместо выхода: петля автозапуска niri после чистого выхода не перезапускает
        use std::os::unix::process::CommandExt;
        let args: Vec<String> = std::env::args().skip(1).collect();
        drop(app);
        let e = std::process::Command::new(yarro_px::paths::self_exe()).args(args).exec();
        eprintln!("restart: {e}");
        std::process::exit(1);
    }
}

impl App {
    // ── поверхности ─────────────────────────────────────────────────────────
    pub fn output_obj(&self, name: &str) -> Option<wl_output::WlOutput> {
        self.outputs.outputs().find(|o| self.outputs.info(o).and_then(|i| i.name.clone()).as_deref() == Some(name))
    }
    pub fn output_names(&self) -> Vec<String> {
        self.outputs.outputs().filter_map(|o| self.outputs.info(&o).and_then(|i| i.name.clone())).collect()
    }
    pub fn output_size(&self, name: &str) -> (i32, i32) {
        self.outputs
            .outputs()
            .filter_map(|o| self.outputs.info(&o))
            .find(|i| i.name.as_deref() == Some(name))
            .and_then(|i| i.logical_size)
            .unwrap_or((1920, 1080))
    }
    /// монитор, на котором сейчас работает человек
    pub fn focus_out(&self) -> String {
        let f = self.st.niri.focused_output();
        if !f.is_empty() && self.output_names().contains(&f) {
            return f;
        }
        self.output_names().into_iter().next().unwrap_or_default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn mk(&mut self, kind: SKind, output: &str, layer: Layer, ns: &str, anchor: Anchor, size: (i32, i32), margin: (i32, i32, i32, i32), excl: i32, kb: KeyboardInteractivity) -> u32 {
        // панель поверх опущенной шторки: шторку — выше неё (см. curtain_raise)
        let over_curtain = layer == Layer::Overlay && !matches!(kind, SKind::Curtain | SKind::CurtainBadge) && self.st.curtain.is_some();
        let surface = self.compositor.create_surface(&self.qh);
        let out = self.output_obj(output);
        let ls = self.layer_shell.create_layer_surface(&self.qh, surface, layer, Some(ns), out.as_ref());
        ls.set_anchor(anchor);
        ls.set_size(size.0.max(0) as u32, size.1.max(0) as u32);
        ls.set_margin(margin.0, margin.1, margin.2, margin.3);
        ls.set_exclusive_zone(excl);
        ls.set_keyboard_interactivity(kb);
        // viewport у всех: Dim/Catcher растягивают буфер 1×1, остальные — буфер в физических пикселях
        let viewport = self.viewporter.as_ref().map(|v| v.get_viewport(ls.wl_surface(), &self.qh, ()));
        let id = self.next_id;
        self.next_id += 1;
        let frac = self.frac_mgr.as_ref().map(|m| m.get_fractional_scale(ls.wl_surface(), &self.qh, id));
        ls.commit();
        self.surfs.insert(
            id,
            Surf {
                kind,
                layer: ls,
                output: output.to_string(),
                w: size.0,
                h: size.1,
                configured: false,
                pool: None,
                dirty: true,
                frame_pending: false,
                last_draw: Instant::now(),
                anim: false,
                zones: vec![],
                tips: vec![],
                closing: false,
                born: Instant::now(),
                viewport,
                margin: (margin.3, margin.0),
                applied: (margin.3, margin.0),
                input: None,
                input_set: None,
                release_pool: false,
                fresh: true,
                fx: None,
                blur_set: vec![],
                anchor_side: String::new(),
                scale: 1.0,
                frac,
                drawn: 0,
                tiles: Vec::new(),
            },
        );
        if over_curtain {
            self.curtain_raise();
        }
        id
    }

    pub fn find(&self, k: &SKind) -> Vec<u32> {
        self.surfs.iter().filter(|(_, s)| &s.kind == k && !s.closing).map(|(i, _)| *i).collect()
    }
    pub fn find_on(&self, k: &SKind, out: &str) -> Option<u32> {
        self.surfs.iter().find(|(_, s)| &s.kind == k && s.output == out && !s.closing).map(|(i, _)| *i)
    }
    pub fn dirty(&mut self, k: &SKind) {
        for s in self.surfs.values_mut() {
            if &s.kind == k {
                s.dirty = true;
            }
        }
    }
    pub fn dirty_where(&mut self, f: impl Fn(&SKind) -> bool) {
        for s in self.surfs.values_mut() {
            if f(&s.kind) {
                s.dirty = true;
            }
        }
    }
    /// всё, что рисует состояние (кроме обоев)
    pub fn dirty_all(&mut self) {
        self.dirty_where(|k| *k != SKind::Wall);
        for l in self.lock_surfs.iter_mut() {
            l.dirty = true;
        }
    }
    pub fn destroy(&mut self, id: u32) {
        if let Some(s) = self.surfs.remove(&id) {
            if let Some(fx) = s.fx {
                fx.destroy();
            }
            if let Some(f) = s.frac {
                f.destroy();
            }
            if let Some(v) = s.viewport {
                v.destroy();
            }
            if self.ptr.map(|p| p.0) == Some(id) {
                self.ptr = None;
            }
            if self.kb_surf == Some(id) {
                self.kb_surf = None;
            }
            self.drop_press(id);
        }
    }

    /// поверхность ушла: нажатие на ней больше ни к чему, и перемотка, которую там тянули, не залипнет
    fn drop_press(&mut self, id: u32) {
        if self.press.as_ref().is_some_and(|p| p.sid == id) {
            self.press = None;
            self.st.seek = None;
        }
    }
    /// закрыть с анимацией (или сразу, если анимации выключены)
    pub fn close(&mut self, id: u32) {
        let anim = self.st.set.anim() && self.st.set.anim_close;
        if let Some(s) = self.surfs.get_mut(&id) {
            // у группы закрытие «сразу» (настройки → анимации)
            let instant = self.st.set.reveal_for(crate::render::anim_group(&s.kind), true) == "none";
            if !anim || instant || !s.configured {
                self.destroy(id);
                return;
            }
            if !s.closing {
                s.closing = true;
                s.born = Instant::now();
                s.dirty = true;
                s.layer.set_keyboard_interactivity(KeyboardInteractivity::None);
                // клики сквозь закрывающееся
                let r = Region::new(&self.compositor).ok();
                if let Some(r) = r {
                    s.layer.wl_surface().set_input_region(Some(r.wl_region()));
                }
                s.layer.commit();
            }
        }
        // закрывается посреди перемотки (Esc): бегунок — назад к игре; само нажатие живёт до
        // отпускания (тянуть заголовок окна можно и через пересоздание его поверхности)
        if self.press.as_ref().is_some_and(|p| p.sid == id) {
            self.st.seek = None;
        }
    }
    pub fn close_kind(&mut self, k: &SKind) {
        for id in self.find(k) {
            self.close(id);
        }
    }

    pub fn ensure_output_surfaces(&mut self) {
        let names = self.output_names();
        // мониторы, которых больше нет
        let gone: Vec<u32> = self.surfs.iter().filter(|(_, s)| !names.contains(&s.output)).map(|(i, _)| *i).collect();
        for id in gone {
            self.destroy(id);
        }
        // обои на этом мониторе рисует skwd-paper — свои убрать
        // обои рисует syndr (wall::syndr_draws) или skwd-paper — своя поверхность не нужна
        let syndr_wall = crate::wall::syndr_draws();
        let skwd: Vec<u32> = self.surfs.iter().filter(|(_, s)| s.kind == SKind::Wall && (syndr_wall || self.skwd_draws(&s.output))).map(|(i, _)| *i).collect();
        for id in skwd {
            self.destroy(id);
        }
        for n in names {
            if syndr_wall && self.surfs.values().all(|s| s.kind != SKind::Wall) {
                // the surface would have called sync_wall: the bake for syndr still needs it
                self.sync_wall();
            }
            if !syndr_wall && self.find_on(&SKind::Wall, &n).is_none() && !self.skwd_draws(&n) {
                let id = self.mk(SKind::Wall, &n, Layer::Background, "yarro-wall", Anchor::all(), (0, 0), (0, 0, 0, 0), -1, KeyboardInteractivity::None);
                // мышь сквозь обои: щёлкать на них нечего, а вход и выход курсора перерисовывали
                // бы всю картинку
                if let Some(s) = self.surfs.get_mut(&id) {
                    s.input = Some(vec![]);
                }
                // монитор появился: теперь известен его размер (обои режутся под него)
                self.sync_wall();
                // и шторку на него, если она опущена
                self.curtain_show();
            }
        }
        self.sync_bar_outputs();
        // монитор сменил размер: ширина бара в процентах — от новой
        self.sync_bar();
        self.sync_widgets();
        self.sync_dock();
        self.sync_lock_surfs();
    }

    pub fn toggle_bar(&mut self) {
        self.st.bar_hidden = !self.st.bar_hidden;
        if self.st.bar_hidden {
            for id in self.find(&SKind::Bar) {
                self.destroy(id);
            }
        }
        self.ensure_output_surfaces();
    }

    pub fn close_all(&mut self) {
        self.close_modal();
        self.close_popup();
        self.close_menu();
    }
}
