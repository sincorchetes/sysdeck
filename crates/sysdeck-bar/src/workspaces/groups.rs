//! The workspaces of each screen: the compositor puts them in one group for each screen, and
//! says which screen a group is for. What a workspace is told before it enters its group waits
//! apart.

use super::Workspaces;

/// More groups than the compositor has screens; further ones are not kept.
const MOST_GROUPS: usize = 16;

struct Group<K, G, O> {
    key: G,
    output: Option<O>,
    workspaces: Workspaces<K>,
}

pub struct Groups<K, G, O> {
    /// Told, but not in a group yet.
    staged: Workspaces<K>,
    groups: Vec<Group<K, G, O>>,
}

impl<K, G, O> Default for Groups<K, G, O> {
    fn default() -> Self {
        Self {
            staged: Workspaces::default(),
            groups: Vec::new(),
        }
    }
}

impl<K: PartialEq, G: PartialEq, O: PartialEq> Groups<K, G, O> {
    pub fn add_workspace(&mut self, key: K) {
        self.staged.add(key);
    }

    pub fn add_group(&mut self, key: G) {
        if self.groups.len() < MOST_GROUPS {
            self.groups.push(Group {
                key,
                output: None,
                workspaces: Workspaces::default(),
            });
        }
    }

    pub fn remove_group(&mut self, key: &G) {
        self.groups.retain(|group| group.key != *key);
    }

    /// The screen a group is for, or none any more.
    pub fn set_output(&mut self, key: &G, output: Option<O>) {
        if let Some(group) = self.groups.iter_mut().find(|group| group.key == *key) {
            group.output = output;
        }
    }

    /// A workspace belongs to a group from now on.
    pub fn enter(&mut self, group: &G, workspace: &K) {
        let taken = self.take(workspace);
        let found = self.groups.iter_mut().find(|g| g.key == *group);
        if let (Some(found), Some(workspace)) = (found, taken) {
            found.workspaces.put(workspace);
        }
    }

    /// A workspace is in no group any more, but is still there.
    pub fn leave(&mut self, workspace: &K) {
        if let Some(taken) = self.take(workspace) {
            self.staged.put(taken);
        }
    }

    pub fn name(&mut self, key: &K, name: &str) {
        self.staged.name(key, name);
        for group in &mut self.groups {
            group.workspaces.name(key, name);
        }
    }

    pub fn state(&mut self, key: &K, active: bool, hidden: bool) {
        self.staged.state(key, active, hidden);
        for group in &mut self.groups {
            group.workspaces.state(key, active, hidden);
        }
    }

    pub fn remove(&mut self, key: &K) {
        self.take(key);
        self.staged.remove(key);
    }

    /// The workspaces of a screen. A compositor that has one group for all says no screen for
    /// it: that one is for every screen.
    pub fn of(&self, output: &O) -> Option<&Workspaces<K>> {
        let found = self
            .groups
            .iter()
            .find(|group| group.output.as_ref() == Some(output));
        let for_all = || self.groups.iter().find(|group| group.output.is_none());
        found.or_else(for_all).map(|group| &group.workspaces)
    }

    fn take(&mut self, key: &K) -> Option<super::Workspace<K>> {
        let mut taken = self.staged.take(key);
        for group in &mut self.groups {
            taken = group.workspaces.take(key).or(taken);
        }
        taken
    }
}

#[cfg(test)]
mod tests;
