// Обновления: проверка, установка и откат — из настроек (вкладка «обновления») и из терминала
// (`yarro update`). Источник — свой клон репозитория в ~/.local/share/yarro/src (не рабочая
// копия разработчика): git fetch, выпуск = самый новый тег vX.Y.Z (канал «main» — вершина
// ветки). Подпись выпуска проверяется ключами keys/allowed_signers из УЖЕ установленной версии
// (доверие с первой установки): подменённый на сервере тег без ключа автора не встанет.
// Ставит install.sh --update (сборка из исходников, без sudo, настройки не трогает), прежние
// бинари — в ~/.local/lib/yarro/prev для отката. Что установлено — ~/.local/state/yarro/install.json.

pub use crate::upinstall::*;
pub use crate::updtab::short_repo;
use crate::app::{App, Msg, SKind};
use crate::config::Settings;
use crate::ui::Act;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// ключи подписи выпусков (формат ssh allowed_signers) в дереве репозитория
pub const KEYS: &str = "keys/allowed_signers";
/// те же ключи, вшитые при сборке: им установленная версия и доверяет. От клона обновлений это не
/// зависит: его история приходит с сервера, а ключи должны быть теми, с которыми программа поставлена
const BUILT_KEYS: &str = include_str!("../../keys/allowed_signers");

/// в файле есть хоть один ключ (не пусто и не одни комментарии)
fn has_keys(t: &str) -> bool {
    t.lines().any(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
}

/// чем проверять выпуски: ключами этого бинаря; собран без ключей (форк, дерево до первого ключа) —
/// теми, что даёт клон (from_clone)
fn trusted_keys(built: &str, from_clone: impl FnOnce() -> String) -> String {
    if has_keys(built) {
        built.to_string()
    } else {
        from_clone()
    }
}

/// тег выпуска полным именем: голое «v3.0.0» подходит и одноимённой ветке, и git выбирает между
/// ними по-разному (rev-parse берёт тег, checkout — ветку)
pub(crate) fn tag_ref(tag: &str) -> String {
    format!("refs/tags/{tag}")
}
/// откуда ставит установщик по умолчанию; свой адрес — updateRepo
pub const REPO: &str = "https://github.com/xcyOS/yarro.git";
const NOTE_ID: u32 = 9_400_001;

/// обновлять и ставить модули может сам yarro: нет, если его поставил пакетный менеджер. Сборка из
/// исходников узнаёт об этом по feature `package-managed`, готовые бинари в пакете (одни и те же для
/// всех дистрибутивов) — по файлу-метке, который кладёт пакет: <префикс>/share/yarro/package-managed
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let exe = yarro_px::paths::self_exe();
        !cfg!(feature = "package-managed") && !exe.parent().and_then(|d| d.parent()).is_some_and(|p| p.join("share/yarro/package-managed").exists())
    })
}

pub fn managed_message() -> String {
    crate::tf!("Обновлениями управляет пакетный менеджер.", "Updates are managed by your package manager.", "As atualizações são gerenciadas pelo seu gerenciador de pacotes.")
}

pub(crate) fn require_enabled() -> Result<(), String> {
    if enabled() { Ok(()) } else { Err(managed_message()) }
}

/// что установлено: пишет `yarrod update stamp` (установщик, tools/deploy.sh)
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Stamp {
    pub version: String,
    pub commit: String,
    /// собрано из дерева с несохранёнными правками
    pub dirty: bool,
    pub repo: String,
    pub components: String,
    pub date: u64,
}

/// результат проверки; последний хранится в ~/.local/state/yarro/update.json
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Info {
    /// версия выпуска (2.1.0) или короткий коммит (канал main)
    pub latest: String,
    /// тег или origin/main
    pub reference: String,
    pub target: String,
    pub available: bool,
    /// что нового по-английски (CHANGELOG.md) и по-русски (CHANGELOG.ru.md): оба сразу, чтобы смена
    /// языка интерфейса не ждала следующей проверки; показывать — `notes()`
    pub notes: Vec<String>,
    pub notes_ru: Vec<String>,
    /// good:<кто> | unsigned | bad | nokeys | off
    pub sig: String,
    pub err: String,
    pub at: u64,
    /// последние выпуски (новые первыми) — на что можно перейти из вкладки и `yarro update to`
    pub releases: Vec<Rel>,
}

impl Info {
    /// что нового на языке интерфейса (старый update.json без русских строк — по-английски)
    pub fn notes(&self) -> &[String] {
        if crate::i18n::translated() || self.notes_ru.is_empty() {
            &self.notes
        } else {
            &self.notes_ru
        }
    }
}

/// выпуск: тег, версия, подпись (как Info::sig), дата тега
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Rel {
    pub tag: String,
    pub version: String,
    pub sig: String,
    pub date: u64,
}

impl Info {
    /// можно ставить: подпись по правилам updateVerify
    pub fn sig_ok(&self, policy: &str) -> bool {
        match policy {
            "off" => true,
            "require" => self.sig.starts_with("good:"),
            // auto: ключей ещё нет — как при первой установке; ключи есть — только подписанное
            _ => self.sig.starts_with("good:") || self.sig == "nokeys" || self.sig == "off",
        }
    }
}

/// состояние для вкладки
#[derive(Default)]
pub struct Upd {
    pub stamp: Stamp,
    pub info: Option<Info>,
    pub checking: bool,
    /// идёт установка: последний шаг
    pub busy: Option<String>,
    /// чем кончилась установка: (успех, текст)
    pub done: Option<(bool, String)>,
    pub rollback: bool,
    /// хвост update.log для консоли вкладки и размер файла, по которому он прочитан
    pub log: Vec<String>,
    pub log_len: u64,
    /// открыт выбор версии для отката и что выбрано («prev» или X.Y.Z); ставится только кнопкой
    /// «поставить», так что случайный щелчок по «откатить» ничего не меняет
    pub pick: bool,
    pub sel: String,
    /// пакеты, которых не хватает выбранным частям (need.rs)
    pub need: Option<crate::need::Need>,
    /// что нашлось о проблемах с этой версией (stability.rs) и идёт ли проверка
    pub report: Option<crate::stability::Report>,
    pub reporting: bool,
    /// «поставить всё равно» нажато один раз: второе нажатие ставит
    pub confirm_force: bool,
}

