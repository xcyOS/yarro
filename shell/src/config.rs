// Настройки шелла: ~/.config/yarro/shell.json (до 3.0 — ~/.config/yarrod.json, его переносит
// dirs.rs, а до переноса читается он). Меняются в панели настроек (Mod+S),
// перетаскиванием виджетов и руками — файл перечитывается на лету.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub use yarro_px::paths::{config_dir, data_dir, home, state_dir};

/// every write of the settings file goes through here: the file as it is now is snapshotted first (at most once in ten minutes),
/// so whatever a person does there is a way back (cfgsnap.rs)
/// may this file be written right now? In safe mode the shell runs on the DEFAULT settings, so writing its own settings file would
/// replace everything the person set with the defaults: it is refused (the file is left exactly as it is, as `Settings::load` promises).
pub fn may_write(path: &std::path::Path, settings: &std::path::Path, safe: bool) -> bool {
    !(safe && path == settings)
}

pub fn write_atomic(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    if !may_write(path, &settings_path(), crate::crashlog::safe()) {
        eprintln!("yarro: safe mode: {} is not written (your settings are kept as they are)", path.display());
        return Ok(());
    }
    if path == settings_path() {
        crate::cfgsnap::before_write();
    }
    yarro_px::paths::write_atomic(path, text)
}

pub fn settings_path() -> PathBuf {
    yarro_px::paths::shell_settings()
}

/// анимация одной группы панелей (настройки → анимации): узор появления и закрытия ("" — общий
/// `reveal`, "none" — сразу), множитель длительности, движение (всплытие, въезд карточек)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Anim {
    pub open: String,
    pub close: String,
    pub speed: f32,
    pub motion: bool,
}

impl Default for Anim {
    fn default() -> Self {
        Anim { open: String::new(), close: String::new(), speed: 1.0, motion: true }
    }
}

/// группы анимаций: id (ключ в `anims`), имя, что в неё входит, длительность открытия в мс при ×1
pub const ANIM_GROUPS: [(&str, &str, &str, f32); 6] = [
    ("windows", "окна", "запуск, настройки, питание, обои", 190.0),
    ("popups", "всплывашки бара", "звук, сеть, музыка, календарь", 160.0),
    ("menus", "меню", "трей, док, окна, виджеты", 120.0),
    ("notifs", "уведомления", "карточки и громкость (OSD)", 140.0),
    ("widgets", "виджеты", "на столе и их панель", 240.0),
    ("dock", "док", "появление и скрытие", 170.0),
];
/// узоры проявления: id и имя ("" — как везде)
pub const REVEALS: [&str; 7] = ["dither", "scan", "noise", "wipe", "blocks", "fade", "none"];
/// шаги длительности группы
pub const ANIM_SPEEDS: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

