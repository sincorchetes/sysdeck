//! The group of each screen: made when the screen comes, withdrawn when it goes, and told what
//! its screen shows.

use std::collections::HashMap;

use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_group_handle_v1::{
    ExtWorkspaceGroupHandleV1, GroupCapabilities,
};
use sysdeck_compositor::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_handle_v1::{
    ExtWorkspaceHandleV1, State as Shown, WorkspaceCapabilities,
};
use sysdeck_compositor::reexports::wayland_server::backend::InvalidId;
use sysdeck_compositor::reexports::wayland_server::{Client, DisplayHandle, Resource};
use sysdeck_wm_tree::{OutputId, WORKSPACES, WorkspaceNumber};

use super::{Group, Handle, List, Pane};
use crate::state::State;

fn numbers() -> impl Iterator<Item = WorkspaceNumber> {
    (1..=WORKSPACES).filter_map(WorkspaceNumber::new)
}

/// How a workspace is told: the one a screen shows is active; an empty one that no screen shows
/// is hidden.
fn said(current: bool, occupied: bool) -> Shown {
    match (current, occupied) {
        (true, _) => Shown::Active,
        (false, true) => Shown::empty(),
        (false, false) => Shown::Hidden,
    }
}

/// What a screen is told of each workspace: `here` is what it shows, `elsewhere` what the other
/// screens show.
fn states(
    here: Option<WorkspaceNumber>,
    elsewhere: &[Option<WorkspaceNumber>],
    occupied: impl Fn(WorkspaceNumber) -> bool,
) -> Vec<Shown> {
    numbers()
        .map(|n| {
            let seen = elsewhere.contains(&Some(n));
            said(here == Some(n), seen || occupied(n))
        })
        .collect()
}

impl State {
    fn workspace_states_on(&self, screen: OutputId, screens: &[OutputId]) -> Vec<Shown> {
        let others: Vec<_> = screens
            .iter()
            .filter(|other| **other != screen)
            .map(|other| self.desktop.shown_on(*other))
            .collect();
        states(self.desktop.shown_on(screen), &others, |n| {
            self.desktop.is_occupied(n)
        })
    }

    /// Tells the bar what changed since it was last told: a group for a screen that came, and
    /// none for one that went, the screen each is for, and what each shows.
    pub fn tell_workspaces(&mut self) {
        if self.workspaces.lists.is_empty() {
            return;
        }
        let screens = self.screen_ids();
        let wanted: HashMap<OutputId, Vec<Shown>> = screens
            .iter()
            .map(|id| (*id, self.workspace_states_on(*id, &screens)))
            .collect();
        let outputs: HashMap<OutputId, Output> = screens
            .iter()
            .filter_map(|id| Some((*id, self.output(*id)?.clone())))
            .collect();
        let display = self.display.clone();
        for list in &mut self.workspaces.lists {
            let Some(client) = list.manager.client() else {
                continue;
            };
            let mut changed = retire(list, &screens);
            changed |= admit(list, &screens, &display, &client);
            changed |= point_at_outputs(list, &outputs, &client);
            changed |= update(list, &wanted);
            if changed {
                list.manager.done();
            }
        }
    }
}

/// Withdraws the groups of screens that went. True if there was one.
fn retire(list: &mut List, screens: &[OutputId]) -> bool {
    let before = list.panes.len();
    list.panes.retain(|pane| {
        let stays = screens.contains(&pane.output);
        if !stays {
            for handle in &pane.handles {
                pane.group.workspace_leave(handle);
                handle.removed();
            }
            pane.group.removed();
        }
        stays
    });
    list.panes.len() != before
}

/// Makes the group of each screen that has none. True if there was one.
fn admit(list: &mut List, screens: &[OutputId], display: &DisplayHandle, client: &Client) -> bool {
    let mut changed = false;
    for screen in screens {
        if list.panes.iter().any(|pane| pane.output == *screen) {
            continue;
        }
        match announce(&list.manager, display, client, *screen) {
            Ok(pane) => {
                list.panes.push(pane);
                changed = true;
            }
            Err(error) => eprintln!("sysdeck-wm: could not list the workspaces: {error}"),
        }
    }
    changed
}

