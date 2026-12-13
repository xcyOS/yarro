// syndr (композитор xcyOS) по его IPC-сокету: одна строка JSON туда, одна обратно.
// Настройки шелл пишет не в config.toml, а через `Settings` — syndr кладёт их в settings.toml
// поверх конфига, проверяет и применяет сразу (docs/ipc.md в syndr).

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

/// сокет: SYNDR_SOCKET, иначе $XDG_RUNTIME_DIR/syndr/ipc-$WAYLAND_DISPLAY.sock
pub fn socket() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SYNDR_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty())?;
    let display = std::env::var("WAYLAND_DISPLAY").ok().filter(|d| !d.is_empty())?;
    let p = PathBuf::from(dir).join("syndr").join(format!("ipc-{display}.sock"));
    p.exists().then_some(p)
}

/// сеанс под syndr, а не под niri: страница экранов и вкладка композитора говорят с ним
pub fn active() -> bool {
    std::env::var_os("NIRI_SOCKET").is_none() && socket().is_some()
}

/// ответ целиком ({"Ok":…} или {"Err":"…"}); None — syndr не ответил
pub fn request(req: &Value) -> Option<Value> {
    let mut s = UnixStream::connect(socket()?).ok()?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(5))).ok()?;
    s.set_write_timeout(Some(std::time::Duration::from_secs(5))).ok()?;
    let mut line = req.to_string();
    line.push('\n');
    s.write_all(line.as_bytes()).ok()?;
    let mut out = String::new();
    BufReader::new(s).read_line(&mut out).ok()?;
    serde_json::from_str(&out).ok()
}

/// содержимое Ok под ключом `what`, или текст ошибки
fn ok(req: &Value, what: &str) -> Result<Value, String> {
    let r = request(req).ok_or_else(|| crate::tf!("syndr не ответил", "syndr did not answer", "o syndr não respondeu"))?;
    if let Some(e) = r.get("Err").and_then(|e| e.as_str()) {
        return Err(e.to_string());
    }
    r.pointer(&format!("/Ok/{what}")).cloned().ok_or_else(|| format!("unexpected reply: {r}"))
}

/// значение настройки и откуда оно (default, config, settings)
#[derive(Clone, Debug, PartialEq)]
pub struct Effective {
    pub key: String,
    pub value: Value,
    pub source: String,
}

fn effective(v: &Value) -> Effective {
    Effective { key: v["key"].as_str().unwrap_or("").into(), value: v["value"].clone(), source: v["source"].as_str().unwrap_or("default").into() }
}

pub fn outputs() -> Result<Vec<Value>, String> {
    ok(&json!("Outputs"), "Outputs").map(|v| v.as_array().cloned().unwrap_or_default())
}

pub fn schema() -> Result<Value, String> {
    ok(&json!({"Settings": "Schema"}), "SettingsSchema")
}

pub fn get(key: &str) -> Result<Effective, String> {
    ok(&json!({"Settings": {"Get": {"key": key}}}), "Setting").map(|v| effective(&v))
}

/// несколько правок разом: одна проверка, одно применение (None — вернуть к конфигу)
pub fn apply(changes: &[(String, Option<Value>)]) -> Result<Vec<Effective>, String> {
    let changes: Vec<Value> = changes.iter().map(|(k, v)| json!({"key": k, "value": v})).collect();
    ok(&json!({"Settings": {"Apply": {"changes": changes}}}), "Settings").map(|v| v.as_array().map(|a| a.iter().map(effective).collect()).unwrap_or_default())
}

/// как вернуть ключи к тому, что было: значение из settings.toml — назад его, иначе сброс
pub fn undo_of(keys: &[String]) -> Vec<(String, Option<Value>)> {
    keys.iter()
        .map(|k| match get(k) {
            Ok(e) if e.source == "settings" => (k.clone(), Some(e.value)),
            _ => (k.clone(), None),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_shapes_match_syndr() {
        // syndr: Request::Settings(SettingsRequest::Apply { changes: Vec<SettingChange { key, value: Option<Value> }> })
        let changes: Vec<Value> = [("outputs.DP-1.scale".to_string(), Some(json!(1.25))), ("snap.gap".to_string(), None)].iter().map(|(k, v)| json!({"key": k, "value": v})).collect();
        assert_eq!(json!({"Settings": {"Apply": {"changes": changes}}}).to_string(), r#"{"Settings":{"Apply":{"changes":[{"key":"outputs.DP-1.scale","value":1.25},{"key":"snap.gap","value":null}]}}}"#);
        let e = effective(&json!({"key": "snap.gap", "value": 12.0, "source": "default"}));
        assert_eq!((e.key.as_str(), e.value, e.source.as_str()), ("snap.gap", json!(12.0), "default"));
    }
}