fn is_zero(v: &i32) -> bool {
    *v == 0
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Widget {
    pub id: u32,
    /// clock | graph | net | media | cal | note
    pub kind: String,
    pub on: bool,
    pub x: i32,
    pub y: i32,
    /// graph: cpu | ram | temp | gpu | swap
    pub source: String,
    /// bars | line | blocks | wave | dots
    pub style: String,
    /// scroll | rise | flicker | none
    pub anim: String,
    /// s | m | l
    pub size: String,
    /// accent | bright | ok | warn | text
    pub color: String,
    /// подложка-панель или прямо по обоям
    pub frame: bool,
    pub label: bool,
    /// часы: секунды, дата; заметка: текст
    pub seconds: bool,
    pub date: bool,
    pub text: String,
    /// id раскладки (layouts.rs), из которой виджет пришёл; пусто — поставлен вручную. Новая раскладка заменяет виджеты прежней
    pub layout: String,
    /// стиль подложки этого виджета (widgetpanel::STYLES); пусто — общий
    pub panel: String,
    /// дизайн этого вида виджета (widgetkind::Kind::designs): своя вёрстка, а не только подложка; пусто — классический, как был
    #[serde(skip_serializing_if = "String::is_empty")]
    pub design: String,
    /// свой размер карточки в px (тянется за уголок в режиме расстановки); 0 — размер из набора s / m / l
    /// формат часов этого виджета: пусто — как в системе, «12» или «24»
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hours: String,
    /// свой шрифт виджета (семейство); пусто — как у шелла
    #[serde(skip_serializing_if = "String::is_empty")]
    pub font: String,
    /// цвет текста виджета (#rrggbb); пусто — по теме
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ink: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub cw: i32,
    #[serde(skip_serializing_if = "is_zero")]
    pub ch: i32,
    /// положение в долях монитора (0..1; -1 — ещё не посчитано): при смене разрешения или масштаба виджет остаётся на «том же месте» экрана
    pub fx: f32,
    pub fy: f32,
}

impl Default for Widget {
    fn default() -> Self {
        Widget {
            id: 0,
            kind: "clock".into(),
            on: true,
            x: -1,
            y: -1,
            source: "cpu".into(),
            style: "bars".into(),
            anim: "scroll".into(),
            size: "m".into(),
            color: "accent".into(),
            frame: true,
            label: true,
            seconds: false,
            date: true,
            text: String::new(),
            layout: String::new(),
            panel: String::new(),
            design: String::new(),
            hours: String::new(),
            font: String::new(),
            ink: String::new(),
            cw: 0,
            ch: 0,
            fx: -1.0,
            fy: -1.0,
        }
    }
}

impl Widget {
    pub fn new(id: u32, kind: &str) -> Widget {
        let mut w = Widget { id, kind: kind.into(), ..Default::default() };
        crate::widgetkind::apply_defaults(&mut w);
        w
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// язык интерфейса: "" — по языку системы, иначе код из yarro_px::i18n::LANGS ("ru", "en", "pt-BR", "de"…)
    pub lang: String,
    // цвет: пресет или свой акцент (#rrggbb, пусто — пресет)
    pub palette: String,
    pub accent: String,
    pub tint: f32,
    /// светлая тема (бумага вместо графита) для шелла и всего, что красит recolor
    pub light: bool,
    /// общий вид всех модулей (style.json): yarro — пиксельный, plain — нейтральный
    pub preset: String,
    /// notch | round | square; пусто — как у пресета
    pub corners: String,
    /// радиус скругления; -1 — как у пресета
    pub radius: i32,
    /// hard | soft | none; пусто — как у пресета
    pub shadow: String,
    /// свои цвета поверх выведенных из акцента (ключи — как в palette.json)
    pub colors: std::collections::BTreeMap<String, String>,

    // вид
    pub glass: f32,
    /// яркость панелей: 0 — графит почти чёрный, 1 — заметно светлее
    pub lift: f32,
    /// плотность карточек, графиков и полей внутри панелей
    pub inner: f32,
    /// затемнение стола под меню и настройками
    pub dim: f32,
    pub blur_shell: bool,
    pub blur_term: bool,
    /// сила размытия niri, 1–8: проходы и смещение (blur_params); 3 — как было до настройки
    pub blur_strength: i32,
    /// xray (по умолчанию у niri): размывается только обои, окна за панелью видны резко; выкл —
    /// размывается всё под панелью, и вид не зависит от того, есть ли за ней окно. Дороже для видеокарты
    pub blur_xray: bool,
    /// значки шелла: "" — по стилю (пиксельные у yarro, обычные у нейтрального), pixel, normal —
    /// векторные со сглаживанием (px::vicon; значка нет в таблице — рисуется пиксельный)
    pub icon_style: String,
    /// kitty запускает fish, если он стоит: подсказки по истории и подсветка из коробки (kitty.conf:
    /// только терминал, оболочка входа не меняется). Выкл — kitty берёт обычную оболочку
    pub terminal_fish: bool,
    pub animations: bool,
    /// множитель длительности анимаций: 0.5 — быстрее, 2 — медленнее
    pub anim_speed: f32,
    /// узор проявления: dither | scan | noise | wipe | blocks (yarro-px gfx::Reveal)
    pub reveal: String,
    /// крупность клеток проявления, 1–4
    pub reveal_grain: i32,
    /// закрывать панели с анимацией (иначе — сразу)
    pub anim_close: bool,
    /// свои анимации групп панелей (ANIM_GROUPS); нет ключа — как везде
    pub anims: std::collections::BTreeMap<String, Anim>,
    /// строки развёртки поверх панелей шелла
    pub scanlines: bool,
    /// лёгкий режим для слабых и виртуальных машин (lite.rs): без размытия, без анимаций шелла
    /// и niri, неактивные окна непрозрачные; свои настройки эффектов при этом не меняются
    pub lite: bool,
    /// части yarro в конфиге niri (niricfg.rs): вид niri от yarro, клавиши, правила окон, цвета и
    /// курсор, экраны. Выключенная часть просто не включается в yarro.kdl: тогда решает твой config.kdl
    pub niri_look: bool,
    pub niri_keys: bool,
    pub niri_rules: bool,
    pub niri_colors: bool,
    pub niri_screens: bool,
    /// мышь: скорость указателя -1..1 (0 — как задано системой) и плавное ускорение (выкл — ровно, как рука; так было всегда)
    pub mouse_speed: f32,
    pub mouse_accel: bool,
    /// тачпад: скорость, ускорение (вкл — как у libinput по умолчанию), касание вместо щелчка, прокрутка «как на телефоне»
    pub touchpad_speed: f32,
    pub touchpad_accel: bool,
    pub touchpad_tap: bool,
    pub touchpad_natural: bool,
    /// режим «стол»: все окна плавают, у каждого заголовок как в DE
    pub stacking: bool,
    pub titlebars: bool,
    pub icon_theme: String,
    /// значки программ пиксельными: чистая сетка 16–30 клеток (yarro-px pixelate)
    pub icon_pixel: bool,
    /// пиксельные значки — в 4 тонах палитры, а не в своих цветах
    pub icon_tint: bool,
    /// свои обои (путь); пусто — пиксельные обои из палитры
    pub wallpaper: String,
    /// папка выбора обоев (walls.rs); пусто — ~/Pictures/Wallpapers, папка текущих обоев или ~/Pictures
    pub wall_dir: String,
    /// избранные обои (пути): сердечко на карточке колоды и метка на ленте цветов
    #[serde(default)]
    pub wall_favs: Vec<String>,
    /// порядок колоды обоев: name — по имени, new — новые первыми
    #[serde(default)]
    pub wall_sort: String,
    /// пикселизация своих обоев: 1 — как есть, дальше клетки крупнее (wall::cell)
    pub wall_pixel: i32,
    pub wall_kanji: bool,
    /// под syndr: его сетка точек поверх обоев (точки едут вместе с холстом)
    pub wall_dots: bool,
    /// "fill" — заполнить экран (лишнее обрезать), "fit" — вписать целиком, поля цвета фона
    pub wall_fit: String,
    /// окраска своих обоев: "" — как есть, "tint" — оттенок акцента, "palette" — тона палитры с дизерингом
    pub wall_tone: String,
    /// затемнение обоев к фону темы: 0 — нет, 0.8 — почти фон
    pub wall_dim: f32,
    /// акцент (а с ним вся палитра) берётся из своих обоев
    pub wall_accent: bool,
    /// схема палитры из обоев (wall.rs SCHEMES)
    pub wall_scheme: String,
    /// свои шаблоны, которые выключены (имена файлов в ~/.config/yarro/templates)
    pub templates_off: Vec<String>,
    /// GTK 4 / libadwaita тоже в цветах палитры (при включённом gtk в themeApps)
    pub theme_gtk4: bool,
    /// обои выбирает skwd-wall (skwd.rs): рисует skwd-paper — свои прячутся, нет — картинку рисует шелл
    pub wall_skwd: bool,
    /// акцент и светлая / тёмная тема — из палитры skwd-wall
    pub wall_skwd_colors: bool,

    // бар: модули по сторонам и их порядок
    pub bar_left: Vec<String>,
    pub bar_center: Vec<String>,
    pub bar_right: Vec<String>,
    /// gauge | graph | number
    pub cpu_style: String,
    /// модуль temp: "full" — как цп и память (подпись, шкала или график), "compact" — столбик и число
    pub temp_style: String,
    /// трей: "icons" — значки в баре, "arrow" — одна стрелка, значки во всплывашке
    pub tray_mode: String,
    /// значки трея клетками в тонах палитры, как пиксельные значки дока и лаунчера (#19)
    pub tray_pixel: bool,
    /// модуль bat прячется от сети без зарядки: полная или держит порог заряда (#21)
    pub bat_hide_full: bool,
    /// модуль privacy (privacy.rs): что из трёх он показывает
    pub privacy_mic: bool,
    pub privacy_cam: bool,
    pub privacy_screen: bool,
    /// чужие программы, которые recolor красит по палитре (THEME_APPS; настройки → цвет → программы,
    /// установщик); выключенную yarro не трогает. До 2.7 — appThemes: foot, cava, starship сверх остальных
    pub theme_apps: Vec<String>,
    pub clock_seconds: bool,
    pub clock_date: bool,
    /// часы в 12-часовом формате с AM/PM (бар, панель управления, календарь, виджет, экран блокировки)
    pub clock12: bool,
    /// короткая дата в баре: dm «пн 17.11» | md «Mon 11/17» | iso «2026-11-17»
    pub date_style: String,
    /// характер: off — молчит, quiet — о системных событиях, playful — ещё пустые панели
    pub personality: String,
    /// кофе включается само, пока окно на весь экран
    pub caffeine_auto: bool,
    /// «остров»: уведомления и OSD пилюлей вверху по центру, под баром; false — карточки, как раньше
    pub island: bool,
    /// профиль питания на батарее и от сети: пусто — не трогать; power-saver, balanced, performance
    pub profile_battery: String,
    pub profile_ac: String,
    /// animations stand still while the power profile is power-saver (animated widgets, transitions): the battery lasts longer
    pub saver_calm: bool,
    /// с какого дня начинается неделя в календаре: mon | sun | sat
    pub week_start: String,
    /// выходные в календаре: satsun — суббота и воскресенье, frisat — пятница и суббота (Египет, Ближний Восток)
    pub weekend: String,
    /// дата по хиджре в календаре (табличный календарь, справочно)
    pub hijri: bool,
    /// номера недель слева в календаре (ISO 8601, по четвергу строки)
    pub week_numbers: bool,
    /// арабско-индийские цифры (٠١٢٣) вместо 0123 во всём тексте
    pub arabic_digits: bool,
    pub task_width: i32,
    /// разделитель-модуль "sep": dots | line | blocks | gap
    pub bar_sep: String,
    /// ширина места под разделитель, px
    pub bar_sep_w: i32,
    /// border | accent | dim
    pub bar_sep_color: String,
    /// промежуток между модулями, px
    pub bar_gap: i32,
    /// от левого и правого края бара до крайних модулей, px
    pub bar_pad_l: i32,
    pub bar_pad_r: i32,
    /// от модулей по бокам до списка окон (и модулей середины), px
    pub bar_mid: i32,
    /// между кнопками окон, px
    pub bar_task_gap: i32,
    /// версия раскладки бара: 0 — разделители ещё ставились сами по группам (переносим)
    #[serde(default)]
    pub bar_v: u32,
    /// бар отдельной плашкой: отступ от краёв экрана, рамка со всех сторон, тень
    pub bar_float: bool,
    /// раздельный бар: три отдельные плашки (левая группа, середина, правая) с просветами между ними; остров — середина
    pub bar_split: bool,
    /// раздельный бар «таблетками»: каждая группа между разделителями — своя плашка (идея bnsplits, BN1)
    pub bar_pills: bool,
    /// стиль плашки плавающего и раздельного бара (widgetpanel::STYLES); пусто — классический вид темы
    pub bar_panel: String,
    /// шрифт бара (семейство; пусто — как у шелла), цвет текста и акцента бара (#rrggbb; пусто — по теме), прозрачность плашки (0 — по стилю)
    /// свободная расстановка: модули бара можно перетаскивать куда угодно; сдвиги (px) от обычного места по модулям. Выключена — бар как задумано
    /// форма бара: пусто — обычная (полоса, плавающая, раздельная); «hug» — полоса с вогнутыми «ушами» в нижних углах; «notch» — плашка у середины
    /// верхнего края с «ушами» по бокам. Только у бара сверху
    pub bar_shape: String,
    /// выемка: по содержимому (вкл) или шириной bar_width_pc (тогда в плашке остаётся место для острова)
    pub bar_notch_fit: bool,
    /// выемка живая (динамический остров): вместо часов музыка, событие или время; открывается карточкой с вкладками. Выкл — только плашка
    pub bar_notch_dynamic: bool,
    /// выемка внутри бара: у середины любого верхнего бара (полоса, плавающий, раздельный, таблетки, hug) вместо группы «по центру» — остров со своими
    /// модулями, раскрывающийся карточкой
    pub bar_notch: bool,
    /// прозрачность выемки: 0 — как у бара, иначе 0,2..1
    pub bar_notch_alpha: f32,
    /// размытие под выемкой (если композитор его даёт)
    pub bar_notch_blur: bool,
    pub bar_notch_border: bool,
    pub bar_notch_shadow: bool,
    /// заливка: "" — как у бара, "dark" — тёмная, "accent" — цвет акцента
    pub bar_notch_color: String,
    /// стиль плашки выемки ("" — как у бара), цвет текста и акцента в ней ("" — как у бара)
    pub bar_notch_panel: String,
    pub bar_notch_ink: String,
    pub bar_notch_accent: String,
    /// скорость анимации: "off", "fast", "normal", "slow"
    pub bar_notch_speed: String,
    /// скругление нижних углов, px
    pub bar_notch_radius: i32,
    /// свои модули выемки (четвёртая строка в редакторе бара): живая часть «notchdyn», индикаторы и всё, что захочешь
    pub bar_notch_mods: Vec<String>,
    /// что показывает живая часть: "auto" — музыку, пока играет, иначе часы; "clock" — только часы; "music" — только музыку
    pub bar_notch_show: String,
    /// плашка закрытой выемки в баре: "auto" — как у бара (в раздельном есть, в сплошном нет), "always" — всегда, "never" — никогда
    pub bar_notch_plate: String,
    /// наименьшая ширина закрытой выемки в баре, px (0 — по содержимому) и поля внутри неё
    pub bar_notch_width: i32,
    pub bar_notch_pad: i32,
    /// как открывается: «hover» — при наведении, «click» — по щелчку
    pub bar_notch_open: String,
    pub bar_free: bool,
    pub bar_dx: std::collections::BTreeMap<String, i32>,
    pub bar_dy: std::collections::BTreeMap<String, i32>,
    pub bar_font: String,
    pub bar_ink: String,
    pub bar_accent: String,
    pub bar_alpha: f32,
    /// всплывающие панели (сеть, звук, календарь…) и док — как у бара: стиль, прозрачность, цвета и шрифт
    pub popup_follow_bar: bool,
    /// их своя прозрачность: 0 — как у бара (не ниже 60 %), иначе 0,2..1
    pub popup_alpha: f32,
    /// радиус скругления плашек бара, px (-1 — как задумано стилем или темой)
    pub bar_radius: i32,
    /// толщина рамки плашек бара, px (-1 — как задумано)
    pub bar_border: i32,
    /// просвет между плашками раздельного бара, px
    pub bar_split_gap: i32,
    /// подсветка клавиатуры: keep — не трогать, idle — гаснет при простое, idle_battery — при простое на батарее (по умолчанию)
    pub kbd_light: String,
    /// через сколько секунд простоя гаснет подсветка
    pub kbd_idle_secs: u32,
    /// ширина бара в процентах ширины монитора (100 — во всю ширину; меньше — по центру)
    pub bar_width_pc: i32,
    /// отступ плавающего бара от краёв экрана, px
    pub bar_margin: i32,
    /// экраны с баром (имена niri: DP-2, eDP-1); пусто — все. Нет ни одного из них — тоже все (#8)
    pub bar_outputs: Vec<String>,
    /// модули середины: "center" — по центру бара, "after-left" — сразу за левыми
    pub bar_center_align: String,
    /// край экрана с баром: "top" или "bottom"
    pub bar_pos: String,

    // экран входа (xcy-login: login.rs выкладывает их в look.json)
    /// "list" — пользователи списком, "name" — имя вводят сами (список не показывается)
    pub greet_users: String,
    /// обои экрана входа: "desktop" — как на столе, "pixel" — пиксельные из палитры, "plain" — цвет темы
    pub greet_wall: String,
    /// своя картинка экрана входа (greetWall = "image"): путь; пусто или файла нет — как на столе
    pub greet_wall_file: String,
    /// плотность вуали над обоями экрана входа (0.2–0.9)
    pub greet_dim: f32,
    pub greet_clock: bool,
    /// формат часов на экране входа: "" — как на столе (clock12), "12" или "24"
    pub greet_hour: String,
    /// ночной свет и на экране входе, если он включён на столе
    pub greet_night: bool,
    pub greet_host: bool,
    /// кнопки сна, перезагрузки и выключения (там, где их пускает logind)
    pub greet_power: bool,
    /// погасить мониторы экрана входа через столько минут простоя (0 — никогда)
    pub greet_off: u32,
    pub greet_numlock: bool,

    // система
    pub lock_after: u32,
    /// запирать экран перед любым сном: крышка, systemctl suspend, таймер системы (sleep.rs)
    pub lock_sleep: bool,
    /// OSD при смене яркости подсветки (ноутбук; bright.rs)
    pub osd_bright: bool,
    /// плитки панели управления (control.rs TILES), по порядку
    pub control_tiles: Vec<String>,
    pub screen_off_after: u32,
    pub dnd: bool,
    pub notif_timeout: u32,
    /// где карточки уведомлений: top-right | top-left | top | bottom-right | bottom-left | bottom
    pub notif_pos: String,
    /// где OSD громкости и яркости: bottom | top | center
    pub osd_pos: String,
    /// отступ карточек уведомлений от края экрана (от бара, если он у того края), px (#8)
    pub notif_offset: i32,
    /// отступ OSD от края экрана (сверху — от низа бара), px; по центру не нужен (#8)
    pub osd_offset: i32,

    /// шторка для трансляций (curtain.rs): "blur", "pixels", "wall"; клетка пикселей в px
    pub curtain_style: String,
    pub curtain_cell: i32,

    // плавающие окна
    pub float_media: bool,
    pub float_pip: bool,
    /// свои app-id через запятую
    pub float_apps: String,
    /// программы, чьи уведомления не всплывают, а сразу идут в историю (через запятую, без учёта регистра)
    pub notif_muted: String,
    /// программы, которых не видят зрители трансляций (app-id через запятую): чёрные в показе экрана
    pub cast_hide: String,
    pub float_w: f32,
    pub float_h: f32,
    /// отступы окон (niri gaps/struts, пишутся в rules.kdl): между окнами и от краёв экрана
    /// (сверху — от бара), px
    pub win_gap: i32,
    pub win_left: i32,
    pub win_right: i32,
    pub win_top: i32,
    pub win_bottom: i32,
    /// скругление углов окон, px (0 — прямые); игры и окна на весь экран — всегда прямые
    pub win_radius: i32,
    /// рамка окна, px (0 — без рамки)
    pub win_border: i32,

    // док
    pub dock: bool,
    /// bottom | top | left | right
    pub dock_side: String,
    /// never | smart | always
    pub dock_hide: String,
    pub dock_size: i32,
    /// the gap between the dock and the screen edge, px
    pub dock_margin: i32,
    /// анимация значков при наведении: grow | wave | lift | none
    pub dock_anim: String,
    /// прыжок значка при запуске
    pub dock_bounce: bool,
    pub dock_labels: bool,
    /// числа и полосы прогресса на значках (от самих программ по шине и из уведомлений)
    pub dock_badges: bool,
    /// на сколько пикселей растёт значок под курсором (0 — не растёт)
    pub dock_zoom: i32,
    pub dock_running: bool,
    pub dock_launcher: bool,
    pub dock_trash: bool,
    pub dock_pins: Vec<String>,

    // курсор: yarro (пиксельный в палитре) | system
    pub cursor: String,
    pub cursor_size: i32,
    /// UI-шрифт программ (GTK, Qt, kitty, браузер), px по сетке Tiny5: 0 — по экрану, 16 | 24 | 32
    pub font_size: i32,
    /// доступность: высокая контрастность (текст ≥ 7:1, рамки заметны, подложки непрозрачные) и «меньше движения» (без анимаций)
    pub high_contrast: bool,
    pub reduce_motion: bool,
    // шрифты (вкладка «шрифты»): семейства fontconfig, "" — по умолчанию
    /// шелл: "" — Tiny5 (пиксельный)
    pub font_shell: String,
    /// xcy-files и xcy-view: "" — как у шелла
    pub font_files: String,
    pub font_view: String,
    /// программы (GTK, Qt): "" — Tiny5, "sans" — системный, иначе семейство
    pub font_ui: String,
    /// терминал: "" — Monocraft / Terminess, иначе семейство
    pub font_mono: String,
    /// кегль для не пиксельных шрифтов программ, pt: 0 — 11
    pub font_pt: i32,
    /// браузеры Firefox-семейства: меню ПКМ, списки и подсказки в палитре
    pub browser_menus: bool,
    /// и пиксельный шрифт в интерфейсе браузера (не на страницах)
    pub browser_font: bool,

    // виджеты рабочего стола
    pub widgets: Vec<Widget>,
    /// виджеты без подложки — в тон обоям под ними: на светлом месте тёмный текст, на тёмном
    /// светлый, и жёсткая тень у букв (widgets.rs)
    pub widget_contrast: bool,
    /// вид подложек виджетов: plain — как есть, reef — рифовый (линия воды сверху, пузырьки в углу), под обои по умолчанию
    pub widget_look: String,
    /// стиль подложек виджетов (widgetpanel::STYLES): glass, frost, solid, pixel, outline, glow
    pub widget_panel: String,
    /// непрозрачность подложки 0.2…1.0; 0 — как задумано стилем
    pub widget_alpha: f32,
    /// радиус скругления подложек виджетов, px (-1 — как задумано стилем; 0 — прямые углы)
    pub widget_radius: i32,
    /// толщина рамки подложек виджетов, px (-1 — как задумано стилем; 0 — без рамки)
    pub widget_border: i32,
    /// сила тени подложек виджетов, % от задуманной стилем (-1 — как задумано; 0 — без тени)
    pub widget_shadow: i32,

    /// клавиши: id из keys::BINDS → сочетание ("" — выключено); чего нет — по умолчанию
    pub binds: std::collections::BTreeMap<String, String>,
    /// свои команды на сочетания (spawn-sh)
    pub custom_binds: Vec<crate::keys::Custom>,
    /// fastfetch с железом (процессор, видеокарта, память, диск, экран); иначе — короткий
    pub fetch_full: bool,
    /// логотип fastfetch: auto (картинка, если стоит kitty) | image | blocks
    pub fetch_logo: String,
    /// раскладки xkb через запятую («us,ru»); пусто — по языкам системы (keys::auto_layout)
    pub kb_layout: String,
    /// переключение раскладок: опция xkb (grp:alt_shift_toggle) или пусто — без сочетания
    pub kb_switch: String,

    // игры (games.rs): правила игровых окон и игровой режим
    pub game_fullscreen: bool,
    pub game_vrr: bool,
    /// разрывы ради задержки: только на neri-niri
    pub game_tearing: bool,
    /// games open on a workspace of their own, named "games" (so the desk you work on is not taken over)
    pub game_workspace: bool,
    pub game_cache: bool,
    pub game_dnd: bool,
    pub game_profile: bool,
    /// PROTON_USE_NTSYNC=1, если в ядре есть /dev/ntsync
    pub game_ntsync: bool,
    /// регистрировать игру в фокусе у gamemoded
    pub game_gamemode: bool,
    /// дискретная видеокарта выключена прошивкой намеренно (экономия батареи): не напоминать об этом как о проблеме
    pub game_gpu_eco_ok: bool,
    /// the shell is started by systemd as a user service (`yarro session enable`) instead of niri's loop
    pub session_units: bool,
    /// открыть при входе программы, что были открыты (session.rs)
    pub session_restore: bool,
    /// ночной свет (wlsunset): температура, координаты «lat, lon» или часы вкл/выкл
    pub night: bool,
    /// ночной свет без расписания: тёплые цвета весь день, пока он включён
    pub night_always: bool,
    pub night_temp: i32,
    /// через сколько минут кофе выключается само после клика (0 — не выключается)
    pub caffeine_minutes: i32,
    pub night_geo: String,
    /// погода (#6): город или «широта, долгота» для Open-Meteo; пусто — погоды нет
    pub weather_city: String,
    /// "c" — °C и км/ч, "f" — °F и mph
    pub weather_units: String,
    /// не беспокоить по расписанию: с какого часа и до какого (через полночь тоже), поверх ручного переключателя
    pub dnd_schedule: bool,
    pub dnd_from: i32,
    pub dnd_to: i32,
    pub night_on_h: i32,
    pub night_off_h: i32,
    /// свои app-id игр: через запятую, `name*` — по началу
    pub game_apps: String,

    // службы (agents.rs): что из D-Bus делает сам шелл; выключенное отдаётся другим программам
    /// сервер уведомлений org.freedesktop.Notifications
    pub agent_notif: bool,
    /// трей (StatusNotifierWatcher)
    pub agent_tray: bool,
    /// карточек на экране сразу и сколько хранит история
    pub notif_max: u32,
    pub notif_history: u32,
    /// картинки в уведомлениях (значки, превью от программ)
    pub notif_images: bool,
    /// уведомления видны в записи и трансляциях (иначе их не видят зрители)
    pub notif_cast: bool,
    /// обложки музыки по ссылкам из сети (иначе — только локальные файлы)
    pub media_art_net: bool,
    /// тексты песен с lrclib.net (иначе — только от плеера и файлы .lrc рядом с треком)
    pub lyrics_net: bool,
    /// когда bluetooth включается, переподключать сопряжённые доверенные устройства (наушники, мыши…; #36)
    pub bt_reconnect: bool,
    /// эквалайзер всплывашки музыки и модуля `media`: стиль виджета (bars, line…) или "off" (#13)
    pub media_viz: String,
    /// что показывает всплывашка музыки: cover | lyrics | both | minimal (#13)
    pub media_view: String,
    /// свои имена звуковых устройств: имя PipeWire (`pactl list sinks`) → как показывать
    pub audio_names: std::collections::BTreeMap<String, String>,
    /// портал: диалог файлов xcy-files (иначе GTK)
    pub portal_files: bool,

    // обновления (update.rs)
    /// проверять сама раз в updateEvery часов (0 — только по кнопке)
    pub update_check: bool,
    pub update_every: u32,
    /// "release" — выпуски (теги vX.Y.Z), "main" — каждый коммит ветки
    pub update_channel: String,
    /// подписи выпусков: "auto" — проверять, если в установленной версии есть ключи,
    /// "require" — неподписанное не ставить, "off" — не проверять
    pub update_verify: String,
    /// свой адрес репозитория ("" — откуда ставили; публичный и приватный — один и тот же)
    pub update_repo: String,
}

/// группа модуля — только для переноса старых настроек (migrate_seps)
/// какие ключи настроек принадлежат странице настроек: их сбрасывает «сбросить страницу». Нет в списке —
/// у страницы нет кнопки (клавиши, обновления, Bluetooth, скриншоты: их состояние лежит не только здесь).
/// Ключ с «*» в конце — все ключи с таким началом
pub fn page_keys(tab: &str) -> &'static [&'static str] {
    match tab {
        "color" => &["palette", "accent", "tint", "light", "glass", "lift", "inner", "dim", "wallAccent", "wallScheme", "wallSkwd", "wallSkwdColors", "themeGtk4", "themeApps", "templatesOff"],
        "look" => &["preset", "corners", "radius", "shadow", "blurShell", "blurTerm", "blurStrength", "blurXray", "lite", "scanlines", "iconPixel", "iconTint", "iconStyle", "iconTheme", "cursor", "cursorSize"],
        "fonts" => &["fontShell", "fontFiles", "fontView", "fontUi", "fontPt", "fontSize", "fontMono", "browserMenus", "browserFont", "terminalFish", "fetchFull"],
        "access" => &["highContrast", "reduceMotion"],
        "power" => &["lockAfter", "screenOffAfter", "lockSleep", "profileBattery", "profileAc", "kbdLight", "kbdIdleSecs"],
        "anim" => &["animations", "animSpeed", "animClose", "reveal", "revealGrain", "anims"],
        "wall" => &["wallDir", "wallFit", "wallPixel", "wallTone", "wallDim", "wallKanji", "wallDots"],
        "bar" => &["bar*", "taskWidth", "cpuStyle", "tempStyle", "trayMode", "trayPixel", "batHideFull", "privacyMic", "privacyCam", "privacyScreen", "mediaViz", "mediaView", "controlTiles"],
        "widgets" => &["widgets", "widgetContrast", "widgetLook", "widgetPanel", "widgetAlpha", "widgetRadius", "widgetBorder", "widgetShadow"],
        "dock" => &["dock*"],
        "windows" => &["stacking", "titlebars", "floatMedia", "floatPip", "floatApps", "floatW", "floatH", "winGap", "winLeft", "winRight", "winTop", "winBottom", "winRadius", "winBorder", "castHide"],
        "notif" => &["dnd", "dndSchedule", "dndFrom", "dndTo", "notifTimeout", "notifMax", "notifHistory", "notifPos", "osdPos", "osdBright", "notifOffset", "osdOffset", "notifImages", "island", "notifMuted"],
        "comfort" => &["night", "nightTemp", "nightGeo", "nightOnH", "nightOffH", "nightAlways", "caffeineMinutes", "caffeineAuto", "personality", "dnd"],
        "region" => &["lang", "clock12", "clockSeconds", "clockDate", "dateStyle", "weekStart", "weekend", "hijri", "arabicDigits", "weekNumbers"],
        "system" => &["sessionRestore"],
        "games" => &["game*"],
        "login" => &["greet*"],
        _ => &[],
    }
}

impl Settings {
    /// вернуть ключи страницы к значениям по умолчанию; сколько ключей изменилось
    /// настройка по ключу из Act (snake_case) → имя в shell.json (camelCase), если такая есть
    pub fn json_key(&self, key: &str) -> Option<String> {
        let mut out = String::new();
        let mut up = false;
        for c in key.chars() {
            if c == '_' {
                up = true;
            } else if up {
                out.extend(c.to_uppercase());
                up = false;
            } else {
                out.push(c);
            }
        }
        defaults_json().contains_key(&out).then_some(out)
    }

    /// все настройки, что отличаются от заводских: одним проходом (окно настроек зовёт это раз за кадр, а не на каждую строку)
    pub fn modified_set(&self) -> std::collections::HashSet<String> {
        let d = defaults_json();
        match serde_json::to_value(self) {
            Ok(serde_json::Value::Object(cur)) => cur.into_iter().filter(|(k, v)| d.get(k) != Some(v)).map(|(k, _)| k).collect(),
            _ => Default::default(),
        }
    }

    /// эта настройка отличается от заводской
    pub fn modified(&self, key: &str) -> bool {
        self.json_key(key).is_some_and(|k| self.modified_set().contains(&k))
    }

    /// вернуть одну настройку к заводской (правый щелчок по строке); false — такой нет или она и так заводская
    pub fn reset_key(&mut self, key: &str) -> bool {
        if !self.modified(key) {
            return false;
        }
        let Some(k) = self.json_key(key) else { return false };
        let defaults = serde_json::to_value(Settings::default()).unwrap_or_default();
        let mut cur = serde_json::to_value(&*self).unwrap_or_default();
        if let (Some(c), Some(d)) = (cur.as_object_mut(), defaults.get(&k)) {
            c.insert(k, d.clone());
        }
        match serde_json::from_value::<Settings>(cur) {
            Ok(s) => {
                *self = s;
                true
            }
            Err(_) => false,
        }
    }

    /// что отличается от заводского: (ключ в файле, значение коротко), по алфавиту
    pub fn changed_pairs(&self) -> Vec<(String, String)> {
        let cur = serde_json::to_value(self).unwrap_or_default();
        let mut v: Vec<(String, String)> = self
            .modified_set()
            .into_iter()
            .map(|k| {
                let val = cur.get(&k).map(|x| x.to_string()).unwrap_or_default();
                let short: String = if val.chars().count() > 48 { val.chars().take(47).collect::<String>() + "…" } else { val };
                (k, short)
            })
            .collect();
        v.sort();
        v
    }

    /// вернуть заводское значение ключа файла настроек (страница «изменённое»); false — такого ключа нет или он и так заводской
    pub fn reset_json_key(&mut self, k: &str) -> bool {
        let Some(d) = defaults_json().get(k) else { return false };
        let mut cur = serde_json::to_value(&*self).unwrap_or_default();
        let Some(c) = cur.as_object_mut() else { return false };
        if c.get(k) == Some(d) {
            return false;
        }
        c.insert(k.to_string(), d.clone());
        match serde_json::from_value::<Settings>(cur) {
            Ok(s) => {
                *self = s;
                true
            }
            Err(_) => false,
        }
    }

    pub fn reset_page(&mut self, tab: &str) -> usize {
        let defaults = serde_json::to_value(Settings::default()).unwrap_or_default();
        let mut cur = serde_json::to_value(&*self).unwrap_or_default();
        let (Some(d), Some(c)) = (defaults.as_object(), cur.as_object_mut()) else { return 0 };
        let mut n = 0;
        for k in d.keys() {
            let hit = page_keys(tab).iter().any(|p| p.strip_suffix('*').map_or(*p == k, |pre| k.starts_with(pre)));
            if hit && c.get(k) != d.get(k) {
                c.insert(k.clone(), d[k].clone());
                n += 1;
            }
        }
        if let Ok(s) = serde_json::from_value::<Settings>(cur) {
            *self = s;
        }
        n
    }
}

/// час попадает в окно [from, to): окно через полночь (22 → 7) тоже; from == to — окно пусто (расписание ничего не включает)
pub fn dnd_window(hour: u32, from: u32, to: u32) -> bool {
    if from == to {
        false
    } else if from < to {
        hour >= from && hour < to
    } else {
        hour >= from || hour < to
    }
}

/// заводские значения всех настроек одним объектом, посчитанные один раз на процесс
fn defaults_json() -> &'static serde_json::Map<String, serde_json::Value> {
    static D: std::sync::OnceLock<serde_json::Map<String, serde_json::Value>> = std::sync::OnceLock::new();
    D.get_or_init(|| match serde_json::to_value(Settings::default()) {
        Ok(serde_json::Value::Object(m)) => m,
        _ => Default::default(),
    })
}

