//! The Tasks panel: CPU, memory, tasks and I/O of the running systemd services, read
//! from systemd's accounting properties over D-Bus, or every process (flat or as a
//! tree, each with its systemd unit) read from `/proc/<pid>`. Both sit under htop-style
//! meters of the whole machine (per-core CPU, memory, swap, load, uptime), also read
//! from `/proc`.

use sysdeck_panel::PanelView;

rust_i18n::i18n!("locales", fallback = "en-US");

mod cells;
mod cgroup_arrange;
mod cgroup_draw;
mod cgroup_filter;
mod cgroup_job;
mod cgroup_layout;
mod cgroup_procs;
mod cgroups;
mod cpu_graph;
mod detail;
mod detail_draw;
mod draw;
mod escalate;
mod graph;
mod history;
pub mod job;
mod limit_draw;
mod limit_prompt;
mod menu;
mod menu_draw;
mod meters;
mod net_meter;
mod nice;
mod nice_escalate;
mod nice_text;
mod panel;
mod pressure_meter;
mod proc_draw;
mod procs;
mod scope;
mod scope_job;
mod signal_text;
mod signals;
mod sort;
mod sparkline;
mod table;
mod trends;
mod unit_action;
mod unit_name;
mod unit_text;

pub use panel::{Message, TasksPanel, View};
pub use procs::ProcSort;
pub use scope::{Command, Scope, ScopeNote, ScopeReport};
pub use sort::SortKey;

/// Id that routes messages to this panel.
pub const ID: &str = "tasks";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(TasksPanel::new())
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }

    #[test]
    fn the_constructor_gives_the_tasks_panel() {
        assert_eq!(panel().id(), ID);
    }
}
