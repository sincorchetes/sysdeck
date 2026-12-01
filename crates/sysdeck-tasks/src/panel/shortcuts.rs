//! The keys of the Tasks panel for the help modal, grouped, and depending on the view.
//!
//! The line at the bottom keeps the few that matter; this is all of them. A key that is
//! listed here has to be one the panel answers to: the tests check the list against the
//! keys the panel really handles.

use rust_i18n::t;
use sysdeck_panel::{Shortcut, ShortcutGroup};

use super::{TasksPanel, View};

impl TasksPanel {
    /// Every key of the view that is shown, then those that change the view, then those
    /// of the menus and prompts that open from it.
    pub(super) fn shortcut_groups(&self) -> Vec<ShortcutGroup> {
        let mut groups = vec![match self.view {
            View::Services => services(),
            View::Processes => processes(),
            View::Cgroups => cgroups(),
        }];
        groups.push(views());
        groups.push(menus());
        groups
    }
}

fn services() -> ShortcutGroup {
    ShortcutGroup::new(
        t!("shortcuts.services.title"),
        vec![
            Shortcut::new("j/k PgUp/PgDn", t!("shortcuts.services.move")),
            Shortcut::new("U", t!("shortcuts.services.unit")),
            Shortcut::new("L", t!("shortcuts.services.limit")),
        ],
    )
}

fn processes() -> ShortcutGroup {
    ShortcutGroup::new(
        t!("shortcuts.processes.title"),
        vec![
            Shortcut::new("j/k PgUp/PgDn", t!("shortcuts.processes.move")),
            Shortcut::new("Enter", t!("shortcuts.processes.details")),
            Shortcut::new("K", t!("shortcuts.processes.signal")),
            Shortcut::new("N", t!("shortcuts.processes.priority")),
            Shortcut::new("a", t!("shortcuts.processes.all")),
            Shortcut::new("o", t!("shortcuts.processes.mine")),
        ],
    )
}

fn cgroups() -> ShortcutGroup {
    ShortcutGroup::new(
        t!("shortcuts.cgroups.title"),
        vec![
            Shortcut::new("j/k PgUp/PgDn", t!("shortcuts.cgroups.move")),
            Shortcut::new("Enter", t!("shortcuts.cgroups.enter")),
            Shortcut::new("Space", t!("shortcuts.cgroups.fold")),
            Shortcut::new("U", t!("shortcuts.cgroups.unit")),
            Shortcut::new("L", t!("shortcuts.cgroups.limit")),
            Shortcut::new("K", t!("shortcuts.cgroups.signal")),
            Shortcut::new("N", t!("shortcuts.cgroups.priority")),
            Shortcut::new("p", t!("shortcuts.cgroups.processes")),
            Shortcut::new("i", t!("shortcuts.cgroups.active")),
            Shortcut::new("a", t!("shortcuts.cgroups.all")),
            Shortcut::new("o", t!("shortcuts.cgroups.mine")),
        ],
    )
}

/// The keys that work in every view.
fn views() -> ShortcutGroup {
    ShortcutGroup::new(
        t!("shortcuts.views.title"),
        vec![
            Shortcut::new("Tab", t!("shortcuts.views.tab")),
            Shortcut::new("c", t!("shortcuts.views.cgroups")),
            Shortcut::new("t", t!("shortcuts.views.tree")),
            Shortcut::new("/", t!("shortcuts.views.filter")),
            Shortcut::new("s", t!("shortcuts.views.sort")),
        ],
    )
}

/// What the menus and prompts that open from a process or a cgroup answer to.
fn menus() -> ShortcutGroup {
    ShortcutGroup::new(
        t!("shortcuts.menus.title"),
        vec![
            Shortcut::new("j/k", t!("shortcuts.menus.move")),
            Shortcut::new("Enter", t!("shortcuts.menus.choose")),
            Shortcut::new("y/Enter", t!("shortcuts.menus.confirm")),
            Shortcut::new("n/Esc", t!("shortcuts.menus.back")),
        ],
    )
}