/// проходы и смещение размытия niri по силе 1–8: слабее — мягкая дымка, сильнее — матовое стекло
/// (больше проходов — дороже для видеокарты, так что верх шкалы нужен не всем); 3 = прежние 3 и 3
pub fn blur_params(strength: i32) -> (i32, i32) {
    const T: [(i32, i32); 8] = [(1, 2), (2, 2), (3, 3), (3, 5), (4, 6), (4, 8), (5, 10), (5, 12)];
    T[(strength.clamp(1, 8) - 1) as usize]
}



/// виды всплывашки музыки (#13): обложка с эквалайзером, обложка и текст, текст, коротко
/// чужие программы в цветах палитры (themeApps): id, имя, что пишется. Шелл, экран входа, рамки niri и
/// свои шаблоны — всегда; курсор — отдельный ключ cursor
pub const THEME_APPS: &[(&str, &str, &str)] = &[
    ("gtk", "GTK", "тема, шрифт, тёмная или светлая"),
    ("qt", "Qt и KDE", "qt6ct, kdeglobals"),
    ("kitty", "kitty", "строка include в kitty.conf"),
    ("fastfetch", "fastfetch", "свой конфиг с логотипом"),
    ("btop", "btop", "тема yarro"),
    ("firefox", "Firefox", "меню: userChrome.css"),
    ("mangohud", "MangoHud", "только наш конфиг"),
    ("foot", "foot", "include в foot.ini"),
    ("cava", "cava", "градиент полос"),
    ("starship", "starship", "палитра приглашения"),
];
/// ключи прошлых версий: их читает миграция (load), `config check` не зовёт их незнакомыми
const RETIRED: &[&str] = &["appThemes", "shotDir", "shotCopy", "shotSave", "shotLoupe", "shotNotify", "shotDelay", "shotConfirm", "agentPolkit", "automount", "automountOpen", "portalCast"];

