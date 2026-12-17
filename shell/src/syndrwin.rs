// Windows, focus and keyboard layout from syndr, in the shapes niri.rs already reads. syndr pushes its whole state
// on every change (`Subscribe`, docs/ipc.md in syndr); this keeps what it last passed on and hands the bar, the dock,
// the window titles and the launcher only what changed, as niri's event stream would. syndr has no workspaces: each
// output is one canvas, shown as one workspace, and a window belongs to the output whose viewport shows it (the
// focused output when none does). The shell's actions on windows go back as syndr requests (`requests`).

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

/// what the bridge has passed on so far
#[derive(Default)]
pub struct Seen {
    started: bool,
    outputs: Vec<(String, bool)>,
    wins: BTreeMap<u64, Value>,
    focused: Option<u64>,
    /// when each window last took focus (seconds): niri's focus_timestamp, which orders Alt+Tab and the dock
    ts: BTreeMap<u64, f64>,
    layout: String,
}

struct Out {
    name: String,
    /// canvas rectangle the viewport shows: left, right, bottom, top (Y-up, like syndr's coordinates)
    view: (f64, f64, f64, f64),
    active: bool,
}

fn outputs_of(state: &Value) -> Vec<Out> {
    let f = |v: &Value| v.as_f64().unwrap_or(0.0);
    state["outputs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| {
            let z = f(&o["zoom"]).max(1e-3);
            let (cx, cy) = (f(&o["camera"][0]), f(&o["camera"][1]));
            let (hw, hh) = (f(&o["size"][0]) / z / 2.0, f(&o["size"][1]) / z / 2.0);
            Out { name: o["name"].as_str().unwrap_or("").to_string(), view: (cx - hw, cx + hw, cy - hh, cy + hh), active: o["active"].as_bool().unwrap_or(false) }
        })
        .collect()
}

/// workspace id of an output: its place in syndr's list, from 1 (niri's ids start at 1 too)
fn ws_of(outs: &[Out], name: &str) -> Option<u64> {
    outs.iter().position(|o| o.name == name).map(|i| i as u64 + 1)
}

/// the output that shows a canvas point, else the focused one
fn home_ws(outs: &[Out], x: f64, y: f64) -> Option<u64> {
    let on = |o: &Out| x >= o.view.0 && x <= o.view.1 && y >= o.view.2 && y <= o.view.3;
    outs.iter().position(on).or_else(|| outs.iter().position(|o| o.active)).or(if outs.is_empty() { None } else { Some(0) }).map(|i| i as u64 + 1)
}

fn stamp(secs: f64) -> Value {
    json!({"secs": secs.trunc() as u64, "nanos": ((secs.fract()) * 1e9) as u64})
}

/// one window in niri's shape; `focused` decides is_focused for screen-space windows, which syndr lists without it
fn niri_win(w: &Value, ws: Option<u64>, focused: Option<u64>) -> Value {
    let id = w["id"].as_u64().unwrap_or(0);
    let size = w.get("size").filter(|s| s.is_array()).cloned().unwrap_or(json!([0, 0]));
    json!({
        "id": id,
        "title": w["title"].as_str().unwrap_or(""),
        "app_id": w["app_id"].as_str().unwrap_or(""),
        "pid": w.get("pid").cloned().unwrap_or(Value::Null),
        "workspace_id": ws,
        "is_floating": true,
        "is_focused": focused == Some(id),
        "is_urgent": false,
        "layout": {"tile_size": size, "tile_pos_in_workspace_view": null},
    })
}

fn only_layout_differs(a: &Value, b: &Value) -> bool {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else { return false };
    a.len() == b.len() && a.iter().all(|(k, v)| k == "layout" || b.get(k) == Some(v))
}

