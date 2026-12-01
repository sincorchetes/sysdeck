//! The keys of a panel, as the help modal of the shell lists them.
//!
//! The one-line help at the bottom says the few keys that matter right now; a panel with
//! as many keys as Tasks has cannot fit them there. This is the full list, grouped by
//! what the keys are for, with its own words in the language of the panel.

/// One key, or a few that do the same, and what they do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    /// As the user reads it: `j/k`, `Enter`, `Ctrl-C`.
    pub keys: String,
    pub what: String,
}

impl Shortcut {
    pub fn new(keys: impl Into<String>, what: impl Into<String>) -> Self {
        Self {
            keys: keys.into(),
            what: what.into(),
        }
    }
}

/// Keys that belong together: those of a view, or of a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutGroup {
    pub title: String,
    pub shortcuts: Vec<Shortcut>,
}

impl ShortcutGroup {
    pub fn new(title: impl Into<String>, shortcuts: Vec<Shortcut>) -> Self {
        Self {
            title: title.into(),
            shortcuts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_keeps_its_keys_and_its_words() {
        let shortcut = Shortcut::new("j/k", "move");

        assert_eq!(shortcut.keys, "j/k");
        assert_eq!(shortcut.what, "move");
    }

    #[test]
    fn a_group_keeps_its_title_and_its_shortcuts_in_order() {
        let group = ShortcutGroup::new(
            "Moving",
            vec![Shortcut::new("j", "down"), Shortcut::new("k", "up")],
        );

        assert_eq!(group.title, "Moving");
        let keys: Vec<&str> = group.shortcuts.iter().map(|s| s.keys.as_str()).collect();
        assert_eq!(keys, ["j", "k"]);
    }

    #[test]
    fn things_that_say_the_same_are_equal() {
        assert_eq!(Shortcut::new("q", "quit"), Shortcut::new("q", "quit"));
        assert_ne!(Shortcut::new("q", "quit"), Shortcut::new("q", "leave"));
    }
}