/// Tells each group which `wl_output` it is for, as soon as the bar has it. True if one was.
fn point_at_outputs(list: &mut List, outputs: &HashMap<OutputId, Output>, client: &Client) -> bool {
    let mut changed = false;
    for pane in list.panes.iter_mut().filter(|pane| !pane.entered) {
        let bound = outputs
            .get(&pane.output)
            .and_then(|output| output.client_outputs(client).next());
        if let Some(bound) = bound {
            pane.group.output_enter(&bound);
            pane.entered = true;
            changed = true;
        }
    }
    changed
}

/// Tells the states that differ from the last time. True if there were any.
fn update(list: &mut List, wanted: &HashMap<OutputId, Vec<Shown>>) -> bool {
    let mut changed = false;
    for pane in &mut list.panes {
        let Some(now) = wanted.get(&pane.output).filter(|now| **now != pane.told) else {
            continue;
        };
        for (at, (handle, state)) in pane.handles.iter().zip(now).enumerate() {
            if pane.told.get(at) != Some(state) {
                handle.state(*state);
            }
        }
        pane.told.clone_from(now);
        changed = true;
    }
    changed
}

/// The group of a screen and every workspace in it; their states follow with the next `done`.
fn announce(
    manager: &sysdeck_compositor::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_manager_v1::ExtWorkspaceManagerV1,
    display: &DisplayHandle,
    client: &Client,
    output: OutputId,
) -> Result<Pane, InvalidId> {
    let version = manager.version();
    let group =
        client.create_resource::<ExtWorkspaceGroupHandleV1, _, State>(display, version, Group)?;
    manager.workspace_group(&group);
    group.capabilities(GroupCapabilities::empty());
    let handles = numbers()
        .map(|number| {
            let handle = client.create_resource::<ExtWorkspaceHandleV1, _, State>(
                display,
                version,
                Handle { number, output },
            )?;
            manager.workspace(&handle);
            handle.name(number.get().to_string());
            handle.capabilities(WorkspaceCapabilities::Activate);
            group.workspace_enter(&handle);
            Ok(handle)
        })
        .collect::<Result<Vec<_>, InvalidId>>()?;
    Ok(Pane {
        group,
        output,
        handles,
        told: Vec::new(),
        entered: false,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn number(n: u8) -> WorkspaceNumber {
        WorkspaceNumber::new(n).unwrap()
    }

    #[test]
    fn only_an_empty_workspace_that_is_not_shown_is_hidden() {
        assert_eq!(said(true, false), Shown::Active);
        assert_eq!(said(true, true), Shown::Active);
        assert_eq!(said(false, true), Shown::empty());
        assert_eq!(said(false, false), Shown::Hidden);
    }

    #[test]
    fn there_is_one_for_each_workspace_of_the_tree() {
        assert_eq!(numbers().count(), usize::from(WORKSPACES));
    }

    #[test]
    fn each_screen_is_told_its_own_workspace_as_the_active_one() {
        let (one, two) = (number(1), number(2));
        let occupied = |n: WorkspaceNumber| n == one;
        let left = states(Some(one), &[Some(two)], occupied);
        let right = states(Some(two), &[Some(one)], occupied);
        let active = |told: &[Shown]| told.iter().position(|s| *s == Shown::Active);
        assert_eq!(active(&left), Some(0));
        assert_eq!(active(&right), Some(1));
        // The one the other screen shows is listed on both, but is the active one only on its own.
        assert_eq!(left.get(1), Some(&Shown::empty()));
        assert_eq!(right.first(), Some(&Shown::empty()));
        // One that nobody shows and nothing is in is hidden on both.
        assert_eq!(left.get(2), Some(&Shown::Hidden));
        assert_eq!(right.get(2), Some(&Shown::Hidden));
    }
}