pub const MEDIA_VIEWS: &[(&str, &str)] = &[("cover", "обложка"), ("both", "обложка и текст"), ("lyrics", "текст"), ("minimal", "коротко")];

/// числа в пикселях, что меняются стрелками в настройках: ключ, от, до, шаг
pub const NUMS: &[(&str, i32, i32, i32)] = &[
    ("win_gap", 0, 64, 2),
    ("win_left", 0, 128, 2),
    ("win_right", 0, 128, 2),
    ("win_top", 0, 128, 2),
    ("win_bottom", 0, 128, 2),
    ("bar_pad_l", 0, 64, 2),
    ("bar_pad_r", 0, 64, 2),
    ("bar_gap", 0, 32, 2),
    ("bar_sep_w", 2, 32, 2),
    ("bar_mid", 0, 64, 2),
    ("bar_task_gap", 0, 16, 2),
    ("task_width", 60, 400, 10),
    ("bar_width_pc", 30, 100, 5),
    ("bar_notch_radius", 0, 16, 1),
    ("bar_notch_width", 0, 600, 20),
    ("bar_notch_pad", 0, 24, 2),
    ("bar_margin", 0, 32, 2),
    ("win_radius", 0, 24, 2),
    ("win_border", 0, 8, 1),
    ("reveal_grain", 1, 4, 1),
    ("night_temp", 2500, 6000, 250),
    ("caffeine_minutes", 0, 480, 15),
    ("dock_zoom", 0, 32, 4),
    ("night_on_h", 0, 23, 1),
    ("dnd_from", 0, 23, 1),
    ("dnd_to", 0, 23, 1),
    ("night_off_h", 0, 23, 1),
    ("notif_offset", 0, 400, 2),
    ("osd_offset", 0, 400, 4),
];

