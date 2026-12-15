//! The menu of an app of the tray that is open: which entries show, which one is chosen, and
//! what a key or the pointer does to it. It draws nothing, see `picture::menu` for that.

use sysdeck_core::bar_indicators::Indicator;
use sysdeck_tray::{Address, Entry, Kind};

mod owner;
pub mod shape;

pub use owner::Owner;
pub use shape::{Hit, Shape};

/// What a key does to the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
}

/// What came of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing that shows changed.
    Same,
    /// The menu has to be drawn again.
    Changed,
    /// The entry with this id was chosen: the app is told and the menu closes.
    Click(i32),
    /// The slider with this id was moved a step down (`-1`) or up (`1`); the menu stays.
    Adjust(i32, i8),
    /// The submenu of the entry with this id is not known: the app is asked for it, and the
    /// answer goes to [`Open::fill`].
    Fill(i32),
    Close,
}

/// How many panels are open at most: a menu that goes on without end cannot fill the screen.
const MOST_LEVELS: usize = 12;

pub struct Open {
    pub owner: Owner,
    root: Entry,
    /// What each entry id of an indicator's menu stands for, as it was read (never the order
    /// the server lists things in now).
    pub pins: Vec<String>,
    /// The entry that `Left` and `Right` change instead of opening or closing a panel.
    slider: Option<i32>,
    /// Which entry of each panel opened the next one.
    chain: Vec<usize>,
    /// The chosen entry of each panel: one more than `chain` has.
    chosen: Vec<Option<usize>>,
}

impl Open {
    pub fn new(address: Address, path: String, root: Entry) -> Self {
        Self::of(Owner::Tray { address, path }, root, None)
    }

    /// The menu of an indicator, with the entry `slider` (if any) moved by `Left` and `Right`.
    pub fn indicator(
        which: Indicator,
        root: Entry,
        slider: Option<i32>,
        pins: Vec<String>,
    ) -> Self {
        Self {
            pins,
            ..Self::of(Owner::Indicator(which), root, slider)
        }
    }

    fn of(owner: Owner, root: Entry, slider: Option<i32>) -> Self {
        Self {
            owner,
            root,
            slider,
            pins: Vec::new(),
            chain: Vec::new(),
            chosen: vec![None],
        }
    }

    /// The app of the tray this menu is of, and where its menu is.
    pub fn tray(&self) -> Option<(&Address, &str)> {
        match &self.owner {
            Owner::Tray { address, path } => Some((address, path)),
            Owner::Indicator(_) => None,
        }
    }

    /// The same menu with its entries read again: what was chosen stays chosen.
    pub fn refreshed(&mut self, root: Entry, pins: Vec<String>) {
        self.pins = pins;
        self.root = root;
        self.chain.clear();
        self.chosen.truncate(1);
    }

    pub fn levels(&self) -> usize {
        self.chain.len() + 1
    }

    /// The entries of the panel `level`, which is the root one for 0.
    pub fn entries(&self, level: usize) -> &[Entry] {
        if level >= self.levels() {
            return &[];
        }
        let mut entries = &self.root.children[..];
        for &at in self.chain.iter().take(level) {
            entries = entries.get(at).map_or(&[][..], |e| &e.children[..]);
        }
        entries
    }

    pub fn chosen(&self, level: usize) -> Option<usize> {
        self.chosen.get(level).copied().flatten()
    }

    /// The pointer is over an entry: it is chosen, and its submenu opens if it has one.
    pub fn hover(&mut self, level: usize, index: usize) -> Outcome {
        if !self.can_choose(level, index) {
            return Outcome::Same;
        }
        let entry = &self.entries(level)[index];
        let deeper = level + 1 < MOST_LEVELS;
        let (opens, lazy) = (deeper && !entry.children.is_empty(), deeper && entry.lazy);
        let same =
            self.chosen(level) == Some(index) && (self.levels() == level + 1 + usize::from(opens));
        if same && !lazy {
            return Outcome::Same;
        }
        self.chain.truncate(level);
        self.chosen.truncate(level + 1);
        self.chosen[level] = Some(index);
        if opens {
            self.chain.push(index);
            self.chosen.push(None);
        }
        match self.entry_mut(level, index) {
            // Asked once: until the app answers the entry has no submenu to open.
            Some(entry) if entry.lazy && deeper => {
                entry.lazy = false;
                Outcome::Fill(entry.id)
            }
            _ => Outcome::Changed,
        }
    }

