//! The workspaces as the compositor tells them. `K` is what a workspace is asked by.

mod groups;

pub use groups::Groups;

/// More than the compositor has; further ones are not kept.
const MOST: usize = 32;
/// The longest name drawn.
const NAME: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace<K> {
    pub key: K,
    pub name: String,
    pub active: bool,
    /// Empty and not shown: not worth a place on the bar.
    pub hidden: bool,
}

#[derive(Debug)]
pub struct Workspaces<K> {
    list: Vec<Workspace<K>>,
}

impl<K> Default for Workspaces<K> {
    fn default() -> Self {
        Self { list: Vec::new() }
    }
}

impl<K: PartialEq> Workspaces<K> {
    pub fn add(&mut self, key: K) {
        if self.list.len() < MOST {
            self.list.push(Workspace {
                key,
                name: String::new(),
                active: false,
                hidden: false,
            });
        }
    }

    pub fn name(&mut self, key: &K, name: &str) {
        if let Some(workspace) = self.find(key) {
            workspace.name = name.chars().take(NAME).collect();
        }
    }

    pub fn state(&mut self, key: &K, active: bool, hidden: bool) {
        if let Some(workspace) = self.find(key) {
            workspace.active = active;
            workspace.hidden = hidden;
        }
    }

    pub fn remove(&mut self, key: &K) {
        self.list.retain(|workspace| workspace.key != *key);
    }

    /// The ones with a place on the bar, in the order they were told.
    pub fn shown(&self) -> impl Iterator<Item = &Workspace<K>> {
        self.list.iter().filter(|workspace| !workspace.hidden)
    }

    /// Takes one out, with what is known of it.
    fn take(&mut self, key: &K) -> Option<Workspace<K>> {
        let at = self
            .list
            .iter()
            .position(|workspace| workspace.key == *key)?;
        Some(self.list.remove(at))
    }

    /// Puts one in, if there is room.
    fn put(&mut self, workspace: Workspace<K>) {
        if self.list.len() < MOST {
            self.list.push(workspace);
        }
    }

    fn find(&mut self, key: &K) -> Option<&mut Workspace<K>> {
        self.list.iter_mut().find(|workspace| workspace.key == *key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(workspaces: &Workspaces<u32>) -> Vec<&str> {
        workspaces.shown().map(|w| w.name.as_str()).collect()
    }

    #[test]
    fn hidden_and_removed_ones_have_no_place() {
        let mut workspaces = Workspaces::default();
        for (key, name) in [(1, "1"), (2, "2"), (3, "3")] {
            workspaces.add(key);
            workspaces.name(&key, name);
        }
        workspaces.state(&1, true, false);
        workspaces.state(&2, false, true);
        assert_eq!(names(&workspaces), ["1", "3"]);
        assert!(workspaces.shown().next().is_some_and(|w| w.active));

        workspaces.remove(&1);
        assert_eq!(names(&workspaces), ["3"]);
    }

    #[test]
    fn what_comes_from_outside_is_bounded() {
        let mut workspaces = Workspaces::default();
        (0..100).for_each(|key| workspaces.add(key));
        assert_eq!(workspaces.shown().count(), MOST);
        workspaces.name(&0, "a very long name");
        assert_eq!(names(&workspaces).first(), Some(&"a very l"));
    }
}