impl Upd {
    pub fn load() -> Upd {
        let (log, log_len) = log_tail();
        Upd { stamp: installed(), info: last(), rollback: can_rollback(), log, log_len, need: crate::need::load(), report: crate::stability::load(), ..Default::default() }
    }
    /// для `yarrod shot settings:updates[-new|-busy]`
    pub fn mock(what: &str) -> Upd {
        let stamp = Stamp { version: "2.0.0".into(), commit: "24da2407c0ffee00".into(), repo: REPO.into(), ..Default::default() };
        let mut u = Upd { stamp, rollback: true, ..Default::default() };
        let mut i = Info { latest: "2.0.0".into(), reference: "v2.0.0".into(), sig: "good:trendorin".into(), at: now() - 600, ..Default::default() };
        if what != "updates" {
            i.latest = "2.1.0".into();
            i.reference = "v2.1.0".into();
            i.available = true;
            i.notes = vec!["yarro: one command for the whole desktop".into(), "settings: updates and services tabs".into(), "shell: notification images are size-checked".into()];
        }
        if what == "updates-report" {
            u.report = Some(crate::stability::Report { version: "2.1.0".into(), at: now() - 300, open: vec![(12, "Bar is blank after resume on some laptops".into())], closed: 3, newer: "2.1.1".into(), answered: 3, ..Default::default() });
        }
        if what == "updates-unsigned" || what == "updates-main-unsigned" {
            i.sig = "unsigned".into();
            u.confirm_force = false;
        }
        if what == "updates-busy" || what == "updates-main-busy" {
            u.busy = Some("[3/8] shell: build from source".into());
            u.log = ["▪ checking what is new", "▪ switching to v2.1.0", "▪ build and install (a few minutes)", "▪ [1/8] update from ~/.local/share/yarro/src", "✓ update from ~/.local/share/yarro/src 0s", "▪ [2/8] packages", "✓ packages 3s", "▪ [3/8] shell: build from source", "Compiling yarro-px v2.1.0", "Compiling xcy-files v2.1.0", "Compiling yarrod v2.1.0"]
                .iter()
                .map(|s| s.to_string())
                .collect();
        }
        if what == "updates-need" {
            // вышла версия с новыми функциями, а пакетов к ним нет: кнопка «поставить»
            i.available = false;
            u.need = Some(crate::need::Need { pm: "pacman".into(), pkgs: vec!["wlsunset".into(), "tesseract".into(), "tesseract-data-eng".into(), "zbar".into()], login: Some("/home/you/.local/share/yarro/src/tools/greet-install.sh".into()) });
        }
        if what == "updates-pick" {
            // выбор версии: прошлой сборки в образце нет, три выпуска, один не подписан
            u.pick = true;
            u.sel = "2.1.0".into();
            i.available = false;
            i.releases = vec![
                Rel { tag: "v2.1.0".into(), version: "2.1.0".into(), sig: "good:trendorin".into(), date: 1_793_721_454 },
                Rel { tag: "v2.0.0".into(), version: "2.0.0".into(), sig: "good:trendorin".into(), date: 1_793_721_346 },
                Rel { tag: "v1.9.0".into(), version: "1.9.0".into(), sig: "unsigned".into(), date: 1_793_600_000 },
            ];
        }
        u.info = Some(i);
        u
    }
}

// ── файлы ───────────────────────────────────────────────────────────────────
pub(crate) fn now() -> u64 {
    crate::clock::unix_now()
}
pub fn stamp_path() -> PathBuf {
    crate::config::state_dir().join("install.json")
}
pub(crate) fn info_path() -> PathBuf {
    crate::config::state_dir().join("update.json")
}
pub fn clone_dir() -> PathBuf {
    crate::config::data_dir().join("yarro/src")
}
pub(crate) fn bin_dir() -> PathBuf {
    crate::config::home().join(".local/bin")
}
pub(crate) fn prev_dir() -> PathBuf {
    crate::config::home().join(".local/lib/yarro/prev")
}
pub fn log_path() -> PathBuf {
    yarro_px::paths::cache_dir().join("yarro/update.log")
}
pub fn installed() -> Stamp {
    std::fs::read_to_string(stamp_path()).map(|t| yarro_px::paths::lenient_json(&t)).unwrap_or_default()
}
/// последняя проверка; то, что она нашла и что уже установлено, — не «доступно»
pub fn last() -> Option<Info> {
    let mut i: Info = std::fs::read_to_string(info_path()).ok().map(|t| yarro_px::paths::lenient_json(&t))?;
    if i.target == installed().commit {
        i.available = false;
    }
    Some(i)
}
pub(crate) fn save_json<T: Serialize>(p: &Path, v: &T) {
    if let Ok(j) = serde_json::to_string_pretty(v) {
        let _ = crate::config::write_atomic(p, &(j + "\n"));
    }
}

// ── git ─────────────────────────────────────────────────────────────────────
/// git без вопросов: приватный репозиторий без ключей — ошибка сразу, а не ожидание пароля;
/// медленная сеть обрывается (20 с меньше 1 КБ/с)
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    git_run(dir, args).map_err(|full| full.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("git failed").trim().to_string())
}

/// то же, но при ошибке отдаёт весь stderr (из последней строки git не всегда понятно, что случилось)
pub(crate) fn git_run(dir: &Path, args: &[&str]) -> Result<String, String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=20", "-c", "core.hooksPath=/dev/null"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| crate::tf!("нет git: {e}", "git not found: {e}", "git não encontrado: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
    } else {
        let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
        Err(if err.is_empty() { "git failed".to_string() } else { err })
    }
}

