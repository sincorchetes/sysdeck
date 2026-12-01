//! The Tasks panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::{host::HostUsage, usage::UnitUsage};
use sysdeck_panel::{Focus, Job, Load, PanelView, Scroll, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    cgroups::CgroupView,
    cpu_graph, draw,
    escalate::{Escalator, ViaService},
    history::History,
    job,
    nice::{KernelNice, NiceSetter},
    nice_escalate::{NiceEscalator, ViaPriorityService},
    procs::ProcessView,
    scope::Command,
    signals::{Kernel, SignalSender},
    sort::{self, SortKey},
    unit_action::{UnitController, ViaSystemd},
};

/// Orders to the process job that can wait for it at the same time.
const COMMANDS_QUEUED: usize = 4;

pub use types::{Message, View};

pub struct TasksPanel {
    /// The machine-wide meters above the table.
    pub(crate) host: Load<HostUsage>,
    /// The mean CPU use of the machine at each reading, for the graph.
    pub(crate) cpu_history: History,
    /// The services, already sorted by `sort`.
    pub(crate) usage: Load<Vec<UnitUsage>>,
    pub(crate) sort: SortKey,
    pub(crate) processes: ProcessView,
    pub(crate) cgroups: CgroupView,
    pub(crate) view: View,
    pub(crate) scroll: Scroll,
    /// Where the keys that switch the processes shown go; set when the job starts.
    pub(crate) commands: Option<mpsc::Sender<Command>>,
    /// How signals are sent: through the kernel, except in the tests.
    pub(crate) sender: Box<dyn SignalSender>,
    /// Who sends what the kernel refused: the signals service, except in the tests.
    pub(crate) escalator: Box<dyn Escalator>,
    /// How nicenesses are changed: through the kernel, except in the tests.
    pub(crate) nice_setter: Box<dyn NiceSetter>,
    /// Who sets what the kernel refused: the priority service, except in the tests.
    pub(crate) nice_escalator: Box<dyn NiceEscalator>,
    /// Who does an action on a unit: systemd, except in the tests.
    pub(crate) unit_controller: Box<dyn UnitController>,
}

impl Default for TasksPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl TasksPanel {
    pub fn new() -> Self {
        Self {
            host: Load::Idle,
            cpu_history: History::default(),
            usage: Load::Idle,
            sort: SortKey::default(),
            processes: ProcessView::default(),
            cgroups: CgroupView::default(),
            view: View::default(),
            scroll: Scroll::default(),
            commands: None,
            sender: Box::new(Kernel),
            escalator: Box::new(ViaService),
            nice_setter: Box::new(KernelNice),
            nice_escalator: Box::new(ViaPriorityService),
            unit_controller: Box::new(ViaSystemd),
        }
    }

    /// Goes back to the top of whatever the table shows, and to its first row.
    fn reset_position(&mut self) {
        self.scroll.reset();
        self.processes.selected = 0;
        self.cgroups.selected = 0;
    }

    /// Picks the next sort key of the current view and reorders what is already listed.
    fn cycle_sort(&mut self) {
        match self.view {
            View::Services => {
                self.sort = self.sort.next();
                if let Load::Ready(units) = &mut self.usage {
                    sort::sort(units, self.sort);
                }
            }
            View::Processes => self.processes.sort = self.processes.sort.next(),
            View::Cgroups => self.cgroups.sort = self.cgroups.sort.next(),
        }
        self.reset_position();
    }

    /// The tree of processes only exists in the process view, so asking for it from
    /// another view goes there with the tree on.
    fn toggle_tree(&mut self) {
        match self.view {
            View::Services | View::Cgroups => {
                self.view = View::Processes;
                self.processes.tree = true;
            }
            View::Processes => self.processes.tree = !self.processes.tree,
        }
        self.reset_position();
    }

    /// The filter only exists in the process view, so asking for it from the services
    /// goes there.
    fn start_filter(&mut self) {
        self.view = View::Processes;
        self.processes.editing = true;
        self.reset_position();
    }