/// syndr's State → niri events, only what changed since `seen` (pure: `now` is the time to stamp a new focus with)
pub fn translate(seen: &mut Seen, state: &Value, now: f64) -> Vec<Value> {
    let mut ev = vec![];
    let outs = outputs_of(state);
    let out_key: Vec<(String, bool)> = outs.iter().map(|o| (o.name.clone(), o.active)).collect();
    if !seen.started || out_key != seen.outputs {
        let ws: Vec<Value> = outs.iter().enumerate().map(|(i, o)| json!({"id": i as u64 + 1, "idx": 1, "name": null, "output": o.name, "is_active": true, "is_focused": o.active, "is_urgent": false})).collect();
        ev.push(json!({"WorkspacesChanged": {"workspaces": ws}}));
        seen.outputs = out_key;
    }

    let canvas = state["windows"].as_array().into_iter().flatten().filter(|w| !w["is_widget"].as_bool().unwrap_or(false));
    let focused = state["windows"].as_array().into_iter().flatten().find(|w| w["is_focused"].as_bool().unwrap_or(false)).and_then(|w| w["id"].as_u64());
    if focused.is_some() && focused != seen.focused {
        seen.ts.insert(focused.unwrap_or(0), now);
    }
    let mut now_wins: BTreeMap<u64, Value> = BTreeMap::new();
    for w in canvas {
        let f = |v: &Value| v.as_f64().unwrap_or(0.0);
        let ws = home_ws(&outs, f(&w["position"][0]), f(&w["position"][1]));
        now_wins.insert(w["id"].as_u64().unwrap_or(0), niri_win(w, ws, focused));
    }
    for w in state["fullscreen"].as_array().into_iter().flatten().chain(state["pinned"].as_array().into_iter().flatten()) {
        let ws = ws_of(&outs, w["output"].as_str().unwrap_or(""));
        now_wins.entry(w["id"].as_u64().unwrap_or(0)).or_insert_with(|| niri_win(w, ws, focused));
    }
    for (id, w) in now_wins.iter_mut() {
        w["focus_timestamp"] = seen.ts.get(id).map(|t| stamp(*t)).unwrap_or(Value::Null);
    }

    if !seen.started {
        ev.push(json!({"WindowsChanged": {"windows": now_wins.values().cloned().collect::<Vec<_>>()}}));
    } else {
        for id in seen.wins.keys().filter(|id| !now_wins.contains_key(id)) {
            ev.push(json!({"WindowClosed": {"id": id}}));
        }
        // only the size moved (a resize drag, a window growing): niri's WindowLayoutsChanged, which the shell takes
        // as layout only, not a whole changed window, after which it rebuilt the dock and repainted bar and dock every frame
        let mut layouts = vec![];
        for (id, w) in &now_wins {
            match seen.wins.get(id) {
                Some(old) if old == w => {}
                Some(old) if only_layout_differs(old, w) => layouts.push(json!([id, w["layout"]])),
                _ => ev.push(json!({"WindowOpenedOrChanged": {"window": w}})),
            }
        }
        if !layouts.is_empty() {
            ev.push(json!({"WindowLayoutsChanged": {"changes": layouts}}));
        }
        if focused != seen.focused {
            ev.push(json!({"WindowFocusChanged": {"id": focused}}));
        }
    }
    seen.ts.retain(|id, _| now_wins.contains_key(id));
    seen.wins = now_wins;
    seen.focused = focused;

    let layout = state["layout"].as_str().unwrap_or("").to_string();
    if !seen.started || layout != seen.layout {
        let names: Vec<&str> = if layout.is_empty() { vec![] } else { vec![layout.as_str()] };
        ev.push(json!({"KeyboardLayoutsChanged": {"keyboard_layouts": {"names": names, "current_idx": 0}}}));
        seen.layout = layout;
    }
    seen.started = true;
    ev
}

/// a niri action of the shell as syndr requests: focus first where syndr acts on the focused window. Workspaces,
/// tiling and the shell's own floating moves mean nothing on a canvas: nothing is sent for them
pub fn requests(a: &Value) -> Vec<Value> {
    let Value::Object(m) = a else { return vec![] };
    let Some((k, d)) = m.iter().next() else { return vec![] };
    let Some(id) = d["id"].as_u64() else { return vec![] };
    let focus = json!({ "Focus": id });
    let then = |action: &str| vec![focus.clone(), json!({ "Action": action })];
    match k.as_str() {
        "FocusWindow" => vec![focus],
        "CloseWindow" => vec![json!({ "Close": id })],
        "FullscreenWindow" => then("toggle-fullscreen"),
        "MaximizeWindowToEdges" | "MaximizeColumn" => then("fit-window"),
        "CenterWindow" => then("center-window"),
        _ => vec![],
    }
}