/// понятная причина вместо последней строки git
pub(crate) fn explain(e: String) -> String {
    let l = e.to_lowercase();
    if l.contains("could not read username") || l.contains("authentication") || l.contains("repository not found") || (l.contains("repository") && l.contains("not found")) || l.contains("403") {
        crate::tf!("нет доступа к репозиторию (приватный? gh auth login)", "no access to the repository (private? gh auth login)", "sem acesso ao repositório (privado? gh auth login)")
    } else if l.contains("could not resolve host") || l.contains("timed out") || l.contains("unable to access") || l.contains("operation too slow") {
        crate::tf!("нет сети или сервер недоступен", "no network or the server is unreachable", "sem rede ou servidor inacessível")
    } else {
        e
    }
}

/// причина отказа `git fetch` тегов: переписанный на сервере выпуск (это может быть подмена) отличается от сети и доступа
pub(crate) fn explain_fetch(stderr: &str) -> String {
    if let Some(l) = stderr.lines().find(|l| l.contains("[rejected]") || l.contains("would clobber existing tag")) {
        // " ! [rejected]        v3.2.0     -> v3.2.0  (would clobber existing tag)"
        let name = l.split_whitespace().skip_while(|w| *w != "[rejected]").nth(1).unwrap_or("?");
        return crate::tf!(
            "выпуск {} изменили на сервере после того, как он был получен: не принимаю (переписанный выпуск может быть подменой); подробности: yarro update log",
            "the release {} was changed on the server after it was received here: not accepting it (a rewritten release can be an attack); details: yarro update log",
            "a versão {} foi alterada no servidor depois de recebida aqui: não aceito (uma versão reescrita pode ser um ataque); detalhes: yarro update log",
            name
        );
    }
    explain(stderr.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("git failed").trim().to_string())
}

/// получить главную ветку и теги выпусков `v*`, и только их: чужой тег (счётчик установок `installs`, любой, что сдвинули на
/// сервере) ничего не ломает. Теги выпусков берутся БЕЗ принуждения, как и раньше: переписанный на сервере выпуск не заменит
/// уже виденный, а скажет об этом отдельной ошибкой
pub(crate) fn fetch_release_refs(dir: &Path) -> Result<(), String> {
    git_run(dir, &["fetch", "--no-tags", "--prune", "origin", "+refs/heads/main:refs/remotes/origin/main"]).map_err(|e| explain_fetch(&e))?;
    git_run(dir, &["fetch", "--no-tags", "origin", "refs/tags/v*:refs/tags/v*"]).map_err(|e| explain_fetch(&e))?;
    Ok(())
}

/// свой клон: нет — клонируем (история без файлов, они придут при переходе на версию)
pub(crate) fn ensure_clone(set: &Settings, st: &Stamp) -> Result<PathBuf, String> {
    let dir = clone_dir();
    let url = [set.update_repo.as_str(), st.repo.as_str(), REPO].into_iter().find(|u| !u.is_empty()).unwrap_or(REPO).to_string();
    if !dir.join(".git").exists() {
        if let Some(p) = dir.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let d = dir.to_string_lossy().to_string();
        git(Path::new("/"), &["clone", "-q", "--filter=blob:none", "--", &url, &d]).map_err(explain)?;
    } else {
        if git(&dir, &["remote", "get-url", "origin"]).map(|u| u != url).unwrap_or(true) {
            git(&dir, &["remote", "set-url", "origin", &url])?;
        }
        // установщик клонировал с --depth 1: для сравнения версий нужна история
        if git(&dir, &["rev-parse", "--is-shallow-repository"]).map(|s| s == "true").unwrap_or(false) {
            git(&dir, &["fetch", "-q", "--no-tags", "--unshallow", "--filter=blob:none", "origin"]).map_err(explain)?;
        }
    }
    Ok(dir)
}

/// перейти клоном dir на коммит target. checkout частичного клона сперва стирает файлы, которых нет в
/// цели, и только потом качает новые: оборвалась сеть или процесс убит — HEAD прежний, дерево разобрано
/// наполовину, и каждое следующее обновление видело в нём «правки» (так застревали на 2.7.0 → 3.0.0).
/// Метка в .git на время перехода: неудачный переход возвращается к HEAD сразу, оборванный — в следующий раз
pub(crate) fn checkout(dir: &Path, target: &str) -> Result<(), String> {
    let mark = checkout_mark(dir);
    let _ = std::fs::write(&mark, target);
    let r = git(dir, &["-c", "advice.detachedHead=false", "checkout", "-q", "--detach", target]);
    if r.is_ok() {
        let _ = std::fs::remove_file(&mark);
    } else {
        checkout_undo(dir);
    }
    r.map(|_| ())
}

/// остатки оборванного checkout: файлы и индекс снова как в HEAD (файлы прежней версии уже в клоне).
/// Только по метке: её ставит checkout над чистым деревом, так что правки человека не стираются.
/// Убитый git мог оставить index.lock: при метке это его замок, сам git уже не работает
pub(crate) fn checkout_undo(dir: &Path) {
    let mark = checkout_mark(dir);
    if !mark.exists() {
        return;
    }
    let _ = std::fs::remove_file(dir.join(".git/index.lock"));
    if git(dir, &["reset", "-q", "--hard"]).is_ok() {
        let _ = std::fs::remove_file(&mark);
    }
}

fn checkout_mark(dir: &Path) -> PathBuf {
    dir.join(".git/yarro-checkout")
}

pub(crate) fn has_commit(dir: &Path, c: &str) -> bool {
    !c.is_empty() && git(dir, &["cat-file", "-e", &format!("{c}^{{commit}}")]).is_ok()
}

/// «2.10.0» > «2.9.1»: по числам
pub(crate) fn ver(s: &str) -> Vec<u64> {
    s.trim_start_matches('v').split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).map(|x| x.parse().unwrap_or(0)).collect()
}

