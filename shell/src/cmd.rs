// Командная строка: `yarro <команда>` (ссылка ~/.local/bin/yarro → yarrod) и то же самое
// через `yarrod <команда>`. Без команды `yarro` печатает справку, а `yarrod` запускает
// шелл (так его зовёт niri). Справка — в цветах палитры, на языке шелла; NO_COLOR — без цвета.
// Команды для настроек — cli.rs, проверка системы — doctor.rs, обновления — update.rs.
// i18n: inline pairs

use crate::config::Settings;
use std::io::IsTerminal;

/// раскраска терминала: акцент палитры (truecolor), тусклый, жирный, итоги проверок
pub struct Sty {
    on: bool,
    acc: (u8, u8, u8),
}

impl Sty {
    pub fn new(s: &Settings) -> Sty {
        let on = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() && std::env::var("TERM").map(|t| t != "dumb").unwrap_or(true);
        let a = s.accent_rgb();
        Sty { on, acc: ((a >> 16) as u8, (a >> 8) as u8, a as u8) }
    }
    fn wrap(&self, code: &str, s: &str) -> String {
        if self.on {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    pub fn acc(&self, s: &str) -> String {
        self.wrap(&format!("38;2;{};{};{}", self.acc.0, self.acc.1, self.acc.2), s)
    }
    pub fn head(&self, s: &str) -> String {
        self.wrap(&format!("1;38;2;{};{};{}", self.acc.0, self.acc.1, self.acc.2), s)
    }
    pub fn bold(&self, s: &str) -> String {
        self.wrap("1", s)
    }
    pub fn dim(&self, s: &str) -> String {
        self.wrap("2", s)
    }
    pub fn ok(&self, s: &str) -> String {
        self.wrap("32", s)
    }
    pub fn warn(&self, s: &str) -> String {
        self.wrap("33", s)
    }
    pub fn bad(&self, s: &str) -> String {
        self.wrap("31", s)
    }
    /// цветной квадратик (образец палитры)
    pub fn swatch(&self, rgb: u32) -> String {
        if self.on {
            format!("\x1b[38;2;{};{};{}m██\x1b[0m", (rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
        } else {
            String::new()
        }
    }
    /// «▪ заголовок» и строки «  имя   что делает»
    pub fn section(&self, name: &str) {
        println!("\n {} {}", self.acc("▪"), self.head(&name.to_uppercase()));
    }
    pub fn row(&self, cmd: &str, what: &str) {
        let pad = 24usize.saturating_sub(cmd.chars().count());
        println!("   {}{}{}", self.bold(cmd), " ".repeat(pad), self.dim(what));
    }
}

fn banner(y: &Sty) {
    println!();
    println!(" {} {}  {}", y.acc("▚▞"), y.head(&format!("YARRO {}", yarro_px::brand::VERSION)), y.dim(&crate::tf!("пиксельный рабочий стол для niri, форк Yami (Trendorin)", "pixel desktop for niri, a fork of Yami by Trendorin", "desktop em pixel para niri, um fork do Yami de Trendorin")));
}

fn help(y: &Sty, me: &str) {
    banner(y);
    println!("\n {}  {me} {} {}", y.dim(&crate::tf!("как", "usage", "uso")), y.acc(&crate::tf!("<команда>", "<command>", "<comando>")), y.dim(&crate::tf!("[аргументы]", "[args]", "[argumentos]")));
    y.section(&crate::tf!("сеанс", "session", "sessão"));
    y.row("open <panel>", &crate::tf!("launcher clipboard settings[:вкладка] power lock screenshot …", "launcher clipboard settings[:tab] power lock screenshot …", "launcher clipboard settings[:tab] power lock screenshot …"));
    y.row("msg <cmd>", &crate::tf!("прямая команда шеллу (yarro help msg)", "a raw command to the running shell (yarro help msg)", "um comando direto para o shell em execução (yarro help msg)"));
    y.row("setup [step]", &crate::tf!("первая настройка заново: язык, вид, бар, клавиши, niri, модули (шаг: modules, niri…)", "the first-run setup again: language, look, bar, keys, niri, modules (step: modules, niri…)", "a configuração inicial de novo: idioma, visual, barra, atalhos, niri, módulos (passo: modules, niri…)"));
    y.row("restart", &crate::tf!("перезапустить шелл (подождёт, если играешь)", "restart the shell (waits while you play)", "reiniciar o shell (aguarda enquanto você joga)"));
    y.row("status", &crate::tf!("что работает: шелл, портал, niri, службы D-Bus", "what is running: shell, portal, niri, D-Bus services", "o que está em execução: shell, portal, niri e serviços D-Bus"));
    y.row("run", &crate::tf!("запустить шелл (так делает niri)", "run the shell (niri does this)", "iniciar o shell (o niri faz isso)"));
    y.section(&crate::tf!("вид", "look", "visual"));
    y.row("palette [name|#hex]", &crate::tf!("палитры или сменить: blood ash sakura …", "list palettes or switch: blood ash sakura …", "listar paletas ou trocar: blood ash sakura …"));
    y.row("palette show | export NAME", &crate::tf!("все цвета палитры с HEX; сохранить её как тему", "every colour of the palette with its hex; keep it as a theme", "todas as cores da paleta com o hex; guardá-la como tema"));
    y.row("wallpaper [path]", &crate::tf!("свои обои; без пути — пиксельные из палитры", "own picture; no path: the palette's pixel art", "imagem personalizada; sem caminho: pixel art da paleta"));
    y.row("icons [name|auto|add path]", &crate::tf!("наборы значков: список, сменить, поставить свой из архива или папки", "icon sets: list, switch, install your own from an archive or a folder", "conjuntos de ícones: listar, trocar, instalar o seu de um arquivo ou pasta"));
    y.row("cursor [name|size N|add path]", &crate::tf!("курсоры: yarro, любой установленный, system; размер; свой набор", "cursors: yarro, any installed one, system; size; your own set", "cursores: yarro, qualquer instalado, system; tamanho; o seu conjunto"));
    y.section(&crate::tf!("настройки", "config", "configuração"));
    y.row("theme export | import FILE|URL", &crate::tf!("тема одним файлом: поделиться и поставить чужую (только вид)", "a theme as one file: share yours, apply others' (the look only)", "um tema em um arquivo: compartilhe o seu e aplique outros (apenas a aparência)"));
    y.row("theme save | list | apply NAME", &crate::tf!("свои темы: сохранить вид, список, применить (remove — удалить)", "your themes: keep the look, list, apply (remove deletes)", "seus temas: salvar o visual, listar e aplicar (remove exclui)"));
    y.row("scripts [list | add NAME | add all]", &crate::tf!("готовые скрипты для бара и виджетов: аптайм, нагрузка, диск, VPN, Docker…", "ready scripts for the bar and widgets: uptime, load, disk, VPN, Docker…", "scripts prontos para a barra e os widgets: uptime, carga, disco, VPN, Docker…"));
    y.row("caffeine [on|off|toggle|MINUTES]", &crate::tf!("кофе: не гасить экран и не засыпать (на N минут или пока не выключишь)", "caffeine: keep the screen awake and the system from sleeping (for N minutes or until you stop it)", "cafeína: manter a tela acesa e o sistema sem dormir (por N minutos ou até desligar)"));
    y.row("night [on|off|toggle|always|schedule|temp K]", &crate::tf!("ночной свет: вкл-выкл, весь день или по расписанию, температура", "night light: on-off, all day or on a schedule, temperature", "luz noturna: ligar-desligar, o dia todo ou com agenda, temperatura"));
    y.row("templates [force NAME]", &crate::tf!("свои шаблоны: отрисовать и показать, что вышло (force — перезаписать изменённый руками)", "your templates: render them and show what came out (force overwrites one changed by hand)", "seus modelos: renderizar e mostrar o resultado (force sobrescreve um alterado à mão)"));
    y.row("export | import FILE", &crate::tf!("все настройки одним файлом: переезд на новую систему", "every setting as one file: move to a new system", "todas as configurações num arquivo: migrar para outro sistema"));
    y.row("config …", &crate::tf!("все настройки: list get set reset check path kdl", "every setting: list get set reset check path kdl", "todas as configurações: list get set reset check path kdl"));
    y.row("binds …", &crate::tf!("клавиши: list print write", "keybindings: list print write", "atalhos: list print write"));
    y.row("niri [connect|disconnect]", &crate::tf!("часть yarro в конфиге niri: подключить одной строкой, убрать, состояние", "yarro in niri's config: connect with one line, take out, status", "o yarro na configuração do niri: conectar com uma linha, remover, estado"));
    y.section(&crate::tf!("обслуживание", "maintenance", "manutenção"));
    y.row("update [check]", &crate::tf!("что нового в репозитории", "what is new upstream", "novidades no projeto original"));
    y.row("update apply", &crate::tf!("собрать и поставить новое (прежнее — в откат)", "build and install it (the old one is kept)", "compilar e instalar (a versão anterior é preservada)"));
    y.row("update rollback", &crate::tf!("вернуть то, что было до обновления", "go back to what was there before", "voltar ao que havia antes"));
    y.row("update status | log", &crate::tf!("что стоит, откуда, последний лог", "what is installed, from where, the last log", "o que está instalado, de onde veio e o último registro"));
    y.row("resilience [--json]", &crate::tf!("как держится рабочий стол: выходы и паники шелла, безопасный режим, снимки настроек", "how the desktop holds up: shell exits and panics, safe mode, config snapshots", "como a área de trabalho aguenta: saídas e panics do shell, modo seguro, instantâneos"));
    y.row("doctor [--json]", &crate::tf!("проверить зависимости и службы, сказать, чего нет", "check dependencies and services, say what is missing", "verificar dependências e serviços e informar o que falta"));
    y.row("session [enable|disable]", &crate::tf!("запускать шелл службой systemd (причины сбоев в журнале, watchdog) или циклом niri", "start the shell as a systemd service (reasons of crashes in the journal, watchdog) or by niri's loop", "iniciar o shell como serviço systemd (motivos de falhas no journal, watchdog) ou pelo laço do niri"));
    y.row("health [--json]", &crate::tf!("что не так на этом компьютере, почему и что делать (код 1, если есть предупреждения)", "what is wrong on this machine, why, and what to do (exit 1 when there are warnings)", "o que está errado neste computador, por quê e o que fazer (código 1 se houver avisos)"));
    y.row("doctor games", &crate::tf!("ntsync, gamemode, MangoHud: что есть и как добавить", "ntsync, gamemode, MangoHud: what is there, how to add it", "ntsync, gamemode e MangoHud: o que há e como adicionar"));
    y.row("ocr FILE", &crate::tf!("текст с картинки (как «текст» на скриншоте)", "text from an image (like «text» in screenshots)", "texto de uma imagem (como «texto» nas capturas de tela)"));
    y.row("report [-o FILE]", &crate::tf!("архив для issue: версии, doctor, журнал, конфиги без секретов", "an archive for an issue: versions, doctor, journal, configs without secrets", "um arquivo para relatar problemas: versões, diagnóstico, registros e configurações sem segredos"));
    y.row("login sync", &crate::tf!("отдать экрану входа вид шелла сейчас (шелл делает это сам)", "give the login screen the shell's look now (the shell does it by itself)", "dar agora à tela de login a aparência do shell (o shell faz isso sozinho)"));
    y.row("login status | log", &crate::tf!("экран входа: стоит ли, как прошёл последний запуск, его журнал", "the login screen: installed or not, how its last start went, its log", "a tela de login: instalada ou não, como foi a última inicialização, o log"));
    y.row("login preview", &crate::tf!("экран входа поверх стола (пароль yarro или Esc)", "the login screen over the desktop (password yarro or Esc)", "a tela de login sobre a área de trabalho (senha yarro ou Esc)"));
    y.row("clean [--dry-run]", &crate::tf!("убрать кеш сборки: исходники neri-niri и target шелла (гигабайты)", "remove the build cache: neri-niri sources and the shell's target (gigabytes)", "remover o cache de compilação: código-fonte do neri-niri e target do shell (gigabytes)"));
    y.row("version", &crate::tf!("версии всех частей", "versions of every part", "versões de cada componente"));
    y.row("shot …", &crate::tf!("панели в PNG без Wayland (разработка)", "panels to PNG without Wayland (development)", "painéis em PNG sem Wayland (desenvolvimento)"));
    println!("\n {} {}", y.dim(&crate::tf!("подробнее:", "more:", "mais:")), y.dim(&crate::tf!("yarro help <команда> · docs/CONFIG.md · NO_COLOR=1 — без цвета", "yarro help <command> · docs/CONFIG.md · NO_COLOR=1 for plain output", "yarro help <comando> · docs/CONFIG.md · NO_COLOR=1 para saída sem cores")));
    println!();
}

fn help_msg(y: &Sty) {
    y.section(&crate::tf!("команды шеллу", "shell commands", "comandos do shell"));
    for (c, ru, en) in [
        ("launcher | clipboard", "программы / буфер обмена", "apps / clipboard history"),
        ("launcher TEXT", "программы с набранным текстом: ?настройка, /файл, >команда", "apps with the text typed in: ?setting, /file, >command"),
        ("settings [tab]", "настройки (на вкладке)", "settings (on a tab)"),
        ("power | lock", "питание / заблокировать", "power menu / lock"),
        ("screenshot [area|window|screen|pick] [s]", "скриншот (pick — пипетка), задержка в секундах", "screenshot (pick is the colour picker), delay in seconds"),
        (&format!("popup {}", crate::popups::KINDS.join("|")), "всплывашка бара", "a bar popup"),
        ("bar | edit | stacking", "бар / правка виджетов / режим «стол»", "bar / edit widgets / desk mode"),
        ("minimize | restore", "свернуть / вернуть окно", "minimize / restore a window"),
        ("wallpaper [path] | curtain [on|off]", "обои / шторка для трансляций", "wallpaper / privacy curtain"),
        ("cast-hide", "щелчком по окну спрятать программу из трансляций (или вернуть)", "click a window to hide its app from screen sharing (or show it again)"),
        ("walls", "выбор обоев: картинки папки обоев", "wallpaper picker: the wallpaper folder's pictures"),
        ("media play-pause|next|previous|player", "плееру, что в баре; player — другой плеер", "to the player shown in the bar; player switches to another one"),
        ("profile", "следующий профиль питания", "next power profile"),
        ("night [on|off|toggle|always|schedule|temp K]", "ночной свет: вкл-выкл, весь день или по расписанию, температура", "night light: on-off, all day or on a schedule, temperature"),
        ("reload | restart | quit", "перечитать настройки / перезапуск / выход", "reload settings / restart / quit"),
        ("ping", "жив ли шелл: ответит pong", "is the shell alive: answers pong"),
    ] {
        y.row(c, crate::i18n::select(ru, en));
    }
    println!();
}

fn help_open(y: &Sty) {
    y.section(&crate::tf!("что открыть", "what to open", "o que abrir"));
    y.row("launcher clipboard power walls", "");
    y.row("settings[:tab]", &crate::settings::tabs().map(|t| t.id).collect::<Vec<_>>().join(" "));
    y.row("screenshot[:area|window|screen]", "");
    y.row(&crate::popups::KINDS.join(" "), &crate::tf!("всплывашки бара", "bar popups", "painéis da barra"));
    println!();
}

fn help_update(y: &Sty) {
    y.section(&crate::tf!("обновления", "updates", "atualizações"));
    y.row("update [check]", &crate::tf!("git fetch своего клона (~/.local/share/yarro/src), что нового", "git fetch of its own clone (~/.local/share/yarro/src), what is new", "git fetch da própria cópia (~/.local/share/yarro/src), novidades"));
    y.row("update apply [-y]", &crate::tf!("проверить подпись, собрать из исходников, поставить", "check the signature, build from source, install", "verificar a assinatura, compilar e instalar"));
    y.row("update apply --force", &crate::tf!("то же, даже если подпись не проходит правило (ты уверен)", "the same, even if the signature fails the rule (you are sure)", "o mesmo, mesmo que a assinatura não passe na regra (você tem certeza)"));
    y.row("update rollback", &crate::tf!("вернуть программы и конфиги, что стояли до последнего обновления (сразу)", "bring back the programs and configs from before the last update (instant)", "traz de volta os programas e configurações anteriores à última atualização (instantâneo)"));
    y.row("update snapshots", &crate::tf!("точки отката: хранятся три последние", "the rollback points: the last three are kept", "os pontos de restauração: os três últimos são mantidos"));
    y.row("update list", &crate::tf!("выпуски, на которые можно перейти, и их подписи", "releases you can switch to and their signatures", "versões disponíveis para troca e suas assinaturas"));
    y.row("update to X.Y.Z", &crate::tf!("собрать и поставить выбранный подписанный выпуск", "build and install the chosen signed release", "compilar e instalar a versão assinada escolhida"));
    y.row("update status", &crate::tf!("версия, коммит, канал, источник", "version, commit, channel, source", "versão, commit, canal e código-fonte"));
    y.row("update log", &crate::tf!("лог последнего обновления", "the log of the last update", "registro da última atualização"));
    y.row("update need [--run]", &crate::tf!("пакеты, которых не хватает новым функциям: одна команда (--run — поставить)", "packages new features miss: one command (--run installs them)", "pacotes que faltam para as novidades: um comando (--run instala)"));
    println!("\n   {}", y.dim(&crate::tf!("канал, подписи, расписание: настройки → обновления или yarro config set updateChannel main", "channel, signatures, schedule: settings → updates or yarro config set updateChannel main", "canal, assinaturas e agendamento: configurações → atualizações ou yarro config set updateChannel main")));
    println!();
}

/// шелл не отвечает — понятная ошибка вместо молчания
/// команда шеллу понятна ему (App::ipc): опечатка — ошибка здесь, а не молчаливое «ok»
pub fn msg_ok(cmd: &str) -> bool {
    let mut w = cmd.split_whitespace();
    let head = w.next().unwrap_or("");
    let one = |w: &mut std::str::SplitWhitespace| w.next().is_none();
    match head {
        // лаунчер с набранным текстом: любые слова
        "launcher" => true,
        "clipboard" | "cheat" | "gallery" | "power" | "lock" | "bar" | "stacking" | "minimize" | "restore" | "edit" | "reload" | "quit" | "ping" | "restart" | "profile" | "walls" | "cast-hide" | "displays" | "undo" => one(&mut w),
        "notif" => w.next().is_some_and(|m| matches!(m, "dismiss" | "open" | "clear")) && one(&mut w),
        "display" => w.next().is_some_and(|m| m == "settings" || crate::displays::DMode::of(m).is_some()) && one(&mut w),
        // «dock N» и «dock N new»: N — номер программы в доке (с единицы)
        "dock" => w.next().is_some_and(|n| n.parse::<usize>().is_ok_and(|n| n >= 1)) && w.next().is_none_or(|a| a == "new") && one(&mut w),
        "caffeine" => w.next().is_none_or(|a| matches!(a, "on" | "off" | "toggle") || crate::caffeine::parse_minutes(a).is_some()) && w.next().is_none(),
        "night" => w.next().is_none_or(|a| match a {
            "on" | "off" | "toggle" | "always" | "schedule" => w.next().is_none(),
            "temp" => w.next().is_some_and(|k| k.parse::<i32>().is_ok()) && w.next().is_none(),
            _ => false,
        }),
        "settings" => w.next().is_none_or(|t| crate::settings::find(t).is_some()) && one(&mut w),
        "welcome" => w.next().is_none_or(crate::welcome::has_step) && one(&mut w),
        "popup" => w.next().is_some_and(|k| crate::popups::KINDS.contains(&k)) && one(&mut w),
        "screenshot" => w.next().is_none_or(|m| matches!(m, "area" | "window" | "screen" | "record" | "pick")) && w.next().is_none_or(|d| d.parse::<u32>().is_ok()) && one(&mut w),
        "curtain" => w.next().is_none_or(|a| matches!(a, "on" | "off" | "toggle")) && one(&mut w),
        "media" => w.next().is_some_and(|a| matches!(a, "play-pause" | "play" | "pause" | "stop" | "next" | "previous" | "player")) && one(&mut w),
        // путь к картинке (с пробелами) или пусто — пиксельные из палитры
        "wallpaper" => true,
        h => h.starts_with("update-"),
    }
}

fn send(y: &Sty, cmd: &str) -> i32 {
    if crate::ipc::send(cmd) {
        0
    } else {
        eprintln!(" {} {}", y.bad("✕"), crate::tf!("шелл не запущен (yarro run или войди в сеанс niri)", "the shell is not running (yarro run, or log into a niri session)", "o shell não está em execução (yarro run ou entre numa sessão niri)"));
        1
    }
}

fn open(y: &Sty, what: &str) -> i32 {
    let (a, b) = what.split_once(':').unwrap_or((what, ""));
    let cmd = match a {
        "launcher" | "clipboard" | "power" | "lock" | "walls" | "cheat" | "gallery" => a.to_string(),
        "settings" if b.is_empty() => "settings".into(),
        "settings" => format!("settings {b}"),
        "screenshot" => format!("screenshot {}", if b.is_empty() { "area" } else { b }).trim().to_string(),
        k if crate::popups::KINDS.contains(&k) => format!("popup {a}"),
        _ => {
            help_open(y);
            return 2;
        }
    };
    send(y, &cmd)
}

fn palette(y: &Sty, args: &[&str]) -> i32 {
    let mut s = Settings::load();
    match args.first() {
        None => {
            y.section(&crate::tf!("палитры", "palettes", "paletas"));
            let cur = s.accent_rgb();
            for p in crate::theme::PRESETS {
                let mark = if p.accent == cur { y.acc("●") } else { " ".into() };
                let name = if crate::i18n::translated() { p.id.to_string() } else { format!("{} · {}", p.id, p.name) }; // i18n-ok: preset names are Russian data
                println!("   {mark} {} {}  {}", y.swatch(p.accent), y.bold(&format!("{:<8}", p.id)), y.dim(&format!("#{:06x}  {name}", p.accent)));
            }
            if s.wall_accent {
                println!("   {} {} {}  {}", y.acc("●"), y.swatch(cur), y.bold(&format!("{:<8}", "wallpaper")), y.dim(&crate::tf!("#{:06x}  из обоев", "#{:06x}  from the wallpaper", "#{:06x}  do papel de parede", cur)));
            } else if crate::theme::PRESETS.iter().all(|p| p.accent != cur) {
                println!("   {} {} {}", y.acc("●"), y.swatch(cur), y.bold(&format!("#{cur:06x}")));
            }
            println!("\n   {}\n", y.dim(&crate::tf!("сменить: yarro palette ash  ·  свой цвет: yarro palette '#3a9fd0'  ·  из обоев: yarro palette wallpaper", "switch: yarro palette ash  ·  own colour: yarro palette '#3a9fd0'  ·  from the wallpaper: yarro palette wallpaper", "trocar: yarro palette ash  ·  cor personalizada: yarro palette '#3a9fd0'  ·  do papel de parede: yarro palette wallpaper")));
            0
        }
        Some(&"show") => {
            // палитра как она есть (#31): все цвета palette.json с именами и HEX — то, что получают
            // программы и свои шаблоны ({{имя}})
            let p = crate::config::state_dir().join("palette.json");
            let Some(m) = std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v.as_object().cloned()) else {
                eprintln!(" {} {}", y.bad("✕"), crate::tf!("палитры ещё нет: её пишет шелл", "no palette yet: the shell writes it", "ainda não há paleta: o shell a grava"));
                return 1;
            };
            y.section(&crate::tf!("палитра", "palette", "paleta"));
            for (k, v) in &m {
                let Some(h) = v.as_str().filter(|h| h.starts_with('#')) else { continue };
                let rgb = crate::theme::parse_hex(h).unwrap_or(0);
                println!("   {} {}  {}", y.swatch(rgb), y.bold(&format!("{k:<14}")), y.dim(h));
            }
            println!("\n   {}\n", y.dim(&crate::tf!("в шаблонах: {{{{имя}}}} · сохранить как тему: yarro palette export ИМЯ", "in templates: {{{{name}}}} · keep as a theme: yarro palette export NAME", "nos modelos: {{{{nome}}}} · guardar como tema: yarro palette export NOME")));
            0
        }
        Some(&"export") => crate::bundle::run(y, "theme-save", &args[1..]),
        Some(&"wallpaper") => {
            // акцент из обоев (#26): его достаёт шелл, когда перечитает настройки, и пересчитывает с каждой новой картинкой
            s.wall_accent = true;
            if crate::config::write_atomic(&crate::config::settings_path(), &s.to_json()).is_err() {
                return 1;
            }
            println!(" {} {}", y.bold("wallpaper"), y.dim(&crate::tf!("— палитра пойдёт за обоями", "— the palette follows the wallpaper", "— a paleta acompanha o papel de parede")));
            0
        }
        Some(v) => {
            if crate::theme::parse_hex(v).is_some() {
                s.accent = v.to_string();
            } else if let Some(p) = crate::theme::PRESETS.iter().find(|p| p.id == *v) {
                s.palette = p.id.into();
                s.accent.clear();
            } else {
                eprintln!(" {} {}", y.bad("✕"), crate::tf!("нет такой палитры: {} (yarro palette — список)", "no such palette: {} (yarro palette lists them)", "paleta inexistente: {} (yarro palette lista as opções)", v));
                return 2;
            }
            // выбрана руками: обои больше не перекрашивают
            s.wall_accent = false;
            if crate::config::write_atomic(&crate::config::settings_path(), &s.to_json()).is_err() {
                return 1;
            }
            println!(" {} {} {}", y.swatch(s.accent_rgb()), y.bold(v), y.dim(&crate::tf!("— шелл перекрасит всё сам", "— the shell recolours everything itself", "— o shell recolore tudo automaticamente")));
            0
        }
    }
}

/// do two version strings name the same release? «3.3.0» and «v3.3.0» do; «3.3.0-yarro.1» is a build of 3.3.0; «3.2.2» is not
pub fn same_release(found: &str, expected: &str) -> bool {
    let core = |v: &str| v.trim().trim_start_matches('v').split(['-', '+', ' ']).next().unwrap_or("").to_string();
    let f = core(found);
    !f.is_empty() && f == core(expected)
}

fn version(y: &Sty) -> i32 {
    let st = crate::update::installed();
    let out = |c: &str| std::process::Command::new(c).arg("--version").output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    banner(y);
    println!();
    let row = |k: &str, v: String| println!("   {}{}", y.dim(&format!("{k:<14}")), v);
    let commit: String = st.commit.chars().take(8).collect();
    row("yarro", yarro_px::brand::VERSION.into());
    row("yarro base", format!("{}{}", if st.version.is_empty() { env!("CARGO_PKG_VERSION") } else { &st.version }, if commit.is_empty() { String::new() } else { format!("  {}", y.dim(&commit)) }));
    row("yarrod", env!("CARGO_PKG_VERSION").into());
    for b in ["xcy-files", "xcy-view", "xcy-play", "xcy-shot", "yarro-agents", "xcy-login"] {
        // каждое из них ставится по выбору (компоненты установщика): нет — не беда
        let found = out(b).map(|v| v.split_whitespace().last().unwrap_or("").to_string());
        row(b, match found {
            // a component of another release than the shell is a half-finished update: say so, with the way out
            Some(v) if !same_release(&v, env!("CARGO_PKG_VERSION")) => format!("{v}  {}", y.warn(&crate::tf!("не та версия: yarro update", "not this release: yarro update", "não é esta versão: yarro update"))),
            Some(v) => v,
            None => y.dim(&crate::tf!("не установлен", "not installed", "não instalado")),
        });
    }
    row("niri", out("niri").unwrap_or_else(|| y.warn(&crate::tf!("не найден", "not found", "não encontrado"))));
    row(&crate::tf!("канал", "channel", "canal"), Settings::load().update_channel);
    row(&crate::tf!("источник", "source", "origem"), crate::update::short_repo(&st.repo));
    println!();
    0
}

fn status(y: &Sty) -> i32 {
    banner(y);
    crate::doctor::status(y);
    println!();
    0
}

fn restart(y: &Sty, force: bool) -> i32 {
    if !force && crate::niri::game_focused() {
        eprintln!(" {} {}", y.warn("!"), crate::tf!("в фокусе игра — не перезапускаю (yarro restart --force)", "a game has focus: not restarting (yarro restart --force)", "um jogo está em foco: sem reiniciar (yarro restart --force)"));
        return 3;
    }
    send(y, "restart")
}

fn update(y: &Sty, args: &[&str]) -> i32 {
    if !crate::update::enabled() {
        eprintln!("{}", crate::update::managed_message());
        return 1;
    }
    let set = Settings::load();
    let notify = args.contains(&"--notify");
    let raw = args;
    let args: Vec<&str> = args.iter().copied().filter(|a| !a.starts_with('-')).collect();
    match args.first().copied().unwrap_or("check") {
        "check" => {
            println!(" {} {}", y.acc("▪"), crate::tf!("проверяю {}…", "checking {}…", "verificando {}…", crate::update::short_repo(&crate::update::installed().repo)));
            let i = crate::update::check(&set);
            let _ = crate::ipc::send("update-reload");
            if !i.err.is_empty() {
                eprintln!(" {} {}", y.bad("✕"), i.err);
                return 1;
            }
            if i.reference.is_empty() {
                println!(" {} {}", y.ok("✓"), crate::tf!("выпусков ещё нет; всё новое в main: yarro config set updateChannel main", "no releases yet; everything new on main: yarro config set updateChannel main", "ainda sem versões publicadas; novidades na main: yarro config set updateChannel main"));
                return 0;
            }
            if !i.available {
                println!(" {} {}", y.ok("✓"), crate::tf!("всё свежее ({})", "up to date ({})", "atualizado ({})", i.latest));
                return 0;
            }
            println!(" {} {}  {}", y.head(&crate::tf!("доступно {}", "{} is available", "{} está disponível", i.latest)), y.dim(&i.reference), crate::update::sig_text(&i.sig));
            for n in i.notes() {
                println!("   {} {}", y.acc("·"), n);
            }
            if !i.sig_ok(&set.update_verify) {
                println!(" {} {}", y.warn("!"), crate::tf!("подпись не проходит правило «{}» — ставить не буду", "the signature fails the «{}» rule: it will not be installed", "a assinatura não atende à regra «{}»: não será instalado", set.update_verify));
            } else {
                println!("\n   {}", y.dim(&crate::tf!("поставить: yarro update apply", "install: yarro update apply", "instalar: yarro update apply")));
            }
            0
        }
        "apply" => {
            // --force: поставить, даже если подпись не проходит правило (человек уверен); остальные проверки остаются
            let force = args.contains(&"--force");
            // из терминала сначала предупреждение и подтверждение словом: это не «Enter, Enter»
            if force && !notify && !args.contains(&"-y") && std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                eprintln!(" {} {}", y.warn("!"), crate::tf!("--force ставит выпуск, даже если подпись не прошла проверку. Подлинность не подтверждена; решение запишется в {}.", "--force installs a release even if its signature failed the check. Its authenticity is not confirmed; the decision is recorded in {}.", "--force instala uma versão mesmo se a assinatura falhou. A autenticidade não está confirmada; a decisão é registrada em {}.", yarro_px::paths::pretty(&crate::upinstall::overrides_path())));
                eprint!("   {} ", crate::tf!("напиши INSTALL, чтобы продолжить:", "type INSTALL to continue:", "digite INSTALL para continuar:"));
                let mut line = String::new();
                let _ = std::io::stdin().read_line(&mut line);
                if line.trim() != "INSTALL" {
                    eprintln!(" {}", crate::tf!("отменено", "cancelled", "cancelado"));
                    return 1;
                }
            }
            // копия настроек человека перед каждым обновлением yarro (UPR: настройки уже терялись 2026-12-03/04);
            // вернуть — yarrod config snapshots, затем config restore НОМЕР
            crate::cfgsnap::take("before_update");
            let r = crate::update::apply(&set, force);
            let (ok, text) = match &r {
                Ok(t) => (true, t.clone()),
                Err(e) => (false, e.clone()),
            };
            if notify {
                let _ = crate::ipc::send(&format!("update-done {} {text}", if ok { "ok" } else { "fail" }));
            }
            if ok {
                // шелл перезапустил установщик (или подождёт игру)
                println!(" {} {text}", y.ok("✓"));
                0
            } else {
                eprintln!(" {} {text}", y.bad("✕"));
                1
            }
        }
        "rollback" => match crate::update::rollback() {
            Ok(t) => {
                if notify {
                    let _ = crate::ipc::send(&format!("update-done ok {t}"));
                }
                println!(" {} {t}", y.ok("✓"));
                0
            }
            Err(e) => {
                if notify {
                    let _ = crate::ipc::send(&format!("update-done fail {e}"));
                }
                eprintln!(" {} {e}", y.bad("✕"));
                1
            }
        },
        "snapshots" => {
            y.section(&crate::tf!("точки отката", "rollback points", "pontos de restauração"));
            let list = crate::update::snapshots();
            for (i, (d, v)) in list.iter().enumerate() {
                let name = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                println!("   {} {}", y.acc(&format!("{name:<18}")), y.dim(&if i == 0 { format!("{v} · yarro update rollback") } else { v.clone() }));
            }
            if list.is_empty() {
                println!("   {}", y.dim(&crate::tf!("пока нет: точка появляется перед обновлением", "none yet: one is made before an update", "ainda nenhum: um é criado antes de atualizar")));
            }
            println!();
            0
        }
        "list" => {
            let i = crate::update::check(&set);
            if !i.err.is_empty() {
                eprintln!(" {} {}", y.bad("✕"), i.err);
                return 1;
            }
            let cur = crate::update::installed().version;
            y.section(&crate::tf!("выпуски", "releases", "versões"));
            if let Some(p) = crate::update::prev_version() {
                println!("   {} {}", y.acc(&format!("{:<10}", "previous")), y.dim(&crate::tf!("сборка до последнего обновления ({}) · yarro update rollback", "the build before the last update ({}) · yarro update rollback", "a compilação anterior à última atualização ({}) · yarro update rollback", p)));
            }
            for r in &i.releases {
                let mark = if r.version == cur { y.ok(&crate::tf!("стоит", "installed", "instalado")) } else if r.sig.starts_with("good:") || r.sig == "nokeys" || r.sig == "off" { y.dim(&format!("yarro update to {}", r.version)) } else { y.bad(&crate::tf!("не ставится", "will not install", "não será instalado")) };
                println!("   {:<10} {}  {}", r.tag, crate::update::sig_text(&r.sig), mark);
            }
            if i.releases.is_empty() {
                println!("   {}", y.dim(&crate::tf!("выпусков ещё нет", "no releases yet", "ainda sem versões publicadas")));
            }
            println!();
            0
        }
        "to" => {
            let Some(want) = args.get(1) else {
                eprintln!(" {} {}", y.bad("✕"), crate::tf!("какую версию? yarro update list", "which version? yarro update list", "qual versão? yarro update list"));
                return 2;
            };
            let r = crate::update::install_tag(&set, want, args.contains(&"--force"));
            let (ok, text) = match &r {
                Ok(t) => (true, t.clone()),
                Err(e) => (false, e.clone()),
            };
            if notify {
                let _ = crate::ipc::send(&format!("update-done {} {text}", if ok { "ok" } else { "fail" }));
            }
            if ok {
                println!(" {} {text}", y.ok("✓"));
                0
            } else {
                eprintln!(" {} {text}", y.bad("✕"));
                1
            }
        }
        "status" => {
            let st = crate::update::installed();
            y.section(&crate::tf!("установлено", "installed", "instalado"));
            let row = |k: &str, v: &str| println!("   {}{}", y.dim(&format!("{k:<14}")), v);
            row(&crate::tf!("версия", "version", "versão"), if st.version.is_empty() { "?" } else { &st.version });
            row(&crate::tf!("коммит", "commit", "commit"), &format!("{}{}", st.commit, if st.dirty { crate::tf!(" (с правками)", " (with local edits)", " (com alterações locais)") } else { String::new() }));
            row(&crate::tf!("источник", "source", "origem"), if st.repo.is_empty() { crate::update::REPO } else { &st.repo });
            row(&crate::tf!("канал", "channel", "canal"), &set.update_channel);
            row(&crate::tf!("подписи", "signatures", "assinaturas"), &set.update_verify);
            row(&crate::tf!("клон", "clone", "clonar"), &crate::update::clone_dir().display().to_string());
            row(&crate::tf!("части", "components", "componentes"), &st.components);
            println!();
            0
        }
        "log" => match update_log(&crate::update::log_path()) {
            Ok(Some(t)) => {
                print!("{t}");
                0
            }
            Ok(None) => {
                println!("{}", crate::tf!("обновлений ещё не было", "no update yet", "ainda sem atualização"));
                0
            }
            // журнал есть, но не читается (права, не UTF-8, диск): это не «обновлений не было»
            Err(e) => {
                eprintln!("{}: {e}", crate::update::log_path().display());
                1
            }
        },
        "need" => crate::need::cli(y, raw),
        "stamp" => {
            // установщик и tools/deploy.sh: `update stamp DIR [--components "core apps …"]`
            let all: Vec<String> = std::env::args().collect();
            let dir = args.get(1).map(std::path::PathBuf::from).unwrap_or_else(|| ".".into());
            let comp = all.iter().position(|a| a == "--components").and_then(|i| all.get(i + 1)).cloned().unwrap_or_default();
            match crate::update::stamp(&dir, &comp) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        _ => {
            help_update(y);
            2
        }
    }
}

/// журнал обновлений: None — только когда файла нет; любая другая ошибка чтения — ошибка
fn update_log(path: &std::path::Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// разбор команды; as_yarro — вызвали как `yarro` (без команды — справка, а не запуск шелла)
pub fn run(args: &[String], me: &str) -> i32 {
    // перекраска — отдельная работа: настройки разбирает сама, справка и цвета ей не нужны
    if args.first().map(String::as_str) == Some("recolor") {
        return crate::recolor::run(&args[1..]);
    }
    let set = Settings::load();
    crate::i18n::set(&set.lang);
    let y = Sty::new(&set);
    let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    // `… | head` не должен падать с паникой
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    match a.first().copied() {
        None | Some("help") | Some("-h") | Some("--help") => {
            match a.get(1).copied() {
                Some("msg") => help_msg(&y),
                Some("open") => help_open(&y),
                Some("update") => help_update(&y),
                Some("config") | Some("binds") => {
                    let _ = crate::cli::config(&["help".to_string()]);
                }
                _ => help(&y, me),
            }
            0
        }
        Some("run") => {
            crate::app::run();
            0
        }
        // запись автозапуска из пакета (/etc/xdg/autostart): первый вход, когда конфиг niri шелл ещё
        // не запускает. Подключённый конфиг запускает его сам — в цикле, который переживёт падение
        Some("autostart") => {
            if !crate::niricfg::status().connected {
                crate::app::run();
            }
            0
        }
        Some("--version") | Some("-V") => {
            println!("yarrod {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Some("version") => version(&y),
        Some("msg") => {
            let cmd = a[1..].join(" ");
            if cmd.is_empty() {
                help_msg(&y);
                return 2;
            }
            if !msg_ok(&cmd) {
                eprintln!(" {} {}", y.bad("✕"), crate::tf!("шелл не знает такой команды: {} (yarro help msg)", "the shell has no such command: {} (yarro help msg)", "o shell não tem esse comando: {} (yarro help msg)", cmd));
                return 2;
            }
            let rc = send(&y, &cmd);
            // проверка «жив ли шелл» (#27): ответ словом, а не тишиной
            if rc == 0 && cmd == "ping" {
                println!("pong");
            }
            rc
        }
        Some("open") => match a.get(1) {
            Some(w) => open(&y, w),
            None => {
                help_open(&y);
                2
            }
        },
        // ночной свет из терминала или с клавиши: yarro night [on|off|toggle|always|schedule|temp K]
        Some("night") => {
            let cmd = if a.len() == 1 { "night".to_string() } else { format!("night {}", a[1..].join(" ")) };
            if !msg_ok(&cmd) {
                eprintln!(" {} yarro night [on|off|toggle|always|schedule|temp 2500-6000]", y.bad("✕"));
                return 2;
            }
            send(&y, &cmd)
        }
        // кофе: не гасить экран и не засыпать — yarro caffeine [on|off|toggle|МИНУТЫ|Nh]
        Some("caffeine") => {
            let cmd = if a.len() == 1 { "caffeine".to_string() } else { format!("caffeine {}", a[1..].join(" ")) };
            if !msg_ok(&cmd) {
                eprintln!(" {} yarro caffeine [on|off|toggle|{}|Nh]", y.bad("✕"), crate::tf!("МИНУТЫ", "MINUTES", "MINUTOS"));
                return 2;
            }
            send(&y, &cmd)
        }
        Some("restart") => restart(&y, a.contains(&"--force")),
        Some("status") => status(&y),
        Some("health") => crate::health::cli(&a[1..]),
        Some("resilience") => crate::resilience::cli(&a[1..]),
        Some("doctor") if a.get(1) == Some(&"games") => crate::gameboost::doctor(&y),
        Some("doctor") if a.contains(&"--json") => crate::doctor::run_json(&y),
        Some("doctor") => crate::doctor::run(&y),
        Some("report") => crate::report::run(&y, &a[1..]),
        // первая настройка — окно самого шелла: язык, вид, бар, клавиши, niri, модули
        Some("setup") => send(&y, &a.get(1).map_or("welcome".to_string(), |s| format!("welcome {s}"))),
        // распознавание живёт в модуле xcy-shot
        Some("ocr") => match std::process::Command::new("xcy-shot").arg("ocr").args(&a[1..]).status() {
            Ok(s) => s.code().unwrap_or(1),
            Err(_) => {
                eprintln!(" {} {}", y.bad("✕"), crate::tf!("нужен модуль xcy-shot", "the xcy-shot module is needed", "o módulo xcy-shot é necessário"));
                1
            }
        },
        Some("theme") => match a.get(1) {
            Some(&w @ ("export" | "import" | "save" | "list" | "apply" | "remove")) => crate::bundle::run(&y, &format!("theme-{w}"), &a[2..]),
            _ => crate::bundle::run(&y, "", &[]),
        },
        Some("templates") => crate::restyle::cli(&y, &a[1..]),
        Some("scripts") => crate::scriptlib::cli(&y, &a[1..]),
        // реестр интеграций: что нашлось в манифестах и что в них не так (integrations.rs)
        Some("integrations") if matches!(a.get(1).copied(), None | Some("check") | Some("list")) => crate::integrations::check_cli(),
        Some("icons") => crate::iconsets::cli(&y, false, &a[1..]),
        Some("cursor") => crate::iconsets::cli(&y, true, &a[1..]),
        Some("export") => crate::bundle::run(&y, "export", &a[1..]),
        Some("import") => crate::bundle::run(&y, "import", &a[1..]),
        Some("clean") => crate::clean::run(&y, &a[1..]),
        Some("login") => crate::login::cli(&a[1..]),
        Some("palette") => palette(&y, &a[1..]),
        Some("wallpaper") => {
            // шелл живёт в другой папке: путь — абсолютный
            let p = a[1..].join(" ");
            let p = if p.is_empty() { p } else { std::fs::canonicalize(&p).map(|x| x.display().to_string()).unwrap_or(p) };
            send(&y, format!("wallpaper {p}").trim())
        }
        Some("update") => update(&y, &a[1..]),
        Some("shot") => crate::shot::run(&args[1..]),
        Some("config") => crate::cli::config(&args[1..]),
        Some("binds") => crate::cli::binds(&args[1..]),
        Some("niri") => crate::niricfg::cli(&y, &a[1..]),
        Some("design") => crate::widgetlib::cli(&a[1..]),
        Some("bar-design") => crate::barlib::cli(&a[1..]),
        Some("session") => crate::svcunits::cli(&y, &a[1..]),
        Some(c) => {
            eprintln!(" {} {}", y.bad("✕"), crate::tf!("нет такой команды: {} (yarro help)", "no such command: {} (yarro help)", "comando inexistente: {} (yarro help)", c));
            2
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn msg_commands() {
        for ok in ["launcher", "popup cal", "popup media", "screenshot window 3", "screenshot", "settings keys", "dock 3", "dock 1 new", "wallpaper /a b.png", "wallpaper", "curtain on", "update-progress 1/3 x", "night", "launcher ?keys", "launcher /a b"] {
            assert!(super::msg_ok(ok), "{ok}");
        }
        for bad in ["cal", "popup foo", "screenshot win", "settings nope", "clipboard now", "curtain maybe", "dock", "dock 0", "dock x", "dock 2 old", ""] {
            assert!(!super::msg_ok(bad), "{bad}");
        }
        // каждая команда, что вешается на клавиши, шеллу понятна
        for b in crate::keys::BINDS {
            if let Some(i) = b.act.find("\"msg\"") {
                let cmd: Vec<&str> = b.act[i + 5..].split('"').filter(|s| !s.trim().is_empty() && s.trim() != ";").collect();
                let cmd = cmd.join(" ");
                assert!(super::msg_ok(cmd.trim_end_matches(';').trim()), "{}: {cmd}", b.id);
            }
        }
    }
}


#[cfg(test)]
mod update_log_tests {
    use super::update_log;

    /// SPEC-050206: an unreadable log was reported as "no update yet"
    #[test]
    fn only_a_missing_log_means_no_update_yet() {
        let dir = std::env::temp_dir().join(format!("yarro-update-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(update_log(&dir.join("absent.log")).unwrap(), None);
        let log = dir.join("update.log");
        std::fs::write(&log, "updated\n").unwrap();
        assert_eq!(update_log(&log).unwrap().as_deref(), Some("updated\n"));
        // a directory in the log's place stands for any read error: it must not read as "no update"
        assert!(update_log(&dir).is_err());
        std::fs::write(&log, [0xff, 0xfe]).unwrap();
        assert!(update_log(&log).is_err(), "a log that is not UTF-8 is an error, not missing");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod version_tests {
    use super::same_release;

    #[test]
    fn one_release_has_one_number() {
        assert!(same_release("3.3.0", "3.3.0"));
        assert!(same_release("v3.3.0", "3.3.0"));
        assert!(same_release("3.3.0-yarro.1", "3.3.0"));
        assert!(!same_release("3.2.2", "3.3.0"));
        assert!(!same_release("", "3.3.0"));
        assert!(!same_release("3.3", "3.3.0"));
    }
}