/// the thread that follows syndr's state and passes niri-shaped events to the shell; reconnects when syndr restarts
/// the newest whole line already read: while syndr pans (a State per frame) the snapshots queued behind it are
/// superseded, each one is the whole state, so only the last is parsed. None — the connection is gone
fn latest_line<'a, R: std::io::Read>(rd: &mut BufReader<R>, line: &'a mut String) -> Option<&'a str> {
    line.clear();
    if rd.read_line(line).ok()? == 0 {
        return None;
    }
    // buffer(), not fill_buf(): only what has already arrived; fill_buf would wait for the next event
    while rd.buffer().contains(&b'\n') {
        line.clear();
        if rd.read_line(line).ok()? == 0 {
            return None;
        }
    }
    Some(line.trim_end())
}

pub fn spawn_stream(send: impl Fn(Value) + Send + 'static) {
    std::thread::Builder::new()
        .name("syndr-events".into())
        .spawn(move || loop {
            if let Some(path) = crate::syndr::socket() {
                if let Ok(mut s) = UnixStream::connect(path) {
                    if s.write_all(b"\"Subscribe\"\n").is_ok() {
                        // a new connection starts from scratch: the whole list again, no «new window» for each
                        let mut seen = Seen::default();
                        let mut rd = BufReader::new(s);
                        let mut line = String::new();
                        while let Some(last) = latest_line(&mut rd, &mut line) {
                            let Ok(v) = serde_json::from_str::<Value>(last) else { continue };
                            let Some(state) = v.get("State") else { continue };
                            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                            for e in translate(&mut seen, state, now) {
                                send(e);
                            }
                        }
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::niri::Niri;

    fn state(wins: Value, focused_out: &str) -> Value {
        json!({
            "layout": "English (US)",
            "windows": wins,
            "fullscreen": [],
            "pinned": [],
            "outputs": [
                {"name": "DP-1", "camera": [0.0, 0.0], "zoom": 1.0, "size": [1000, 800], "active": focused_out == "DP-1"},
                {"name": "HDMI-A-1", "camera": [5000.0, 0.0], "zoom": 0.5, "size": [1000, 800], "active": focused_out == "HDMI-A-1"},
            ],
        })
    }

    fn win(id: u64, x: f64, focused: bool) -> Value {
        json!({"id": id, "app_id": format!("app{id}"), "title": "t", "position": [x, 0.0], "size": [400, 300], "is_focused": focused, "is_widget": false, "pid": 7})
    }

    fn feed(n: &mut Niri, evs: Vec<Value>) {
        for e in evs {
            n.handle(e);
        }
    }

    #[test]
    fn a_resize_is_a_layout_change_not_a_changed_window() {
        let mut seen = Seen::default();
        let mut n = Niri::default();
        feed(&mut n, translate(&mut seen, &state(json!([win(1, 0.0, true)]), "DP-1"), 10.0));
        let mut w = win(1, 0.0, true);
        w["size"] = json!([640, 480]);
        let ev = translate(&mut seen, &state(json!([w.clone()]), "DP-1"), 11.0);
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].get("WindowLayoutsChanged").is_some(), "{ev:?}");
        feed(&mut n, ev);
        assert_eq!(n.win(1).map(|w| w.layout.size), Some((640.0, 480.0)), "the shell still learns the new size");
        // a new title is a changed window
        w["title"] = json!("other");
        let ev = translate(&mut seen, &state(json!([w]), "DP-1"), 12.0);
        assert!(ev.iter().any(|e| e.get("WindowOpenedOrChanged").is_some()), "{ev:?}");
    }

    #[test]
    fn only_the_newest_queued_snapshot_is_read() {
        let mut rd = std::io::BufReader::new(&b"{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n"[..]);
        let mut line = String::new();
        assert_eq!(latest_line(&mut rd, &mut line), Some("{\"a\":3}"));
        assert_eq!(latest_line(&mut rd, &mut line), None);
    }

    #[test]
    fn the_first_state_is_the_whole_list_on_one_workspace_per_output() {
        let mut seen = Seen::default();
        let ev = translate(&mut seen, &state(json!([win(1, 0.0, true), win(2, 5200.0, false)]), "DP-1"), 10.0);
        assert!(ev.iter().any(|e| e.get("WindowsChanged").is_some()), "{ev:?}");
        assert!(!ev.iter().any(|e| e.get("WindowOpenedOrChanged").is_some()), "no «new window» for windows already open");
        let mut n = Niri::default();
        feed(&mut n, ev);
        assert_eq!(n.ws.len(), 2);
        assert_eq!(n.focused_output(), "DP-1");
        assert_eq!(n.win(1).and_then(|w| w.ws), Some(1), "shown on DP-1");
        assert_eq!(n.win(2).and_then(|w| w.ws), Some(2), "shown on HDMI-A-1 (zoomed out: 2000 canvas px wide)");
        assert_eq!(n.focused_win().map(|w| w.id), Some(1));
        assert!(n.wins.iter().all(|w| w.floating), "a canvas never tiles: the shell's desk mode must not toggle floating");
        assert_eq!(n.kb_short(), "EN");
    }

    #[test]
    fn later_states_send_only_what_changed() {
        let mut seen = Seen::default();
        let mut n = Niri::default();
        feed(&mut n, translate(&mut seen, &state(json!([win(1, 0.0, true)]), "DP-1"), 10.0));
        // the camera moving alone changes nothing the shell shows
        assert!(translate(&mut seen, &state(json!([win(1, 0.0, true)]), "DP-1"), 11.0).is_empty());
        let ev = translate(&mut seen, &state(json!([win(1, 0.0, false), win(3, 100.0, true)]), "DP-1"), 12.0);
        let mut seen_new = false;
        for e in ev {
            seen_new |= n.handle(e).iter().any(|x| matches!(x, crate::niri::Ev::NewWindow(3)));
        }
        assert!(seen_new, "a window that opens is new to the shell");
        assert_eq!(n.focused_win().map(|w| w.id), Some(3));
        assert!(n.win(3).unwrap().ts > n.win(1).unwrap().ts, "the newly focused window is the most recent");
        feed(&mut n, translate(&mut seen, &state(json!([win(1, 0.0, true)]), "DP-1"), 13.0));
        assert!(n.win(3).is_none(), "closed");
        assert_eq!(n.focused_win().map(|w| w.id), Some(1));
    }

    #[test]
    fn widgets_stay_out_and_offscreen_windows_follow_the_focused_output() {
        let mut seen = Seen::default();
        let mut widget = win(9, 0.0, false);
        widget["is_widget"] = json!(true);
        let mut n = Niri::default();
        feed(&mut n, translate(&mut seen, &state(json!([widget, win(4, -90000.0, false)]), "HDMI-A-1"), 1.0));
        assert!(n.win(9).is_none());
        assert_eq!(n.win(4).and_then(|w| w.ws), Some(2));
    }

    #[test]
    fn fullscreen_windows_are_listed_on_their_output() {
        let mut seen = Seen::default();
        let mut s = state(json!([]), "DP-1");
        s["fullscreen"] = json!([{"id": 5, "output": "HDMI-A-1", "app_id": "game", "title": "g", "pid": 3}]);
        let mut n = Niri::default();
        feed(&mut n, translate(&mut seen, &s, 1.0));
        assert_eq!(n.win(5).map(|w| (w.ws, w.app_id.as_str())), Some((Some(2), "game")));
    }

    #[test]
    fn window_actions_become_syndr_requests() {
        assert_eq!(requests(&json!({"FocusWindow": {"id": 3}})), vec![json!({"Focus": 3})]);
        assert_eq!(requests(&json!({"CloseWindow": {"id": 3}})), vec![json!({"Close": 3})]);
        assert_eq!(requests(&json!({"FullscreenWindow": {"id": 3}})), vec![json!({"Focus": 3}), json!({"Action": "toggle-fullscreen"})]);
        assert_eq!(requests(&json!({"MaximizeColumn": {"id": 3}}))[1], json!({"Action": "fit-window"}));
        assert!(requests(&json!({"MoveWindowToWorkspace": {"window_id": 3, "reference": {"Index": 9}}})).is_empty());
        assert!(requests(&json!({"FocusWorkspace": {"reference": {"Id": 1}}})).is_empty());
        assert!(requests(&json!("PickWindow")).is_empty());
    }
}
