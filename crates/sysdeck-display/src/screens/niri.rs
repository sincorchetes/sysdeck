//! niri's socket: one JSON line asked, one JSON line answered. What it says is untrusted, so
//! sizes and counts are bounded and names must be plain.

use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    file,
    model::{Compositor, Kind, Mode, Screen, Settings, Transform},
};

const MAX_REPLY: u64 = 256 * 1024;
const MAX_SCREENS: usize = 16;
const MAX_MODES: usize = 256;
const MAX_NAME: usize = 32;
const MAX_LABEL: usize = 80;
const PATIENCE: Duration = Duration::from_secs(3);

pub struct Niri {
    socket: PathBuf,
    /// `outputs.kdl`, where a confirmed change is saved.
    saved_in: Option<PathBuf>,
}

impl Niri {
    pub fn at(socket: PathBuf, saved_in: Option<PathBuf>) -> Self {
        Self { socket, saved_in }
    }

    /// The running niri, if this session is one.
    pub fn of_session() -> Option<Self> {
        let socket = PathBuf::from(std::env::var_os("NIRI_SOCKET")?);
        socket
            .is_absolute()
            .then(|| Self::at(socket, file::of_user()))
    }

    fn ask(&self, request: &Value) -> Result<Value, String> {
        let error = |e: std::io::Error| e.to_string();
        let mut stream = UnixStream::connect(&self.socket).map_err(error)?;
        stream.set_read_timeout(Some(PATIENCE)).map_err(error)?;
        stream.set_write_timeout(Some(PATIENCE)).map_err(error)?;
        writeln!(stream, "{request}").map_err(error)?;
        let mut reply = String::new();
        BufReader::new(stream.take(MAX_REPLY))
            .read_line(&mut reply)
            .map_err(error)?;
        let mut reply: Value = serde_json::from_str(&reply).map_err(|e| e.to_string())?;
        if let Some(reason) = reply.get("Err").and_then(Value::as_str) {
            return Err(clean(reason));
        }
        reply
            .get_mut("Ok")
            .map(Value::take)
            .ok_or_else(|| "niri answered something else".to_owned())
    }
}

impl Compositor for Niri {
    fn screens(&self) -> Result<Vec<Screen>, String> {
        let reply = self.ask(&json!("Outputs"))?;
        let outputs = reply
            .get("Outputs")
            .and_then(Value::as_object)
            .ok_or("niri listed no outputs")?;
        let mut screens: Vec<Screen> = outputs.values().filter_map(screen).collect();
        screens.sort_by(|a, b| a.name.cmp(&b.name));
        screens.truncate(MAX_SCREENS);
        Ok(screens)
    }

    fn apply(&self, name: &str, settings: &Settings) -> Result<(), String> {
        for action in actions(settings) {
            let reply = self.ask(&json!({"Output": {"output": name, "action": action}}))?;
            if reply.get("OutputConfigChanged").and_then(Value::as_str) != Some("Applied") {
                return Err("the monitor is not there".to_owned());
            }
        }
        Ok(())
    }

    fn keep(&self, name: &str, settings: &Settings) -> Result<(), String> {
        let path = self.saved_in.as_ref();
        let path = path.ok_or("there is no home to save it in")?;
        file::save(path, name, settings).map_err(|e| e.to_string())
    }
}

fn actions(settings: &Settings) -> Vec<Value> {
    if !settings.on {
        return vec![json!("Off")];
    }
    let mode = settings.mode.map_or(
        json!("Automatic"),
        |m| json!({"Specific": {"width": m.width, "height": m.height, "refresh": m.hertz()}}),
    );
    let scale = settings
        .scale
        .map_or(json!("Automatic"), |s| json!({"Specific": s}));
    let position = settings.position.map_or(
        json!("Automatic"),
        |(x, y)| json!({"Specific": {"x": x, "y": y}}),
    );
    vec![
        json!("On"),
        json!({"Mode": {"mode": mode}}),
        json!({"Scale": {"scale": scale}}),
        json!({"Transform": {"transform": settings.transform.wire()}}),
        json!({"Position": {"position": position}}),
    ]
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_LABEL)
        .collect()
}

/// A connector name that can go into a request and a configuration file as it is.
pub fn is_plain_name(name: &str) -> bool {
    (1..=MAX_NAME).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn mode(value: &Value) -> Option<Mode> {
    let number = |key| value.get(key).and_then(Value::as_u64);
    let found = Mode {
        width: number("width")?.try_into().ok()?,
        height: number("height")?.try_into().ok()?,
        refresh: number("refresh_rate")?.try_into().ok()?,
    };
    (found.width > 0 && found.height > 0 && found.refresh > 0).then_some(found)
}

fn screen(output: &Value) -> Option<Screen> {
    let text = |key| output.get(key).and_then(Value::as_str).unwrap_or_default();
    let name = text("name");
    if !is_plain_name(name) {
        return None;
    }
    let listed = output.get("modes").and_then(Value::as_array)?;
    let modes: Vec<Option<Mode>> = listed.iter().take(MAX_MODES).map(mode).collect();
    let current = output
        .get("current_mode")
        .and_then(Value::as_u64)
        .and_then(|at| modes.get(usize::try_from(at).ok()?).copied().flatten());
    Some(Screen {
        kind: Kind::Niri,
        name: name.to_owned(),
        label: clean(&format!("{} {}", text("make"), text("model"))),
        modes: modes.into_iter().flatten().collect(),
        current,
        current_scale: now(output.get("logical"), current).scale,
        now: now(output.get("logical"), current),
    })
}

/// A monitor that is off has no `logical` part.
fn now(logical: Option<&Value>, mode: Option<Mode>) -> Settings {
    let logical = logical.filter(|l| !l.is_null());
    let number = |key| {
        logical?
            .get(key)?
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
    };
    Settings {
        on: logical.is_some(),
        mode,
        scale: logical
            .and_then(|l| l.get("scale")?.as_f64())
            .filter(|s| *s > 0.0 && *s <= 10.0),
        transform: logical
            .and_then(|l| l.get("transform")?.as_str())
            .map(Transform::from_wire)
            .unwrap_or_default(),
        position: number("x").zip(number("y")),
        side: None,
        size: None,
        rate: None,
    }
}

#[cfg(test)]
mod tests;