    fn entry_mut(&mut self, level: usize, index: usize) -> Option<&mut Entry> {
        if level >= self.levels() {
            return None;
        }
        let mut entries = &mut self.root.children;
        for &at in self.chain.iter().take(level) {
            entries = &mut entries.get_mut(at)?.children;
        }
        entries.get_mut(index)
    }

    /// The app said what is under the entry `id`, which shows in a panel of the menu. If it is
    /// still the chosen one, its submenu opens.
    pub fn fill(&mut self, id: i32, children: Vec<Entry>) -> Outcome {
        let found = (0..self.levels()).find_map(|level| {
            let at = self.entries(level).iter().position(|e| e.id == id)?;
            Some((level, at))
        });
        let Some((level, at)) = found else {
            return Outcome::Same;
        };
        let opens = !children.is_empty()
            && self.chosen(level) == Some(at)
            && self.levels() == level + 1
            && level + 1 < MOST_LEVELS;
        if let Some(entry) = self.entry_mut(level, at) {
            entry.children = children;
            entry.lazy = false;
        }
        if opens {
            self.chain.push(at);
            self.chosen.push(None);
        }
        Outcome::Changed
    }

    /// The entry is pressed: an entry that does something is chosen for good; one with a
    /// submenu opens it.
    pub fn press(&mut self, level: usize, index: usize) -> Outcome {
        if !self.can_choose(level, index) {
            return Outcome::Same;
        }
        let entry = &self.entries(level)[index];
        if self.slider == Some(entry.id) {
            // A slider is moved, not pressed.
            return Outcome::Same;
        }
        if entry.children.is_empty() && !entry.lazy {
            return Outcome::Click(entry.id);
        }
        self.hover(level, index)
    }

    pub fn key(&mut self, key: Key) -> Outcome {
        let level = self.levels() - 1;
        match key {
            Key::Escape => Outcome::Close,
            Key::Down => self.step(level, true),
            Key::Up => self.step(level, false),
            Key::Right | Key::Left => match self.slider_chosen(level) {
                Some(id) => Outcome::Adjust(id, if key == Key::Right { 1 } else { -1 }),
                None if key == Key::Right => self.open_chosen(level),
                None => self.close_last(level),
            },
            Key::Enter => self
                .chosen(level)
                .map_or(Outcome::Same, |at| self.press_and_enter(level, at)),
        }
    }

    /// The id of the slider, if it is the entry chosen in the panel `level`.
    fn slider_chosen(&self, level: usize) -> Option<i32> {
        let entry = self.entries(level).get(self.chosen(level)?)?;
        self.slider.filter(|id| *id == entry.id)
    }

    fn press_and_enter(&mut self, level: usize, index: usize) -> Outcome {
        let outcome = self.press(level, index);
        self.select_first(level + 1);
        outcome
    }

    fn can_choose(&self, level: usize, index: usize) -> bool {
        self.entries(level)
            .get(index)
            .is_some_and(|e| e.enabled && e.kind == Kind::Normal)
    }

    /// The next entry that can be chosen, going round the panel.
    fn step(&mut self, level: usize, down: bool) -> Outcome {
        let count = self.entries(level).len();
        let from = self.chosen(level);
        let found = (0..count)
            .map(|n| {
                if down {
                    (from.map_or(0, |f| f + 1) + n) % count
                } else {
                    (from.map_or(count - 1, |f| f + count - 1) + count - n) % count
                }
            })
            .find(|&at| self.can_choose(level, at));
        match found {
            Some(at) => {
                self.chain.truncate(level);
                self.chosen.truncate(level + 1);
                self.chosen[level] = Some(at);
                Outcome::Changed
            }
            None => Outcome::Same,
        }
    }

    fn open_chosen(&mut self, level: usize) -> Outcome {
        let Some(at) = self.chosen(level) else {
            return Outcome::Same;
        };
        let entry = &self.entries(level)[at];
        if self.levels() > level + 1 || (entry.children.is_empty() && !entry.lazy) {
            return Outcome::Same;
        }
        if entry.lazy {
            return self.hover(level, at);
        }
        self.chain.push(at);
        self.chosen.push(None);
        self.select_first(level + 1);
        Outcome::Changed
    }

    fn close_last(&mut self, level: usize) -> Outcome {
        if level == 0 {
            return Outcome::Same;
        }
        self.chain.pop();
        self.chosen.pop();
        Outcome::Changed
    }

    fn select_first(&mut self, level: usize) {
        if level >= self.levels() {
            return;
        }
        if let Some(first) = (0..self.entries(level).len()).find(|&at| self.can_choose(level, at)) {
            self.chosen[level] = Some(first);
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod slider_tests;