/// проверить, что нового (сеть, git): из нити или из терминала
pub fn check(set: &Settings) -> Info {
    if !enabled() {
        return Info { err: managed_message(), ..Default::default() };
    }
    let mut i = Info { at: now(), ..Default::default() };
    if let Err(e) = check_into(set, &mut i) {
        i.err = e;
    }
    save_json(&info_path(), &i);
    i
}

pub(crate) fn check_into(set: &Settings, i: &mut Info) -> Result<(), String> {
    require_enabled()?;
    let st = installed();
    let dir = ensure_clone(set, &st)?;
    // только main и теги выпусков; теги без --force: переписанный на сервере выпуск не заменит уже виденный
    fetch_release_refs(&dir)?;
    let main = set.update_channel == "main";
    let reference = if main {
        "origin/main".to_string()
    } else {
        // выпусков ещё нет — не ошибка: ставить нечего (reference пустой)
        match git(&dir, &["tag", "-l", "v[0-9]*", "--sort=-v:refname"])?.lines().next() {
            Some(t) => t.to_string(),
            None => return Ok(()),
        }
    };
    let full = if main { "refs/remotes/origin/main".to_string() } else { tag_ref(&reference) };
    i.target = git(&dir, &["rev-parse", &format!("{full}^{{commit}}")])?;
    i.latest = if main { i.target.chars().take(8).collect() } else { reference.trim_start_matches('v').to_string() };
    i.reference = reference;
    let known = has_commit(&dir, &st.commit);
    i.available = if st.commit == i.target {
        false
    } else if known && git(&dir, &["merge-base", "--is-ancestor", &i.target, &st.commit]).is_ok() {
        // установлено то же или новее (сборка разработчика впереди выпуска)
        false
    } else if main {
        true
    } else {
        st.version.is_empty() || ver(&i.latest) > ver(&st.version)
    };
    i.notes = notes(&dir, &st, i, known, main);
    // по-русски — только CHANGELOG.ru.md: нет там выпуска — пусто, Info::notes() покажет английское
    let ru = if main { Err(String::new()) } else { git(&dir, &["show", &format!("{}:CHANGELOG.ru.md", i.target)]) };
    i.notes_ru = ru.map(|log| section(&log, &i.latest)).unwrap_or_default();
    i.sig = signature(&dir, &st, i, known, main, &set.update_verify);
    i.releases = releases(&dir, &st, known, &set.update_verify);
    Ok(())
}

/// последние восемь выпусков с подписями (их проверяют ключи установленной версии)
pub(crate) fn releases(dir: &Path, st: &Stamp, known: bool, policy: &str) -> Vec<Rel> {
    let Ok(tags) = git(dir, &["tag", "-l", "v[0-9]*", "--sort=-v:refname"]) else { return vec![] };
    tags.lines()
        .take(8)
        .map(|t| Rel {
            tag: t.to_string(),
            version: t.trim_start_matches('v').to_string(),
            sig: verify(dir, st, known, policy, "verify-tag", &tag_ref(t)),
            date: git(dir, &["log", "-1", "--format=%ct", &format!("{}^{{commit}}", tag_ref(t))]).ok().and_then(|d| d.parse().ok()).unwrap_or(0),
        })
        .collect()
}

