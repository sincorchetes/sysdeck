//! What a shortcut of `wm.conf` can do: a closed list of words, each one of the actions the
//! built-in shortcuts have, and `exec`. Nothing else is understood.

use sysdeck_wm_tree::{Axis, Direction, Layout, WorkspaceNumber};

use crate::keys::Action;
use crate::shot::Shot;
use crate::swipe::Step;

fn direction(word: Option<&String>) -> Result<Direction, String> {
    match word.map(String::as_str) {
        Some("left") => Ok(Direction::Left),
        Some("right") => Ok(Direction::Right),
        Some("up") => Ok(Direction::Up),
        Some("down") => Ok(Direction::Down),
        _ => Err("a direction is left, right, up or down".to_owned()),
    }
}

fn workspace(word: Option<&String>) -> Result<WorkspaceNumber, String> {
    word.and_then(|word| word.parse::<u8>().ok())
        .and_then(WorkspaceNumber::new)
        .ok_or_else(|| "a workspace is a number from 1 to 10".to_owned())
}

/// The action the words say. `exec` keeps its program and arguments in `commands` and is
/// told by its place there.
pub fn action(words: &[String], commands: &mut Vec<Vec<String>>) -> Result<Action, String> {
    let (verb, rest) = words.split_first().ok_or("an action is missing")?;
    let extra = |what: &str| format!("{verb} takes {what}");
    let one = rest.first();
    let alone = |action: Action| match rest.is_empty() {
        true => Ok(action),
        false => Err(extra("nothing more")),
    };
    match verb.as_str() {
        "focus" => Ok(Action::Focus(direction(one)?)),
        "move" => Ok(Action::Move(direction(one)?)),
        "resize" => Ok(Action::Resize(direction(one)?)),
        "split" => match one.map(String::as_str) {
            Some("horizontal") => Ok(Action::Split(Axis::Horizontal)),
            Some("vertical") => Ok(Action::Split(Axis::Vertical)),
            _ => Err("split is horizontal or vertical".to_owned()),
        },
        "layout" => match one.map(String::as_str) {
            Some("horizontal") => Ok(Action::Layout(Layout::SplitHorizontal)),
            Some("vertical") => Ok(Action::Layout(Layout::SplitVertical)),
            Some("stacking") => Ok(Action::Layout(Layout::Stacking)),
            Some("tabbed") => Ok(Action::Layout(Layout::Tabbed)),
            _ => Err("a layout is horizontal, vertical, stacking or tabbed".to_owned()),
        },
        "workspace" => Ok(Action::Show(workspace(one)?)),
        "move-to-workspace" => Ok(Action::SendTo(workspace(one)?)),
        "screenshot" => match one.map(String::as_str) {
            Some("area") => Ok(Action::Screenshot(Shot::Area)),
            Some("screen") => Ok(Action::Screenshot(Shot::Screen)),
            Some("window") => Ok(Action::Screenshot(Shot::Window)),
            _ => Err("a screenshot is of the area, the screen or the window".to_owned()),
        },
        "terminal" => alone(Action::Terminal),
        "launcher" => alone(Action::Launcher),
        "clipboard" => alone(Action::Clipboard),
        "session" => alone(Action::Session),
        "lock" => alone(Action::Lock),
        "close" => alone(Action::Close),
        "float" => alone(Action::Float),
        "fullscreen" => alone(Action::Fullscreen),
        "focus-mode" => alone(Action::FocusMode),
        "project" => alone(Action::Project),
        "scratchpad" => alone(Action::Scratchpad),
        "move-to-scratchpad" => alone(Action::ToScratchpad),
        "resize-mode" => alone(Action::ResizeMode(true)),
        "quit" => alone(Action::Quit),
        "next-layout" => alone(Action::NextLayout),
        "next-workspace" => alone(Action::Step(Step::Next)),
        "previous-workspace" => alone(Action::Step(Step::Previous)),
        "exec" => {
            if rest.is_empty() {
                return Err("exec needs a program".to_owned());
            }
            commands.push(rest.to_vec());
            Ok(Action::Exec(commands.len().saturating_sub(1)))
        }
        other => Err(format!("{other} is not an action")),
    }
}