impl Default for Settings {
    fn default() -> Self {
        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Settings {
            lang: String::new(),
            palette: "yarro".into(),
            accent: String::new(),
            tint: 1.0,
            light: false,
            glass: 0.78,
            lift: 0.0,
            inner: 1.0,
            dim: 0.5,
            blur_shell: true,
            blur_term: true,
            blur_strength: 3,
            blur_xray: true,
            icon_style: "normal".into(),
            terminal_fish: true,
            animations: true,
            anim_speed: 1.0,
            reveal: "dither".into(),
            reveal_grain: 1,
            preset: "yarro".into(),
            corners: String::new(),
            radius: -1,
            shadow: "soft".into(),
            colors: Default::default(),
            anim_close: true,
            anims: Default::default(),
            scanlines: false,
            lite: false,
            niri_look: true,
            niri_keys: true,
            niri_rules: true,
            niri_colors: true,
            niri_screens: true,
            mouse_speed: 0.0,
            mouse_accel: false,
            touchpad_speed: 0.0,
            touchpad_accel: true,
            touchpad_tap: true,
            touchpad_natural: true,
            stacking: false,
            titlebars: true,
            icon_theme: String::new(),
            icon_pixel: true,
            icon_tint: false,
            wallpaper: crate::wall::DEFAULT_WALL.into(),
            wall_dir: String::new(),
            wall_favs: vec![],
            wall_sort: String::new(),
            wall_pixel: 1,
            wall_kanji: true,
            wall_dots: true,
            wall_fit: "fill".into(),
            wall_tone: String::new(),
            wall_dim: 0.0,
            wall_accent: false,
            wall_scheme: "tonal".into(),
            templates_off: vec![],
            theme_gtk4: true,
            wall_skwd: false,
            wall_skwd_colors: true,
            bar_left: v(&["launcher", "sep", "workspaces", "sep", "mode", "tasks"]),
            bar_center: v(&["clock"]),
            bar_right: v(&["sep", "net", "bt", "kb", "vol", "bat", "profile", "caffeine", "sep", "power"]),
            cpu_style: "gauge".into(),
            temp_style: "full".into(),
            tray_mode: "icons".into(),
            tray_pixel: false,
            bat_hide_full: false,
            privacy_mic: true,
            privacy_cam: true,
            privacy_screen: true,
            theme_apps: THEME_APPS.iter().map(|a| a.0.to_string()).collect(),
            clock_seconds: false,
            clock_date: true,
            clock12: false,
            date_style: "dm".into(),
            bar_shape: String::new(),
            bar_notch_fit: true,
            bar_notch_dynamic: true,
            bar_notch: false,
            bar_notch_alpha: 0.0,
            bar_notch_blur: true,
            bar_notch_border: true,
            bar_notch_shadow: true,
            bar_notch_color: String::new(),
            bar_notch_panel: String::new(),
            bar_notch_ink: String::new(),
            bar_notch_accent: String::new(),
            bar_notch_speed: "normal".into(),
            bar_notch_radius: 9,
            bar_notch_mods: v(&["notchdyn"]),
            bar_notch_show: "auto".into(),
            bar_notch_plate: "auto".into(),
            bar_notch_width: 0,
            bar_notch_pad: 10,
            bar_notch_open: "hover".into(),
            bar_free: false,
            bar_dx: Default::default(),
            bar_dy: Default::default(),
            bar_font: String::new(),
            bar_ink: String::new(),
            bar_accent: String::new(),
            bar_alpha: 0.0,
            popup_follow_bar: true,
            popup_alpha: 0.0,
            personality: "quiet".into(),
            caffeine_auto: false,
            saver_calm: true,
            island: false,
            profile_battery: String::new(),
            profile_ac: String::new(),
            week_start: "mon".into(),
            weekend: "satsun".into(),
            hijri: false,
            week_numbers: false,
            arabic_digits: false,
            task_width: 190,
            bar_sep: "dots".into(),
            bar_sep_w: 10,
            bar_sep_color: "border".into(),
            bar_gap: 8,
            bar_pad_l: 6,
            bar_pad_r: 6,
            bar_mid: 12,
            bar_task_gap: 4,
            bar_v: 1,
            bar_float: false,
            bar_split: false,
            bar_pills: false,
            kbd_light: "idle_battery".into(),
            kbd_idle_secs: 20,
            bar_width_pc: 100,
            bar_outputs: vec![],
            bar_margin: 6,
            bar_center_align: "center".into(),
            bar_pos: "top".into(),
            greet_users: "list".into(),
            greet_wall: "desktop".into(),
            greet_wall_file: String::new(),
            greet_dim: 0.55,
            greet_clock: true,
            greet_hour: String::new(),
            greet_night: true,
            greet_host: true,
            greet_power: true,
            greet_off: 2,
            greet_numlock: true,
            lock_after: 10,
            lock_sleep: true,
            osd_bright: true,
            control_tiles: ["wifi", "bt", "dnd", "night", "mic", "theme"].map(String::from).to_vec(),
            screen_off_after: 15,
            dnd: false,
            notif_timeout: 7,
            notif_pos: "top-right".into(),
            osd_pos: "bottom".into(),
            notif_offset: 10,
            osd_offset: 64,
            curtain_style: "blur".into(),
            curtain_cell: 24,
            float_media: true,
            float_pip: true,
            float_apps: String::new(),
            notif_muted: String::new(),
            cast_hide: String::new(),
            float_w: 0.62,
            float_h: 0.78,
            win_gap: 8,
            win_left: 8,
            win_right: 8,
            win_top: 8,
            win_bottom: 8,
            win_radius: 0,
            win_border: 2,
            dock: true,
            dock_side: "bottom".into(),
            dock_hide: "smart".into(),
            dock_size: 40,
            dock_margin: 6,
            dock_anim: "grow".into(),
            dock_bounce: true,
            dock_labels: true,
            dock_badges: false,
            dock_zoom: 8,
            dock_running: true,
            dock_launcher: true,
            dock_trash: true,
            cursor: "yarro".into(),
            cursor_size: 24,
            font_size: 0,
            high_contrast: false,
            reduce_motion: false,
            font_shell: "sans".into(),
            font_files: "sans".into(),
            font_view: "sans".into(),
            font_ui: "sans".into(),
            font_mono: String::new(),
            font_pt: 0,
            browser_menus: true,
            browser_font: false,
            dock_pins: ["xcy-files", "kitty", "librewolf", "firefox", "chromium", "org.telegram.desktop", "steam", "xcy-view"].iter().map(|s| s.to_string()).collect(),
            widgets: vec![
                Widget { id: 1, x: 48, y: 72, frame: false, ..Widget::new(1, "clock") },
            ],
            widget_contrast: true,
            widget_look: "plain".into(),
            widget_panel: "glass".into(),
            widget_alpha: 0.0,
            widget_radius: -1,
            widget_border: -1,
            widget_shadow: -1,
            bar_panel: String::new(),
            bar_radius: -1,
            bar_border: -1,
            bar_split_gap: 6,
            binds: Default::default(),
            custom_binds: vec![],
            fetch_full: false,
            fetch_logo: "distro".into(),
            kb_layout: String::new(),
            kb_switch: "grp:alt_shift_toggle".into(),
            game_fullscreen: true,
            game_vrr: true,
            game_tearing: false,
            game_workspace: false,
            game_cache: true,
            game_dnd: true,
            game_profile: true,
            game_ntsync: true,
            game_gpu_eco_ok: false,
            session_units: false,
            game_gamemode: true,
            session_restore: false,
            night: false,
            night_always: false,
            night_temp: 4000,
            caffeine_minutes: 0,
            night_geo: String::new(),
            weather_city: "auto".into(),
            weather_units: "c".into(),
            dnd_schedule: false,
            dnd_from: 22,
            dnd_to: 7,
            night_on_h: 20,
            night_off_h: 7,
            game_apps: String::new(),
            agent_notif: true,
            agent_tray: true,
            notif_max: 4,
            notif_history: 50,
            notif_images: true,
            notif_cast: false,
            media_art_net: true,
            lyrics_net: true,
            bt_reconnect: true,
            media_viz: "bars".into(),
            media_view: "cover".into(),
            audio_names: Default::default(),
            portal_files: true,
            update_check: true,
            update_every: 6,
            update_channel: "release".into(),
            update_verify: "auto".into(),
            update_repo: String::new(),
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let p = settings_path();
        // safe mode (repeated crashes) leaves the person's scripts out (plugins.rs) and does not write the file (write_atomic). It still
        // READS it: showing the default desktop looks like everything the person made was deleted.
        match std::fs::read_to_string(&p) {
            Ok(t) => {
                // a file that is not JSON is kept aside before anything can write over it
                let _ = crate::cfgsnap::keep_broken();
                let mut s = Settings::lenient(&t);
                s.migrate(&t);
                s.migrate_theme_apps(&t);
                s.migrate_seps();
                // Bibata больше не ставится: свой пиксельный курсор
                if s.cursor == "bibata" {
                    s.cursor = "yarro".into();
                }
                // виджета агента больше нет
                s.widgets.retain(|w| w.kind != "agent");
                s.sanitize();
                s
            }
            Err(_) => Settings::default(),
        }
    }

    /// строки из файла (правка руками, `yarro import`, чужая тема) уходят в конфиги niri, kitty,
    /// GTK и Qt: имена — без управляющих символов, кавычек и разделителей (иначе перевод строки
    /// в имени шрифта дописал бы в kitty.conf свою команду), акцент — только #rrggbb
    pub fn sanitize(&mut self) {
        // до переименования эти значения назывались yami
        for v in [&mut self.preset, &mut self.cursor] {
            if v == "yami" {
                *v = "yarro".into();
            }
        }
        let name = |s: &mut String| {
            s.retain(|c| !c.is_control() && !"\"\\'`$;,{}<>|&#=".contains(c));
            if s.chars().count() > 64 {
                *s = s.chars().take(64).collect();
            }
        };
        for f in [&mut self.font_shell, &mut self.font_files, &mut self.font_view, &mut self.font_ui, &mut self.font_mono, &mut self.icon_theme, &mut self.cursor] {
            name(f);
        }
        self.lang = yarro_px::i18n::normalize(&self.lang).into();
        // плитки панели: только известные, без повторов, не больше ряда
        let mut seen = std::collections::HashSet::new();
        self.control_tiles.retain(|k| crate::control::TILES.iter().any(|t| t.0 == k) && seen.insert(k.clone()));
        self.control_tiles.truncate(crate::control::MAX);
        if !self.accent.is_empty() && crate::theme::parse_hex(&self.accent).is_none() {
            self.accent.clear();
        }
        // app-id: то, что бывает в app-id, и разделители списка
        let ids = |s: &mut String| s.retain(|c| c.is_alphanumeric() || "._-*!+, ".contains(c));
        ids(&mut self.float_apps);
        ids(&mut self.notif_muted);
        ids(&mut self.cast_hide);
        ids(&mut self.game_apps);
        self.kb_switch.retain(|c| c.is_ascii_alphanumeric() || "_:,()-".contains(c));
        for o in self.bar_outputs.iter_mut() {
            o.retain(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
            o.truncate(32);
        }
        self.bar_outputs.retain(|o| !o.is_empty());
        self.weather_city.retain(|c| !c.is_control());
        self.weather_city = self.weather_city.chars().take(64).collect::<String>().trim().to_string();
        if self.weather_units != "f" {
            self.weather_units = "c".into();
        }
        // виджет-скрипт: только имя файла в папке модулей (как модули бара `x:`)
        for w in self.widgets.iter_mut().filter(|w| w.kind == "script") {
            if !crate::plugins::name_ok(&w.source) {
                w.source.clear();
            }
        }
        self.bar_outputs.dedup();
        self.bar_outputs.truncate(16);
        self.cursor_size = self.cursor_size.clamp(16, 96);
        // как у ползунка: ниже 0.15 панели почти невидимы, а тень и размытие под ними — «битые рамки» (#8)
        self.glass = self.glass.clamp(0.15, 1.0);
        self.font_pt = self.font_pt.clamp(0, 48);
        self.dnd_from = self.dnd_from.clamp(0, 23);
        self.dnd_to = self.dnd_to.clamp(0, 23);
        self.binds.retain(|_, k| k.is_empty() || crate::keys::key_ok(k));
        self.custom_binds.retain(|c| c.key.is_empty() || crate::keys::key_ok(&c.key));
        // модули-скрипты: только имя файла в ~/.config/yarro/scripts; «rec» (повтор) убран
        for l in [&mut self.bar_left, &mut self.bar_center, &mut self.bar_right, &mut self.bar_notch_mods] {
            l.retain(|m| m != "rec" && m.strip_prefix("x:").is_none_or(crate::plugins::name_ok));
        }
        if !matches!(self.bar_notch_plate.as_str(), "auto" | "always" | "never") {
            self.bar_notch_plate = "auto".into();
        }
        if !matches!(self.bar_notch_show.as_str(), "auto" | "clock" | "music") {
            self.bar_notch_show = "auto".into();
        }
        if !(self.bar_notch_color.is_empty() || self.bar_notch_color == "dark" || crate::widgets::COLORS.iter().any(|c| c.0 == self.bar_notch_color)) {
            self.bar_notch_color.clear();
        }
        if !(self.bar_notch_panel.is_empty() || crate::widgetpanel::valid_style(&self.bar_notch_panel)) {
            self.bar_notch_panel.clear();
        }
        if !crate::widgetkind::INK_VALUES.iter().any(|v| v.0 == self.bar_notch_ink) {
            self.bar_notch_ink.clear();
        }
        if !crate::bartab::BAR_ACCENTS.contains(&self.bar_notch_accent.as_str()) {
            self.bar_notch_accent.clear();
        }
        if !matches!(self.bar_notch_speed.as_str(), "off" | "fast" | "normal" | "slow") {
            self.bar_notch_speed = "normal".into();
        }
        self.popup_alpha = if self.popup_alpha < 0.03 { 0.0 } else { self.popup_alpha.clamp(0.2, 1.0) };
        self.bar_notch_alpha = if self.bar_notch_alpha < 0.03 { 0.0 } else { self.bar_notch_alpha.clamp(0.2, 1.0) };
        if self.bar_center_align != "after-left" {
            self.bar_center_align = "center".into();
        }
        if !crate::bar::EDGES.iter().any(|(k, _)| *k == self.bar_pos) {
            self.bar_pos = "top".into();
        }
        if self.temp_style != "compact" {
            self.temp_style = "full".into();
        }
        self.theme_apps.retain(|a| THEME_APPS.iter().any(|t| t.0 == a));
        self.theme_apps.sort_by_key(|a| THEME_APPS.iter().position(|t| t.0 == a));
        self.theme_apps.dedup();
        if self.tray_mode != "arrow" {
            self.tray_mode = "icons".into();
        }
        self.blur_strength = self.blur_strength.clamp(1, 8);
        if !["", "12", "24"].contains(&self.greet_hour.as_str()) {
            self.greet_hour.clear();
        }
        // «auto» был значением по умолчанию (рыбка yarro): теперь по умолчанию значок дистрибутива
        if self.fetch_logo == "auto" {
            self.fetch_logo = "distro".into();
        }
        if !["distro", "pixel", "image", "blocks"].contains(&self.fetch_logo.as_str()) {
            self.fetch_logo = "distro".into();
        }
        if !["", "pixel", "normal"].contains(&self.icon_style.as_str()) {
            self.icon_style.clear();
        }
        for p in [&mut self.profile_battery, &mut self.profile_ac] {
            if !["", "power-saver", "balanced", "performance"].contains(&p.as_str()) {
                p.clear();
            }
        }
        if !["keep", "idle", "idle_battery"].contains(&self.kbd_light.as_str()) {
            self.kbd_light = "idle_battery".into();
        }
        self.kbd_idle_secs = self.kbd_idle_secs.clamp(5, 600);
        self.widget_radius = self.widget_radius.clamp(-1, 24);
        self.widget_border = self.widget_border.clamp(-1, 4);
        self.widget_shadow = self.widget_shadow.clamp(-1, 100);
        self.bar_radius = self.bar_radius.clamp(-1, 24);
        self.bar_border = self.bar_border.clamp(-1, 4);
        self.bar_split_gap = self.bar_split_gap.clamp(2, 32);
        if !["hover", "click"].contains(&self.bar_notch_open.as_str()) {
            self.bar_notch_open = "hover".into();
        }
        if !["", "hug", "notch"].contains(&self.bar_shape.as_str()) {
            self.bar_shape.clear();
        }
        if !self.bar_panel.is_empty() && !crate::widgetpanel::valid_style(&self.bar_panel) {
            self.bar_panel.clear();
        }
        if !crate::widgetpanel::valid_style(&self.widget_panel) {
            self.widget_panel = "glass".into();
        }
        if self.widget_alpha != 0.0 {
            self.widget_alpha = self.widget_alpha.clamp(0.2, 1.0);
        }
        if !crate::widgetpanel::valid_look(&self.widget_look) {
            self.widget_look = "plain".into();
        }
        if !["off", "quiet", "playful"].contains(&self.personality.as_str()) {
            self.personality = "quiet".into();
        }
        if !["dm", "md", "iso", "name", "jp"].contains(&self.date_style.as_str()) {
            self.date_style = "dm".into();
        }
        if !["satsun", "frisat"].contains(&self.weekend.as_str()) {
            self.weekend = "satsun".into();
        }
        if !["mon", "sun", "sat"].contains(&self.week_start.as_str()) {
            self.week_start = "mon".into();
        }
        if self.media_viz != "off" && !crate::widgets::STYLES.iter().any(|(k, _)| *k == self.media_viz) {
            self.media_viz = "bars".into();
        }
        if !MEDIA_VIEWS.iter().any(|(k, _)| *k == self.media_view) {
            self.media_view = "cover".into();
        }
        if !crate::notif::POS.iter().any(|(k, _)| *k == self.notif_pos) {
            self.notif_pos = "top-right".into();
        }
        if !crate::notif::OSD_POS.iter().any(|(k, _)| *k == self.osd_pos) {
            self.osd_pos = "bottom".into();
        }
        if !crate::wall::SCHEMES.iter().any(|x| x.0 == self.wall_scheme) {
            self.wall_scheme = "tonal".into();
        }
        // анимации: только известные группы и узоры, длительность в разумных пределах
        self.anims.retain(|k, _| ANIM_GROUPS.iter().any(|g| g.0 == k));
        for a in self.anims.values_mut() {
            for v in [&mut a.open, &mut a.close] {
                if !REVEALS.contains(&v.as_str()) {
                    v.clear();
                }
            }
            a.speed = if a.speed.is_finite() { a.speed.clamp(0.25, 3.0) } else { 1.0 };
        }
    }

    /// анимация группы (своя или та, что везде)
    pub fn anim_of(&self, g: &str) -> Anim {
        self.anims.get(g).cloned().unwrap_or_default()
    }

    /// узор группы при открытии или закрытии: свой, иначе общий `reveal`
    pub fn reveal_for(&self, g: &str, closing: bool) -> &str {
        let a = self.anims.get(g);
        let own = a.map(|a| if closing { &a.close } else { &a.open }).filter(|v| !v.is_empty());
        own.map(|v| v.as_str()).unwrap_or(&self.reveal)
    }

    /// открытие группы в мс: общая скорость × своя
    pub fn anim_ms(&self, g: &str) -> f32 {
        let base = ANIM_GROUPS.iter().find(|x| x.0 == g).map_or(230.0, |x| x.3);
        base * self.anim_speed.max(0.1) * self.anims.get(g).map_or(1.0, |a| a.speed)
    }

    /// разбор, прощающий ошибки: ключ с негодным значением берётся по умолчанию, а не весь
    /// файл (руками правят по одному ключу — одна опечатка не должна сбросить всё)
    pub fn lenient(text: &str) -> Settings {
        // всегда через Value: разбор Settings прямо из текста — ещё ~100 КБ кода в бинаре (второй
        // экземпляр serde-посетителя на ~200 полей) ради микросекунд на файл в несколько КБ
        let Some(user) = serde_json::from_str::<serde_json::Value>(text).ok().and_then(|v| if let serde_json::Value::Object(m) = v { Some(m) } else { None }) else {
            eprintln!("yarrod: {} is not JSON, defaults used", settings_path().display());
            return Settings::default();
        };
        if let Ok(s) = serde_json::from_value::<Settings>(serde_json::Value::Object(user.clone())) {
            return s;
        }
        let (bad, _) = Settings::problems(&user);
        let mut v = serde_json::Map::new();
        for (k, x) in user {
            if !bad.contains(&k) {
                v.insert(k, x);
            }
        }
        for k in &bad {
            eprintln!("yarrod: bad value for {k} in the settings, default used");
        }
        serde_json::from_value(serde_json::Value::Object(v)).unwrap_or_default()
    }

    /// ключи файла с негодным значением и неизвестные ключи
    pub fn problems(user: &serde_json::Map<String, serde_json::Value>) -> (Vec<String>, Vec<String>) {
        let base = serde_json::to_value(Settings::default()).unwrap_or_default();
        let known = base.as_object().cloned().unwrap_or_default();
        let (mut bad, mut unknown) = (vec![], vec![]);
        for (k, x) in user {
            if !known.contains_key(k) {
                if !RETIRED.contains(&k.as_str()) {
                    unknown.push(k.clone());
                }
                continue;
            }
            let mut one = base.clone();
            one[k] = x.clone();
            if serde_json::from_value::<Settings>(one).is_err() {
                bad.push(k.clone());
            }
        }
        (bad, unknown)
    }

    /// число в своих пределах (NUMS): в JSON руками можно вписать что угодно
    pub fn num(&self, k: &str) -> i32 {
        let v = match k {
            "bar_pad_l" => self.bar_pad_l,
            "bar_pad_r" => self.bar_pad_r,
            "bar_gap" => self.bar_gap,
            "bar_sep_w" => self.bar_sep_w,
            "bar_mid" => self.bar_mid,
            "bar_task_gap" => self.bar_task_gap,
            "task_width" => self.task_width,
            "reveal_grain" => self.reveal_grain,
            "night_temp" => self.night_temp,
            "caffeine_minutes" => self.caffeine_minutes,
            "dock_zoom" => self.dock_zoom,
            "night_on_h" => self.night_on_h,
            "dnd_from" => self.dnd_from,
            "dnd_to" => self.dnd_to,
            "night_off_h" => self.night_off_h,
            "win_gap" => self.win_gap,
            "win_left" => self.win_left,
            "win_right" => self.win_right,
            "win_top" => self.win_top,
            "win_bottom" => self.win_bottom,
            "bar_width_pc" => self.bar_width_pc,
            "bar_notch_radius" => self.bar_notch_radius,
            "bar_notch_width" => self.bar_notch_width,
            "bar_notch_pad" => self.bar_notch_pad,
            "bar_margin" => self.bar_margin,
            "win_radius" => self.win_radius,
            "win_border" => self.win_border,
            "notif_offset" => self.notif_offset,
            "osd_offset" => self.osd_offset,
            _ => 0,
        };
        NUMS.iter().find(|n| n.0 == k).map(|n| v.clamp(n.1, n.2)).unwrap_or(v)
    }

    /// шаг числа стрелкой или колесом: d = ±1 шаг
    pub fn step_num(&mut self, k: &str, d: i32) {
        let Some(&(_, lo, hi, step)) = NUMS.iter().find(|n| n.0 == k) else { return };
        let v = (self.num(k) + d * step).clamp(lo, hi);
        match k {
            "bar_pad_l" => self.bar_pad_l = v,
            "bar_pad_r" => self.bar_pad_r = v,
            "bar_gap" => self.bar_gap = v,
            "bar_sep_w" => self.bar_sep_w = v,
            "bar_mid" => self.bar_mid = v,
            "bar_task_gap" => self.bar_task_gap = v,
            "task_width" => self.task_width = v,
            "reveal_grain" => self.reveal_grain = v,
            "night_temp" => self.night_temp = v,
            "caffeine_minutes" => self.caffeine_minutes = v,
            "dock_zoom" => self.dock_zoom = v,
            "night_on_h" => self.night_on_h = v,
            "dnd_from" => self.dnd_from = v,
            "dnd_to" => self.dnd_to = v,
            "night_off_h" => self.night_off_h = v,
            "win_gap" => self.win_gap = v,
            "win_left" => self.win_left = v,
            "win_right" => self.win_right = v,
            "win_top" => self.win_top = v,
            "win_bottom" => self.win_bottom = v,
            "bar_width_pc" => self.bar_width_pc = v,
            "bar_notch_radius" => self.bar_notch_radius = v,
            "bar_notch_width" => self.bar_notch_width = v,
            "bar_notch_pad" => self.bar_notch_pad = v,
            "bar_margin" => self.bar_margin = v,
            "win_radius" => self.win_radius = v,
            "win_border" => self.win_border = v,
            "notif_offset" => self.notif_offset = v,
            "osd_offset" => self.osd_offset = v,
            _ => {}
        }
    }

    /// модуль m есть в баре (с любой стороны)
    pub fn on_bar(&self, m: &str) -> bool {
        self.bar_left.iter().chain(&self.bar_center).chain(&self.bar_right).any(|x| x == m)
    }

    /// плеер виден и без всплывашки звука: модуль `media` в баре или виджет музыки
    pub fn media_placed(&self) -> bool {
        self.on_bar("media") || crate::widgetkind::any_needs(&self.widgets, crate::widgetkind::Need::Media)
    }

    /// эквалайзер рисуется вне всплывашек: в модуле `media` (если не выключен) или в виджете музыки
    pub fn viz_placed(&self) -> bool {
        (self.on_bar("media") && self.media_viz != "off") || crate::widgetkind::any_needs(&self.widgets, crate::widgetkind::Need::Media)
    }

    /// модули стороны бара: 0 — слева, 1 — по центру, 2 — справа, 3 — выемки
    pub fn side_mut(&mut self, i: usize) -> &mut Vec<String> {
        match i {
            0 => &mut self.bar_left,
            1 => &mut self.bar_center,
            3 => &mut self.bar_notch_mods,
            _ => &mut self.bar_right,
        }
    }

    /// раньше бар сам ставил разделитель между группами модулей; теперь это модуль "sep"
    fn migrate_seps(&mut self) {
        if self.bar_v >= 1 {
            return;
        }
        self.bar_v = 1;
        if self.bar_left.iter().chain(&self.bar_right).any(|m| m == "sep") {
            return;
        }
        for l in [&mut self.bar_left, &mut self.bar_right] {
            let mut out: Vec<String> = vec![];
            for m in l.drain(..) {
                if out.last().map(|p| crate::barmods::group(p) != crate::barmods::group(&m)).unwrap_or(false) {
                    out.push("sep".into());
                }
                out.push(m);
            }
            *l = out;
        }
    }

    /// старый формат настроек: clockOn/clockX… → список виджетов. Только когда старые ключи есть:
    /// файл установщика (палитра, язык) и написанный руками тоже без `widgets`, но они новые —
    /// иначе barRight заменялся старым набором (без батареи, профиля и разделителей)
    /// appThemes (≤ 2.6: foot, cava, starship сверх постоянных) → themeApps (все, кого красить)
    fn migrate_theme_apps(&mut self, raw: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else { return };
        if v.get("themeApps").is_some() {
            return;
        }
        let Some(old) = v.get("appThemes").and_then(|x| x.as_array()) else { return };
        let had = |id: &str| old.iter().any(|x| x.as_str() == Some(id));
        self.theme_apps = THEME_APPS.iter().map(|a| a.0).filter(|id| !matches!(*id, "foot" | "cava" | "starship") || had(id)).map(String::from).collect();
    }

    fn migrate(&mut self, raw: &str) {
        const MODS: &[(&str, &str)] = &[("tray", "barTray"), ("net", "barNet"), ("kb", "barKb"), ("cpu", "barCpu"), ("ram", "barRam"), ("vol", "barVol"), ("clock", "barClock")];
        let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else { return };
        let old = ["clockOn", "clockX", "clockY", "barTasks"].iter().chain(MODS.iter().map(|(_, k)| k)).any(|k| v.get(*k).is_some());
        if v.get("widgets").is_some() || !old {
            return;
        }
        let num = |k: &str| v.get(k).and_then(|x| x.as_f64()).map(|x| x as i32);
        let flag = |k: &str| v.get(k).and_then(|x| x.as_bool());
        let mut ws = vec![];
        let mut c = Widget::new(1, "clock");
        c.on = flag("clockOn").unwrap_or(true);
        c.x = num("clockX").unwrap_or(48);
        c.y = num("clockY").unwrap_or(72);
        ws.push(c);
        self.widgets = ws;
        let mut right = vec![];
        for &(m, k) in MODS {
            if flag(k).unwrap_or(true) {
                right.push(m.to_string());
            }
        }
        right.push("settings".into());
        right.push("power".into());
        self.bar_right = right;
        if flag("barTasks") == Some(false) {
            self.bar_center.clear();
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    /// то, что шелл отдаёт всем модулям (~/.config/yarro/style.json); те же ключи читает yarro_px::look.
    /// Необязательное выкладывается, только когда задано: иначе решает пресет
    pub fn style_value(&self) -> serde_json::Value {
        const KEYS: [&str; 23] = [
            "preset", "palette", "accent", "tint", "glass", "lift", "inner", "light", "lang", "reveal", "revealGrain", "animations", "animSpeed", "lite", "iconTheme", "blurShell", "iconPixel", "iconTint",
            "fontShell", "fontFiles", "fontView", "highContrast", "reduceMotion",
        ];
        let all = serde_json::to_value(self).unwrap_or_default();
        let mut o = serde_json::Map::new();
        for k in KEYS {
            if let Some(v) = all.get(k) {
                o.insert(k.to_string(), v.clone());
            }
        }
        if !self.corners.is_empty() {
            o.insert("corners".into(), self.corners.clone().into());
        }
        if !self.shadow.is_empty() {
            o.insert("shadow".into(), self.shadow.clone().into());
        }
        if self.radius >= 0 {
            o.insert("radius".into(), self.radius.into());
        }
        if !self.colors.is_empty() {
            o.insert("colors".into(), serde_json::to_value(&self.colors).unwrap_or_default());
        }
        serde_json::Value::Object(o)
    }

    /// шрифт шелла: свой; у нейтрального вида пустой — системный, а не Tiny5
    pub fn font_family(&self) -> String {
        if self.font_shell.is_empty() && self.preset == "plain" {
            "sans".into()
        } else {
            self.font_shell.clone()
        }
    }

    pub fn accent_rgb(&self) -> u32 {
        if let Some(h) = crate::theme::parse_hex(&self.accent) {
            return h;
        }
        crate::theme::PRESETS.iter().find(|p| p.id == self.palette).unwrap_or(&crate::theme::PRESETS[0]).accent
    }

    pub fn next_widget_id(&self) -> u32 {
        self.widgets.iter().map(|w| w.id).max().unwrap_or(0) + 1
    }

    pub fn widget_mut(&mut self, id: u32) -> Option<&mut Widget> {
        self.widgets.iter_mut().find(|w| w.id == id)
    }

    /// плавающие окна для просмотра фото и видео (settings → окна)
    fn float_kdl(&self, l: &mut Vec<String>) {
        let size = |l: &mut Vec<String>, w: f32, h: f32| {
            l.push(format!("    default-column-width {{ proportion {:.2}; }}", w));
            l.push(format!("    default-window-height {{ proportion {:.2}; }}", h));
        };
        if self.float_media {
            l.push("// photo and video viewers open as a floating window, not as a new column".into());
            l.push("window-rule {".into());
            l.push("    match app-id=r#\"(?i)(telegram|ayugram|64gram|kotatogram)\"# title=r#\"^(Media viewer|Просмотр медиа|Медиапросмотрщик)$\"#".into()); // i18n-ok
            for id in ["xcy-view", "xcy-play", "imv", "feh", "nsxiv", "sxiv", "org\\.gnome\\.Loupe", "org\\.gnome\\.eog", "org\\.kde\\.gwenview", "qimgv", "swayimg", "mpv", "vlc", "org\\.gnome\\.Showtime"] {
                l.push(format!("    match app-id=r#\"^{id}$\"#"));
            }
            l.push("    open-floating true".into());
            l.push("    open-fullscreen false".into());
            l.push("    open-focused true".into());
            size(l, self.float_w, self.float_h);
            l.push("}".into());
            l.push(String::new());
        }
        if self.float_pip {
            l.push("window-rule {".into());
            l.push("    match title=r#\"^(Picture-in-Picture|Картинка в картинке)$\"#".into()); // i18n-ok
            l.push("    open-floating true".into());
            l.push("    default-floating-position x=24 y=56 relative-to=\"bottom-right\"".into());
            l.push("    default-column-width { fixed 480; }".into());
            l.push("    default-window-height { fixed 270; }".into());
            l.push("}".into());
            l.push(String::new());
        }
        let extra = crate::games::id_regexes(&self.float_apps);
        if !extra.is_empty() {
            l.push("// your own floating apps (settings → windows)".into());
            l.push("window-rule {".into());
            for re in extra {
                l.push(format!("    match app-id=r#\"{re}\"#"));
            }
            l.push("    open-floating true".into());
            size(l, self.float_w, self.float_h);
            l.push("}".into());
            l.push(String::new());
        }
    }

    /// отступы и рамка окон: gaps — между окнами и у краёв; struts добирают край до заданного
    /// (бывают и отрицательными, если край уже промежутка). struts в niri не сливаются между
    /// файлами: свои в user.kdl заменят эти целиком. Рамка — толщина (цвета — yarro-colors.kdl)
    fn layout_kdl(&self, l: &mut Vec<String>) {
        let g = self.num("win_gap");
        l.push("// window gaps and border (settings → windows): between windows, from the screen edges".into());
        l.push("layout {".into());
        l.push(format!("    gaps {g}"));
        l.push("    struts {".into());
        for (side, k) in [("left", "win_left"), ("right", "win_right"), ("top", "win_top"), ("bottom", "win_bottom")] {
            l.push(format!("        {side} {}", self.num(k) - g));
        }
        l.push("    }".into());
        match self.num("win_border") {
            0 => l.push("    border { off; }".into()),
            b => l.push(format!("    border {{ on; width {b}; }}")),
        }
        l.push("}".into());
        l.push(String::new());
    }

    /// углы окон: скругление по геометрии окна (рамка niri идёт по нему же). Окна на весь экран и
    /// развёрнутые niri и так рисует прямыми, игры — прямые правилом games::kdl. В режиме «стол»
    /// над плавающим окном — пиксельный заголовок шелла: у таких окон скруглены только нижние углы,
    /// и заголовок прилегает без щели
    fn corners_kdl(&self, l: &mut Vec<String>) {
        let r = self.num("win_radius");
        if r == 0 {
            return;
        }
        l.push("// window corners (settings → windows)".into());
        l.push("window-rule {".into());
        l.push(format!("    geometry-corner-radius {r}"));
        l.push("    clip-to-geometry true".into());
        l.push("}".into());
        if self.stacking && self.titlebars {
            l.push("window-rule {".into());
            l.push("    match is-floating=true".into());
            l.push(format!("    geometry-corner-radius 0 0 {r} {r}"));
            l.push("}".into());
        }
        l.push(String::new());
    }

    /// «не беспокоить» сейчас: ручной переключатель или расписание в этот час (0–23)
    pub fn dnd_at(&self, hour: u32) -> bool {
        self.dnd || (self.dnd_schedule && dnd_window(hour, self.dnd_from.clamp(0, 23) as u32, self.dnd_to.clamp(0, 23) as u32))
    }

    /// тема так, как её видят все программы yarro (тот же разбор style.json, что и у модулей): с высокой контрастностью, если она включена
    pub fn theme(&self) -> crate::theme::Theme {
        yarro_px::look::Look::from_json(&self.style_value(), Some(self.light)).theme
    }

    /// анимации на деле: выключены и сами, и в лёгком режиме
    pub fn anim(&self) -> bool {
        self.animations && !self.lite && !self.reduce_motion && !(self.saver_calm && crate::profile::saver())
    }
    /// размытие под панелями шелла и под терминалами на деле (лёгкий режим их снимает)
    /// рисовать обычные (векторные) значки: выбрано прямо или стиль нейтральный
    pub fn vector_icons(&self) -> bool {
        match self.icon_style.as_str() {
            "normal" => true,
            "pixel" => false,
            _ => self.preset == "plain",
        }
    }
    pub fn blur_on(&self) -> bool {
        self.blur_shell && !self.lite
    }
    pub fn blur_term(&self) -> bool {
        self.blur_term && !self.lite
    }

    /// программы из castHide (настройки → окна): зрители трансляций видят на их месте чёрное, у тебя на
    /// экране всё как обычно; снимки экрана их видят — это не трансляция
    fn cast_hide_kdl(&self, l: &mut Vec<String>) {
        // как в правилах игр: «steam*» — все app-id с этим началом, остальное — буквально; одна «*»
        // спрятала бы все окна — пропускается (и правило без match тоже: оно легло бы на все окна)
        let res = crate::games::id_regexes(&self.cast_hide);
        if res.is_empty() {
            return;
        }
        l.push("// hidden from screen sharing (settings → windows): black for viewers, as usual on your screen".into());
        l.push("window-rule {".into());
        for re in res {
            l.push(format!("    match app-id=r#\"{re}\"#"));
        }
        l.push("    block-out-from \"screencast\"".into());
        l.push("}".into());
        l.push(String::new());
    }

    /// rules.kdl для niri уровня `lvl` (0 — сток, иначе наш форк: allow-tearing; ≥ 4 —
    /// `show-only-in`; ≥ 5 — `hide-from`); curtain — шторка опущена (без `show-only-in` тогда
    /// прячутся окна). Матовость — размытие под терминалами (панели шелла — своим регионом)
    pub fn fx_kdl(&self, lvl: u32, curtain: bool) -> String {
        let mut l: Vec<String> = vec!["// yarro: written by the shell (settings → look, windows, games, services). Do not edit by hand: it is rewritten.".into(), String::new()];
        self.float_kdl(&mut l);
        self.layout_kdl(&mut l);
        self.corners_kdl(&mut l);
        crate::games::kdl(self, lvl > 0, &mut l);
        crate::skwd::kdl(self, &mut l);
        crate::curtain::kdl(lvl, curtain, self.notif_cast, &mut l);
        self.cast_hide_kdl(&mut l);
        if self.lite {
            crate::lite::kdl(&mut l);
        }
        if !self.blur_term() && !self.blur_on() {
            l.push("blur { off; }".into());
            return l.join("\n") + "\n";
        }
        let (passes, offset) = blur_params(self.blur_strength);
        for s in ["blur {".to_string(), format!("    passes {passes}"), format!("    offset {offset}"), "    noise 0.03".into(), "    saturation 1.2".into(), "}".into(), String::new()] {
            l.push(s);
        }
        let xray = if self.blur_xray { "" } else { " xray false;" };
        if self.blur_term() {
            for s in ["window-rule {".to_string(), "    match app-id=r#\"^(kitty|foot|Alacritty|org\\.wezfurlong\\.wezterm|com\\.mitchellh\\.ghostty)$\"#".into(), format!("    background-effect {{ blur true;{xray} }}"), "}".into(), String::new()] {
                l.push(s);
            }
        }
        if self.blur_on() {
            // окно yarro Monitor рисуется полупрозрачным (стекло из стиля), а блюр ему даёт это правило: свой регион он не отдаёт
            for s in ["window-rule {".to_string(), "    match app-id=r#\"^yarro-monitor$\"#".into(), format!("    background-effect {{ blur true;{xray} }}"), "}".into(), String::new()] {
                l.push(s);
            }
        }
        if !self.blur_xray && self.blur_on() {
            // панели и окна шелла (настройки, шпаргалка, лаунчер, меню питания…): без xray размытие берёт и окна за ними, а не только
            // обои. Раньше окна шелла в список не входили и размывали только обои, хоть пользователь и выбрал «окна тоже»
            for s in ["layer-rule {", "    match namespace=\"^yarro-(bar|popup|menu|notif|dock|osd|settings|cheat|launcher|power|reply|walls|gallery)$\"", "    background-effect { xray false; }", "}", ""] {
                l.push(s.into());
            }
        }
        // панели шелла niri размывает по региону, который шелл отдаёт через ext-background-effect:
        // правило на всю поверхность захватило бы и прозрачные поля под тенью
        l.join("\n") + "\n"
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn safe_mode_never_writes_over_the_settings_file() {
        let s = std::path::Path::new("/x/shell.json");
        let other = std::path::Path::new("/x/palette.json");
        assert!(!super::may_write(s, s, true), "defaults must not replace the person's file");
        assert!(super::may_write(other, s, true), "other files are still written");
        assert!(super::may_write(s, s, false), "normally the settings are saved");
    }


    /// у каждого ключа страницы есть ключ в настройках: опечатка не должна молча оставить ключ несброшенным
    #[test]
    fn every_page_key_exists() {
        let d = serde_json::to_value(Settings::default()).unwrap();
        let keys: Vec<&String> = d.as_object().unwrap().keys().collect();
        for tab in ["color", "look", "fonts", "anim", "wall", "bar", "widgets", "dock", "windows", "notif", "comfort", "region", "system", "games", "login"] {
            let list = super::page_keys(tab);
            assert!(!list.is_empty(), "{tab}");
            for p in list {
                let found = match p.strip_suffix('*') {
                    Some(pre) => keys.iter().any(|k| k.starts_with(pre)),
                    None => keys.iter().any(|k| *k == p),
                };
                assert!(found, "page {tab}: no setting called {p}");
            }
        }
        assert!(super::page_keys("keys").is_empty() && super::page_keys("updates").is_empty());
    }

    /// сброс страницы возвращает только её ключи
    #[test]
    fn the_changed_list_names_what_differs_and_each_can_be_reset() {
        let mut s = Settings::default();
        assert!(s.changed_pairs().is_empty());
        s.bar_pills = !s.bar_pills;
        let l = s.changed_pairs();
        assert!(l.iter().any(|(k, _)| k == "barPills"), "{l:?}");
        assert!(s.reset_json_key("barPills"));
        assert!(s.changed_pairs().is_empty());
        assert!(!s.reset_json_key("barPills"), "already the factory value");
        assert!(!s.reset_json_key("noSuchKey"));
    }

    #[test]
    fn reset_page_touches_only_its_own_keys() {
        let mut s = Settings { clock12: true, dock_size: 64, night_temp: 3000, palette: "ash".into(), ..Settings::default() };
        let n = s.reset_page("dock");
        assert!(n >= 1);
        assert_eq!(s.dock_size, Settings::default().dock_size);
        // чужие страницы не тронуты
        assert!(s.clock12 && s.night_temp == 3000 && s.palette == "ash");
        assert_eq!(s.reset_page("dock"), 0);
        assert_eq!(s.reset_page("region") >= 1, true);
        assert!(!s.clock12);
        // страница без ключей — ничего
        assert_eq!(s.reset_page("keys"), 0);
        assert_eq!(s.night_temp, 3000);
    }
    use super::Settings;

    #[test]
    fn blur_strength_maps_to_niri_blur() {
        // 3 — прежние значения: у тех, кто ничего не трогал, размытие не меняется
        assert_eq!(super::blur_params(3), (3, 3));
        assert_eq!(super::blur_params(1), (1, 2));
        assert_eq!(super::blur_params(8), (5, 12));
        // вне шкалы — край шкалы, как после sanitize
        assert_eq!((super::blur_params(0), super::blur_params(99)), (super::blur_params(1), super::blur_params(8)));
        let mut s = Settings { blur_strength: 99, ..Settings::default() };
        s.sanitize();
        assert_eq!(s.blur_strength, 8);
    }

    fn load(raw: &str) -> Settings {
        let mut s = Settings::lenient(raw);
        s.migrate(raw);
        s.migrate_seps();
        s
    }

    #[test]
    fn cast_hide_is_one_rule_of_clean_ids() {
        let mut s = load(r#"{"castHide": "org.telegram.desktop, \"x\"; spawn \"sh\", discord"}"#);
        s.sanitize();
        let k = s.fx_kdl(0, false);
        let rule = k.split("// hidden from screen sharing").nth(1).and_then(|r| r.split("\n}\n").next()).unwrap_or("");
        assert!(rule.contains(r##"match app-id=r#"^org\.telegram\.desktop$"#"##), "{rule}");
        assert!(rule.contains(r##"match app-id=r#"^discord$"#"##), "{rule}");
        assert!(rule.contains("block-out-from \"screencast\""), "{rule}");
        // кавычки и точка с запятой из чужого файла не доходят до конфига niri
        assert!(!k.contains("spawn \"sh\"") && !rule.contains(';'), "{k}");
        assert!(!load("{}").fx_kdl(0, false).contains("hidden from screen sharing"));
        // «*» в конце — начало app-id, одиночная «*» и прочие знаки регулярок — буквально (иначе niri отверг бы весь rules.kdl)
        let mut s = load(r#"{"castHide": "steam*, *, a+b"}"#);
        s.sanitize();
        let k = s.fx_kdl(0, false);
        assert!(k.contains(r##"match app-id=r#"^steam"#"##), "{k}");
        assert!(k.contains(r##"match app-id=r#"^a\+b$"#"##), "{k}");
        assert!(!k.contains(r##"r#"^"#"##) && !k.contains(r##"^*$"##), "{k}");
    }

    #[test]
    fn migrate_only_old_files() {
        // файл установщика: бар по умолчанию, со всеми модулями и разделителями
        let s = load(r#"{"palette": "ash", "lang": "en", "fontUi": ""}"#);
        assert_eq!(s.bar_right, Settings::default().bar_right);
        // свой barRight без widgets — как написан
        assert_eq!(load(r#"{"barRight": ["vol", "settings"]}"#).bar_right, ["vol", "settings"]);
        // настоящий старый формат: флаги модулей и часы → список
        let s = load(r#"{"barKb": false, "barCpu": false, "clockX": 10}"#);
        assert_eq!(s.widgets.len(), 1);
        assert_eq!(s.widgets[0].x, 10);
        assert!(!s.bar_right.iter().any(|m| m == "kb" || m == "cpu"));
    }

    #[test]
    fn brazilian_portuguese_survives_sanitizing_and_saving() {
        for tag in ["pt-BR", "pt_BR", "pt_BR.UTF-8", "pt"] {
            let mut s = Settings { lang: tag.into(), ..Settings::default() };
            s.sanitize();
            assert_eq!(s.lang, "pt-BR");
            let saved = serde_json::to_string(&s).unwrap();
            let mut restored = Settings::lenient(&saved);
            restored.sanitize();
            assert_eq!(restored.lang, "pt-BR");
        }
    }
}

#[cfg(test)]
mod schema_tests {
    use super::*;

    /// ключи, которые пишет шелл сам и которые не настройки пользователя (служебные)
    const INTERNAL: &[&str] = &["widgets", "version"];

    fn keys() -> Vec<String> {
        let v: serde_json::Value = serde_json::from_str(&Settings::default().to_json()).unwrap();
        v.as_object().unwrap().keys().filter(|k| !INTERNAL.contains(&k.as_str())).cloned().collect()
    }

    #[test]
    fn the_defaults_survive_validation_unchanged() {
        let d = Settings::default();
        let mut s = d.clone();
        s.sanitize();
        assert_eq!(d.to_json(), s.to_json(), "sanitize() must not change a default");
    }

    #[test]
    fn every_saved_setting_is_documented_in_both_languages() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("docs");
        let (en, ru) = (std::fs::read_to_string(root.join("CONFIG.md")).unwrap(), std::fs::read_to_string(root.join("CONFIG.ru.md")).unwrap());
        // ключ можно описать вместе с семейством (`barLeft`/`barCenter`/`barRight`, `anim*`): достаточно его имени или общего начала в тексте
        let known = |doc: &str, k: &str| doc.contains(&format!("`{k}`")) || doc.contains(k);
        let missing: Vec<String> = keys().into_iter().filter(|k| !known(&en, k) || !known(&ru, k)).collect();
        assert!(missing.len() <= ALLOWED_UNDOCUMENTED, "settings with no mention in docs/CONFIG.md and CONFIG.ru.md ({}): {missing:?}", missing.len());
    }

    #[test]
    fn one_setting_can_be_marked_and_reset_without_touching_the_rest() {
        let mut s = Settings::default();
        assert!(!s.modified("widget_radius"));
        s.widget_radius = 7;
        s.widget_border = 2;
        assert!(s.modified("widget_radius"));
        assert!(s.reset_key("widget_radius"));
        assert_eq!(s.widget_radius, -1);
        assert_eq!(s.widget_border, 2, "the other setting stays");
        assert!(!s.reset_key("widget_radius"), "already the default: nothing to do");
        assert!(!s.reset_key("no_such_setting"));
        assert_eq!(s.json_key("bar_split_gap").as_deref(), Some("barSplitGap"));
    }

    #[test]
    fn the_dnd_window_handles_day_overnight_and_empty_ranges() {
        assert!(dnd_window(13, 9, 17) && !dnd_window(17, 9, 17) && !dnd_window(8, 9, 17));
        assert!(dnd_window(23, 22, 7) && dnd_window(3, 22, 7) && dnd_window(22, 22, 7), "overnight, start included");
        assert!(!dnd_window(7, 22, 7) && !dnd_window(12, 22, 7), "end excluded, daytime free");
        assert!(!(0..24).any(|h| dnd_window(h, 5, 5)), "from == to is an empty window, not the whole day");
        let mut s = Settings::default();
        s.dnd_schedule = true;
        assert!(s.dnd_at(23) && !s.dnd_at(12));
        s.dnd_schedule = false;
        assert!(!s.dnd_at(23), "the schedule does nothing while it is off");
        s.dnd = true;
        assert!(s.dnd_at(12), "the manual switch always wins");
    }

    /// сколько ключей пока без описания; число можно только уменьшать (новая настройка без документации ломает тест)
    const ALLOWED_UNDOCUMENTED: usize = 0;
}