    /// A key typed while the filter is being edited. Enter keeps the text, Esc drops it.
    fn edit_filter(&mut self, code: KeyCode) {
        let processes = &mut self.processes;
        match code {
            KeyCode::Char(c) => processes.filter.push(c),
            KeyCode::Backspace => {
                processes.filter.pop();
            }
            KeyCode::Enter => processes.editing = false,
            KeyCode::Esc => {
                processes.filter.clear();
                processes.editing = false;
            }
            _ => return,
        }
        self.reset_position();
    }
}

impl PanelView for TasksPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f0e4}"
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        self.shortcut_groups()
    }

    fn help(&self) -> Cow<'static, str> {
        if self.processes.editing {
            t!("help_filter")
        } else if self.menu_open() {
            self.menu_help()
        } else if self.processes.detail.is_some() {
            t!("help_detail")
        } else if self.view == View::Cgroups {
            t!("help_cgroups")
        } else {
            t!("help")
        }
    }

    /// The filter takes typed text, and the detail and the signal menu take the back
    /// keys (`Esc`, `h`, `q`) for themselves, so the shell must not act on them.
    fn captures_text(&self) -> bool {
        self.processes.editing || self.menu_open() || self.processes.detail.is_some()
    }

    /// Sampling starts when the panel is first shown, not at startup.
    fn on_open(&mut self) -> Vec<Job> {
        if self.usage != Load::Idle {
            return vec![];
        }
        self.usage = Load::Loading;
        self.host = Load::Loading;
        self.processes.list = Load::Loading;
        let (commands, receiver) = mpsc::channel(COMMANDS_QUEUED);
        self.commands = Some(commands);
        vec![
            job::usage_job(),
            job::host_job(),
            job::process_job(receiver),
        ]
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.processes.editing {
            self.edit_filter(code);
            return vec![];
        }
        if self.cgroups.limit.is_some() {
            return self.limit_key(code);
        }
        if self.cgroups.menu.is_some() {
            return self.unit_menu_key(code);
        }
        if self.processes.menu_open() {
            return self.menu_key(code);
        }
        if self.processes.detail.is_some() {
            self.detail_key(code);
            return vec![];
        }
        match code {
            KeyCode::Char('/') => self.start_filter(),
            KeyCode::Char('s') => self.cycle_sort(),
            KeyCode::Tab => return self.show(self.view.tabbed()),
            KeyCode::Char('c') => return self.toggle_cgroups(),
            KeyCode::Char('t') => self.toggle_tree(),
            other if self.view == View::Processes => self.process_key(other),
            other if self.view == View::Cgroups => self.cgroup_key(other),
            other => {
                self.scroll.handle_key(other);
            }
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Usage(Ok(mut units)) => {
                sort::sort(&mut units, self.sort);
                self.usage = Load::Ready(units);
            }
            Message::Usage(Err(reason)) => self.usage = Load::Failed(reason),
            Message::Cgroups(result) => self.cgroups.receive(result),
            Message::Processes(result) => self.processes.receive(result),
            Message::Scope(report) => self.change_scope(report),
            Message::Signalled(outcome) => self.processes.outcome = Some(outcome),
            Message::Reprioritized(outcome) => self.processes.nice_outcome = Some(outcome),
            Message::UnitActed(outcome) => self.cgroups.outcome = Some(outcome),
            Message::Host(result) => {
                self.host = match result {
                    Ok(host) => {
                        if let Some(mean) = cpu_graph::average(&host.cores) {
                            self.cpu_history.push(mean);
                        }
                        Load::Ready(host)
                    }
                    Err(reason) => Load::Failed(reason),
                }
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

mod cgroup_view;
mod navigation;
mod shortcuts;
mod types;
mod unit_menu;

#[cfg(test)]
mod cgroup_tests;
#[cfg(test)]
mod detail_tests;
#[cfg(test)]
mod escalate_tests;
#[cfg(test)]
mod filter_tests;
#[cfg(test)]
mod nice_escalate_tests;
#[cfg(test)]
mod nice_tests;
#[cfg(test)]
mod process_tests;
#[cfg(test)]
mod scope_tests;
#[cfg(test)]
mod shortcut_tests;
#[cfg(test)]
mod signal_tests;
#[cfg(test)]
mod tests;
