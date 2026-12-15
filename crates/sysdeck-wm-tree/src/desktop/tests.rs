//! The tree is written as text to compare it: `H[1 V[2* 3]]` is a row with window 1 and a
//! column with windows 2 and 3, where `*` marks the focused one. `S` is stacked and `T` tabbed.

mod arrange;
mod floating;
mod fullscreen;
mod mirror;
mod moving;
mod outputs;
mod placing;
mod resizing;
mod scratchpad;
mod show_on;

use super::*;
use crate::node::{Container, Node};

fn write(container: &Container, focused: bool) -> String {
    let letter = match container.layout {
        Layout::SplitHorizontal => 'H',
        Layout::SplitVertical => 'V',
        Layout::Stacking => 'S',
        Layout::Tabbed => 'T',
    };
    let children: Vec<String> = container
        .children
        .iter()
        .enumerate()
        .map(|(index, child)| {
            let focused = focused && index == container.focused;
            match child {
                Node::Window(id) if focused => format!("{}*", id.0),
                Node::Window(id) => id.0.to_string(),
                Node::Container(inner) => write(inner, focused),
            }
        })
        .collect();
    format!("{letter}[{}]", children.join(" "))
}

fn tree(desktop: &Desktop) -> String {
    write(&desktop.shown().unwrap().tiled, true)
}

fn with_windows(count: u64) -> Desktop {
    let mut desktop = Desktop::default();
    for id in 1..=count {
        desktop.open(WindowId(id)).unwrap();
    }
    desktop
}

fn number(number: u8) -> WorkspaceNumber {
    WorkspaceNumber::new(number).unwrap()
}