/// строка CHANGELOG как текст: [#5](ссылка) → #5, без ** и обратных кавычек
pub(crate) fn plain(l: &str) -> String {
    let mut out = String::with_capacity(l.len());
    let mut rest = l;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        match tail.find("](").and_then(|j| tail[j + "](".len()..].find(')').map(|k| (j, j + "](".len() + k))) {
            Some((j, end)) => {
                out.push_str(&tail[..j]);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('[');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

/// строки раздела «## ver» без заголовков «### …» и без разметки: ссылки, **жирное**, `код`
pub(crate) fn section(log: &str, ver: &str) -> Vec<String> {
    let head = format!("## {ver}");
    log.lines()
        .skip_while(|l| l.trim_end() != head)
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .filter(|l| !l.trim_start().starts_with('#'))
        .map(|l| plain(l.trim().trim_start_matches(['-', '*']).trim()))
        .filter(|l| !l.is_empty())
        .take(12)
        .collect()
}

/// что нового: раздел CHANGELOG.md выпуска, иначе заголовки коммитов (русский раздел — notes_ru)
pub(crate) fn notes(dir: &Path, st: &Stamp, i: &Info, known: bool, main: bool) -> Vec<String> {
    if !main {
        if let Ok(log) = git(dir, &["show", &format!("{}:CHANGELOG.md", i.target)]) {
            let sec = section(&log, &i.latest);
            if !sec.is_empty() {
                return sec;
            }
        }
    }
    let range = if known { format!("{}..{}", st.commit, i.target) } else { i.target.clone() };
    git(dir, &["log", "--no-merges", "--format=%s", "-n", "12", &range]).map(|t| t.lines().map(String::from).collect()).unwrap_or_default()
}

/// подпись выпуска ключами установленной версии
pub(crate) fn signature(dir: &Path, st: &Stamp, i: &Info, known: bool, main: bool, policy: &str) -> String {
    let (what, obj) = if main { ("verify-commit", i.target.clone()) } else { ("verify-tag", tag_ref(&i.reference)) };
    verify(dir, st, known, policy, what, &obj)
}

/// git verify-tag/verify-commit ключами установленной версии: теми, что вшиты в этот бинарь. Только
/// у сборки без ключей они берутся из клона: из коммита установленной версии, а нет его там — из
/// того, что клон ставил последним
pub(crate) fn verify(dir: &Path, st: &Stamp, known: bool, policy: &str, what: &str, obj: &str) -> String {
    if policy == "off" {
        return "off".into();
    }
    let keys = trusted_keys(BUILT_KEYS, || {
        let base = if known { st.commit.clone() } else { "HEAD".into() };
        git(dir, &["show", &format!("{base}:{KEYS}")]).unwrap_or_default()
    });
    judge(dir, keys, what, obj)
}

/// исход проверки подписи `obj` ключами из `keys`: good:<кто> | unsigned | bad | nokeys
pub(crate) fn judge(dir: &Path, keys: String, what: &str, obj: &str) -> String {
    if !has_keys(&keys) {
        return "nokeys".into();
    }
    let kf = crate::config::state_dir().join("update-keys");
    if crate::config::write_atomic(&kf, &(keys + "\n")).is_err() {
        return "bad".into();
    }
    let kfs = kf.to_string_lossy().to_string();
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        // minTrustLevel=fully: подпись ключом не из allowed_signers («No principal matched») — не «good»
        // JUSTIFICATION: what is one of two fixed words the callers pass (verify-tag, verify-commit); the object comes after `--`
        .args(["-c", "gpg.format=ssh", "-c", &format!("gpg.ssh.allowedSignersFile={kfs}"), "-c", "gpg.minTrustLevel=fully", what, "--", obj])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output();
    let Ok(o) = o else { return "bad".into() };
    let err = String::from_utf8_lossy(&o.stderr).to_string();
    // Good "git" signature for NAME with ED25519 key SHA256:… — без «for NAME» ключ не из списка
    let who = err.split("Good \"git\" signature for ").nth(1).and_then(|s| s.split(" with ").next()).map(|s| s.trim().to_string());
    if o.status.success() && !err.contains("No principal matched") {
        match who {
            Some(w) if !w.is_empty() => format!("good:{w}"),
            _ => "bad".into(),
        }
    } else if err.contains("no signature") || err.is_empty() || err.contains("cannot verify a non-tag") {
        "unsigned".into()
    } else {
        "bad".into()
    }
}

/// подпись для людей
pub fn sig_text(sig: &str) -> String {
    match sig {
        "off" => crate::tf!("не проверяется", "not checked", "não verificado"),
        "nokeys" => crate::tf!("ключей автора ещё нет (keys/allowed_signers)", "no author keys yet (keys/allowed_signers)", "ainda sem chaves do autor (keys/allowed_signers)"),
        "unsigned" => crate::tf!("не подписано", "not signed", "sem assinatura"),
        "bad" => crate::tf!("подпись НЕ сходится", "signature does NOT match", "a assinatura NÃO corresponde"),
        "" => "—".into(),
        s => {
            // 193045225+Trendorin@users.noreply.github.com → Trendorin
            let who = s.trim_start_matches("good:");
            let who = who.split('@').next().unwrap_or(who);
            let who = who.split_once('+').map(|(_, n)| n).unwrap_or(who);
            crate::tf!("подписано: {}", "signed: {}", "assinado: {}", who)
        }
    }
}

// ── шелл: проверка по расписанию, вкладка, команды от `yarro update` ─────────
impl App {
    pub fn update_check(&mut self) {
        if !enabled() || self.st.upd.checking {
            return;
        }
        self.st.upd.checking = true;
        let set = self.st.set.clone();
        let tx = self.tx.clone();
        std::thread::Builder::new()
            .name("update".into())
            .spawn(move || {
                let i = check(&set);
                let _ = tx.send(Msg::Update(i));
            })
            .ok();
        self.dirty(&SKind::Modal);
    }

    /// раз в минуту: пора ли проверить (не раньше минуты после старта; ошибка — снова через час)
    pub fn update_tick(&mut self) {
        let s = &self.st.set;
        if !enabled() || !s.update_check || s.update_every == 0 || self.st.upd.checking || self.st.upd.busy.is_some() || self.st.started.elapsed().as_secs() < 60 {
            return;
        }
        let every = match &self.st.upd.info {
            Some(i) if !i.err.is_empty() => 3600,
            _ => s.update_every as u64 * 3600,
        };
        let ups_every = (s.update_every as u64 * 3600).max(6 * 3600);
        if self.st.upd.info.as_ref().map(|i| now().saturating_sub(i.at) >= every).unwrap_or(true) {
            self.update_check();
        }
        // пакеты системы и программы — тем же расписанием (не чаще раза в шесть часов): только проверка, ничего не ставится
        if yarro_px::time::unix_now().saturating_sub(self.st.ups.asked) >= ups_every {
            let tx = self.tx.clone();
            crate::updpage::start(&mut self.st, tx, !distro_refreshes(crate::doctor::which("xcy")));
        }
    }

    pub fn on_update(&mut self, i: Info) {
        let was = self.st.upd.info.as_ref().filter(|x| x.available).map(|x| x.target.clone()).unwrap_or_default();
        self.st.upd.checking = false;
        self.st.upd.stamp = installed();
        // новое — карточкой, один раз на версию
        if i.available && i.target != was && i.err.is_empty() {
            let mut body = i.notes().first().cloned().unwrap_or_default();
            if let Some(q) = self.quip_for(crate::personality::Event::UpdateReady) {
                body = if body.is_empty() { q } else { format!("{body}\n{q}") };
            }
            let n = crate::dbus::Incoming {
                id: NOTE_ID,
                app: "yarro-update".into(),
                icon: String::new(),
                summary: crate::tf!("доступно обновление yarro {}", "yarro {} is available", "yarro {} está disponível", i.latest),
                body,
                actions: vec![("default".into(), crate::i18n::tr("подробнее").to_string())],
                urgency: 1,
                image: None,
                timeout: -1,
                        progress: None,
            };
            self.on_notif(n);
        }
        self.st.upd.info = Some(i);
        self.dirty(&SKind::Modal);
    }

    /// действие карточки «доступно обновление»: открыть вкладку
    pub fn update_note_action(&mut self, id: u32) -> bool {
        if id != NOTE_ID && id != crate::updpage::NOTE_ID {
            return false;
        }
        self.open_settings_tab("updates");
        true
    }

    /// выбор версии в списке отката
    pub fn update_click(&mut self, a: &Act) -> bool {
        let Act::UpdSel(s) = a else { return false };
        self.st.upd.sel = if self.st.upd.sel == *s { String::new() } else { s.clone() };
        self.dirty(&SKind::Modal);
        true
    }

    /// пока открыта вкладка «обновления»: перечитать хвост лога, если файл вырос
    pub fn update_log_tick(&mut self) {
        if self.st.modal != Some(crate::app::Modal::Settings) || self.st.stab != "updates" {
            return;
        }
        let len = std::fs::metadata(log_path()).map(|m| m.len()).unwrap_or(0);
        if len != self.st.upd.log_len {
            (self.st.upd.log, self.st.upd.log_len) = log_tail();
            self.dirty(&SKind::Modal);
        }
    }

    /// команды шеллу от процесса обновления; true — команда наша
    pub fn update_ipc(&mut self, c: &str) -> bool {
        if let Some(s) = c.strip_prefix("update-progress ") {
            self.st.upd.busy = Some(s.to_string());
            self.st.upd.done = None;
        } else if let Some(s) = c.strip_prefix("update-done ") {
            let (ok, text) = s.split_once(' ').unwrap_or((s, ""));
            self.st.upd.busy = None;
            self.st.upd.done = Some((ok == "ok", text.to_string()));
            self.st.upd = Upd { busy: None, done: self.st.upd.done.take(), ..Upd::load() };
        } else if c == "update-reload" {
            // `yarro update check` из терминала уже проверил: перечитать его итог
            let busy = self.st.upd.busy.take();
            self.st.upd = Upd { busy, ..Upd::load() };
        } else {
            return false;
        }
        self.dirty(&SKind::Modal);
        true
    }

    /// кнопки вкладки
    pub fn update_cycle(&mut self, k: &str) -> bool {
        if !enabled() {
            return false;
        }
        let s = &mut self.st.set;
        match k {
            "update_channel" => {
                s.update_channel = if s.update_channel == "main" { "release".into() } else { "main".into() };
                self.st.upd.info = None;
                self.update_check();
            }
            "update_verify" => {
                s.update_verify = match s.update_verify.as_str() {
                    "auto" => "require".into(),
                    "require" => "off".into(),
                    _ => "auto".into(),
                };
            }
            "update_every" => {
                s.update_every = crate::settings::step_in(&[6, 12, 24, 72, 168], s.update_every as i32) as u32;
            }
            "update_now" => self.update_check(),
            "update_report" => {
                // спросить GitHub про найденную версию: кто и что сообщал о проблемах, что нового вышло после неё
                let u = &mut self.st.upd;
                let Some(i) = u.info.as_ref().filter(|i| i.available) else { return true };
                if u.reporting {
                    return true;
                }
                u.reporting = true;
                let (repo, ver) = (if self.st.set.update_repo.is_empty() { u.stamp.repo.clone() } else { self.st.set.update_repo.clone() }, i.latest.clone());
                let tx = self.tx.clone();
                std::thread::Builder::new()
                    .name("update-report".into())
                    .spawn(move || {
                        let _ = tx.send(Msg::Stability(crate::stability::check(&repo, &ver, "")));
                    })
                    .ok();
            }
            "update_force" => {
                // подпись не прошла правило, а человек уверен: два нажатия подряд, второе ставит
                let u = &mut self.st.upd;
                if u.busy.is_some() {
                    return true;
                }
                if !u.confirm_force {
                    u.confirm_force = true;
                } else {
                    u.confirm_force = false;
                    self.save_now();
                    self.st.upd.busy = Some(crate::tf!("запускаю", "starting", "iniciando"));
                    self.st.upd.done = None;
                    spawn_detached(&["apply", "--force"]);
                }
            }
            "update_rollback" => {
                // только открыть выбор; список выпусков — из последней проверки, нет его — проверить
                let u = &mut self.st.upd;
                u.pick = !u.pick;
                u.sel.clear();
                if u.pick && u.info.as_ref().map(|i| i.releases.is_empty()).unwrap_or(true) {
                    self.update_check();
                }
            }
            "need_run" => {
                // команда в терминале; кнопка остаётся, пока файл на месте: закрыл терминал, не
                // поставив, — она никуда не делась (need_tick перечитывает файл)
                if let Some(n) = &self.st.upd.need {
                    crate::need::run_in_term(n);
                }
            }
            "update_pick_cancel" => {
                self.st.upd.pick = false;
                self.st.upd.sel.clear();
            }
            "update_apply" | "update_pick_go" => {
                self.st.upd.confirm_force = false;
                if self.st.upd.busy.is_some() {
                    return true;
                }
                let sel = std::mem::take(&mut self.st.upd.sel);
                if k == "update_pick_go" && sel.is_empty() {
                    return true;
                }
                self.st.upd.pick = false;
                self.save_now();
                self.st.upd.busy = Some(crate::tf!("запускаю", "starting", "iniciando"));
                self.st.upd.done = None;
                if k == "update_apply" {
                    spawn_detached(&["apply"]);
                } else if sel == "prev" {
                    spawn_detached(&["rollback"]);
                } else {
                    spawn_detached(&["to", &sel]);
                }
            }
            _ => return false,
        }
        self.dirty(&SKind::Modal);
        true
    }
}

/// `yarrod update apply --notify` отдельным процессом: живёт, даже когда шелл перезапустится
pub(crate) fn spawn_detached(what: &[&str]) {
    let log = log_path();
    if let Some(p) = log.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let Ok(f) = std::fs::File::create(&log) else { return };
    let Ok(f2) = f.try_clone() else { return };
    let _ = Command::new("setsid").arg("-f").arg(yarro_px::paths::self_exe()).arg("update").args(what).arg("--notify").stdin(Stdio::null()).stdout(f).stderr(f2).status();
}

/// xcyOS refreshes the package lists itself on a schedule (`xcy pkg check --watch`): the shell's background check
/// then only reads what is known, no second download of the same lists (pure)
pub fn distro_refreshes(have_xcy: bool) -> bool {
    have_xcy
}

#[cfg(test)]
mod distro_refresh_tests {
    #[test]
    fn one_scheduled_package_refresh() {
        assert!(super::distro_refreshes(true));
        assert!(!super::distro_refreshes(false));
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "package-managed")]
    #[test]
    fn package_manager_owns_updates() {
        let set = crate::config::Settings::default();
        assert!(!super::enabled());
        assert!(!super::check(&set).err.is_empty());
        assert!(super::apply(&set, false).is_err());
        assert!(super::install_tag(&set, "2.5.0", false).is_err());
        assert!(super::rollback().is_err());
        assert!(super::build_install(&super::Info::default()).is_err());
    }

    /// ключи — те, с которыми собран бинарь; клон спрашивают, только когда своих нет
    #[test]
    fn keys_come_from_the_build() {
        let key = "me namespaces=\"git\" ssh-ed25519 AAAA\n";
        assert_eq!(super::trusted_keys(key, || unreachable!("the clone is not asked while the build has keys")), key);
        assert_eq!(super::trusted_keys("# no keys yet\n\n", || "other ssh-ed25519 BBBB\n".into()), "other ssh-ed25519 BBBB\n");
        assert!(!super::has_keys("# only a comment\n   \n") && super::has_keys("# c\nme ssh-ed25519 AAAA\n"));
        assert_eq!(super::tag_ref("v3.0.0"), "refs/tags/v3.0.0");
    }

    /// checkout частичного клона без сети стирает файлы раньше, чем падает: дерево возвращается к HEAD;
    /// остатки убитого посреди перехода (метка осталась) убирает следующий, а правки человека — никогда
    #[test]
    fn half_done_checkout_is_put_back() {
        use super::{checkout, checkout_undo, git};
        let d = yarro_px::paths::private_tmp("yarro-checkout").unwrap();
        let (up, cl) = (d.join("up"), d.join("cl"));
        std::fs::create_dir_all(&up).unwrap();
        let commit = |m: &str| git(&up, &["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-qm", m]).unwrap();
        git(&up, &["init", "-q", "-b", "main"]).unwrap();
        git(&up, &["config", "uploadpack.allowFilter", "true"]).unwrap();
        std::fs::write(up.join("keep"), "a").unwrap();
        std::fs::write(up.join("gone"), "b").unwrap();
        git(&up, &["add", "."]).unwrap();
        commit("1");
        git(&up, &["rm", "-q", "gone"]).unwrap();
        std::fs::write(up.join("new"), "c").unwrap();
        git(&up, &["add", "new"]).unwrap();
        commit("2");
        let target = git(&up, &["rev-parse", "HEAD"]).unwrap();
        git(&up, &["checkout", "-q", "--detach", "HEAD~1"]).unwrap();
        git(&d, &["clone", "-q", "--filter=blob:none", &format!("file://{}", up.display()), "cl"]).unwrap();
        let head = git(&cl, &["rev-parse", "HEAD"]).unwrap();
        let clean = || git(&cl, &["status", "--porcelain"]).unwrap().is_empty();
        // сервер пропал: файл «new» не скачать, а «gone» git уже стёр
        std::fs::rename(&up, d.join("away")).unwrap();
        assert!(checkout(&cl, &target).is_err());
        assert!(clean() && cl.join("gone").exists() && git(&cl, &["rev-parse", "HEAD"]).unwrap() == head);
        // процесс убит посреди checkout: метка осталась
        std::fs::write(cl.join(".git/yarro-checkout"), &target).unwrap();
        std::fs::remove_file(cl.join("gone")).unwrap();
        checkout_undo(&cl);
        assert!(clean() && !cl.join(".git/yarro-checkout").exists());
        // без метки это правка человека
        std::fs::remove_file(cl.join("gone")).unwrap();
        checkout_undo(&cl);
        assert!(!clean());
        git(&cl, &["checkout", "-q", "--", "gone"]).unwrap();
        // сервер вернулся: переход проходит
        std::fs::rename(d.join("away"), &up).unwrap();
        assert!(checkout(&cl, &target).is_ok() && cl.join("new").exists() && !cl.join("gone").exists() && clean());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// проверка обновлений: чужой тег, сдвинутый на сервере (счётчик установок), не ломает её; переписанный выпуск не принимается
    /// и называется по имени; ветка и новые выпуски приходят
    #[test]
    fn a_moved_foreign_tag_does_not_break_the_check_but_a_moved_release_does() {
        use super::{fetch_release_refs, git};
        let d = yarro_px::paths::private_tmp("yarro-fetch").unwrap();
        let (up, cl) = (d.join("up"), d.join("cl"));
        std::fs::create_dir_all(&up).unwrap();
        let commit = |m: &str| git(&up, &["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", m]).unwrap();
        let tag = |t: &str, force: bool| {
            let mut a = vec!["-c", "user.name=t", "-c", "user.email=t@t", "-c", "tag.gpgsign=false", "tag"];
            if force {
                a.push("-f");
            }
            a.extend(["-a", "-m", "t", t]);
            git(&up, &a).unwrap()
        };
        git(&up, &["init", "-q", "-b", "main"]).unwrap();
        commit("1");
        tag("v1.0.0", false);
        tag("installs", false);
        git(&d, &["clone", "-q", &format!("file://{}", up.display()), "cl"]).unwrap();
        // нашему клону чужой тег `installs` уже известен (так клон выглядел у пользователя)
        assert!(git(&cl, &["rev-parse", "-q", "--verify", "refs/tags/installs"]).is_ok());
        // сервер сдвинул `installs` и выпустил v1.1.0
        commit("2");
        tag("installs", true);
        tag("v1.1.0", false);
        assert!(git(&cl, &["fetch", "-q", "--tags", "origin"]).is_err(), "the old command fails on a moved tag: that is the bug");
        assert!(fetch_release_refs(&cl).is_ok());
        assert!(git(&cl, &["rev-parse", "-q", "--verify", "refs/tags/v1.1.0"]).is_ok());
        assert_eq!(git(&cl, &["rev-parse", "origin/main"]).unwrap(), git(&up, &["rev-parse", "HEAD"]).unwrap());
        // сервер переписал выпуск v1.0.0: не принимаем, называем тег
        commit("3");
        tag("v1.0.0", true);
        let e = fetch_release_refs(&cl).unwrap_err();
        assert!(e.contains("v1.0.0"), "{e}");
        assert!(git(&cl, &["rev-parse", "v1.0.0^{commit}"]).unwrap() != git(&up, &["rev-parse", "v1.0.0^{commit}"]).unwrap(), "the seen release stays as it was");
        // нет сервера: сообщение про сеть, не «git failed»
        std::fs::rename(&up, d.join("away")).unwrap();
        let e = fetch_release_refs(&cl).unwrap_err();
        assert!(e != "git failed" && !e.is_empty(), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn fetch_errors_are_told_in_plain_words() {
        use super::explain_fetch;
        let moved = "From https://github.com/x/y\n ! [rejected]        v3.2.0     -> v3.2.0  (would clobber existing tag)\n";
        assert!(explain_fetch(moved).contains("v3.2.0"));
        // сообщения переведены: проверяем, что вместо сырой строки git пришла понятная
        let net = explain_fetch("fatal: unable to access 'https://x/': Could not resolve host: x");
        assert!(!net.contains("fatal") && !net.contains("resolve"), "{net}");
        let gone = explain_fetch("remote: Repository not found.\nfatal: repository 'https://x/' not found");
        assert!(!gone.contains("fatal") && !gone.contains("remote:"), "{gone}");
        assert_eq!(explain_fetch(""), "git failed");
    }

    #[test]
    fn notes_as_plain_text() {
        assert_eq!(super::plain("**Bar shape** ([#5](https://github.com/Trendorin/yami/issues/5)): `barFloat`"), "Bar shape (#5): barFloat");
        assert_eq!(super::plain("a [b] c"), "a [b] c");
        // «## 2.5.1» не должен находить «## 2.5.10», а раздел кончается на следующем «## »
        let log = "# x\n\n## 2.5.10\n\n- ten\n\n## 2.5.1\n\n### Fixes\n\n- `one`\n- two\n\n## 2.5.0\n\n- old\n";
        assert_eq!(super::section(log, "2.5.1"), vec!["one", "two"]);
        assert!(super::section(log, "2.6.0").is_empty());
    }
}

#[cfg(test)]
mod signature_tests {
    use super::*;
    use std::process::Command;

    fn run(dir: &Path, prog: &str, args: &[&str]) {
        let o = Command::new(prog).current_dir(dir).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
        assert!(o.status.success(), "{prog} {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }

    fn keygen(dir: &Path, name: &str) -> String {
        run(dir, "ssh-keygen", &["-q", "-t", "ed25519", "-N", "", "-C", name, "-f", name]);
        std::fs::read_to_string(dir.join(format!("{name}.pub"))).unwrap()
    }

    /// репозиторий с тегами: подписанный доверенным ключом, подписанный чужим, неподписанный
    #[test]
    fn a_real_tag_is_good_only_when_a_trusted_key_signed_it() {
        let d = yarro_px::paths::private_tmp("sig-test").unwrap();
        let trusted = keygen(&d, "trusted");
        // only its key file matters: it signs v-wrong-key below
        keygen(&d, "other");
        run(&d, "git", &["init", "-q", "-b", "main"]);
        std::fs::write(d.join("f"), "x").unwrap();
        let id = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"];
        let git = |extra: &[&str]| {
            let mut a: Vec<&str> = id.to_vec();
            a.extend_from_slice(extra);
            run(&d, "git", &a);
        };
        git(&["add", "."]);
        git(&["commit", "-qm", "c"]);
        let sign = |key: &str, tag: &str| {
            let k = d.join(format!("{key}.pub"));
            git(&["-c", "gpg.format=ssh", "-c", &format!("user.signingkey={}", k.display()), "tag", "-s", "-m", tag, tag]);
        };
        sign("trusted", "v-good");
        sign("other", "v-wrong-key");
        git(&["tag", "-a", "-m", "plain", "v-unsigned"]);
        let keys = format!("owner namespaces=\"git\" {}", trusted.trim().rsplitn(2, ' ').last().unwrap());
        let ok = |t: &str| judge(&d, keys.clone(), "verify-tag", &format!("refs/tags/{t}"));
        assert_eq!(ok("v-good"), "good:owner", "signed by the listed key");
        assert_eq!(ok("v-wrong-key"), "bad", "a valid signature from a key that is not in the list is not good");
        assert_eq!(ok("v-unsigned"), "unsigned");
        assert_eq!(judge(&d, "# no keys yet\n".into(), "verify-tag", "refs/tags/v-good"), "nokeys");
        // подпись, которую подправили после подписи, — не good
        let tag = std::process::Command::new("git").current_dir(&d).args(["cat-file", "tag", "v-good"]).output().unwrap().stdout;
        let forged = String::from_utf8_lossy(&tag).replacen("\nv-good\n", "\nv-evil\n", 1);
        let out = std::process::Command::new("git").current_dir(&d).args(["hash-object", "-t", "tag", "-w", "--stdin"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
        use std::io::Write;
        out.stdin.as_ref().unwrap().write_all(forged.as_bytes()).unwrap();
        let hash = String::from_utf8_lossy(&out.wait_with_output().unwrap().stdout).trim().to_string();
        if !hash.is_empty() {
            assert_ne!(judge(&d, keys.clone(), "verify-tag", &hash), "good:owner", "a changed tag does not pass");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// без правила подписей (off) проверка не идёт вовсе
    #[test]
    fn the_off_policy_skips_the_check_and_says_so() {
        let st = Stamp::default();
        assert_eq!(verify(Path::new("/nonexistent"), &st, false, "off", "verify-tag", "x"), "off");
    }
}

