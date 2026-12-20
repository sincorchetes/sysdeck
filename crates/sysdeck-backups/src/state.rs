//! Where the person is in the backups and what is waiting for them. No drawing, no bus and no
//! clock: keys become changes here and, when something has to be asked, a `Command`.
//!
//! A restore is pinned when it is asked for (`Pin`), and the pin is what is confirmed and what is
//! sent: a list that is read again, or a folder that is left, cannot change it.

use sysdeck_panel::Load;

use crate::model::{Delivered, Entry, Failure, Kind, Listing, Pin, Snapshot};

/// What the panel has to ask of the backups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Snapshots,
    Tree { snapshot: String, path: String },
    Restore(Pin),
}

/// A folder that was left on the way in, as it was.
#[derive(Debug)]
struct Step {
    path: String,
    id: Option<String>,
    tree: Load<Listing<Entry>, Failure>,
    cursor: usize,
}

/// Inside a snapshot: the folder that is open and the way back.
#[derive(Debug)]
pub struct Place {
    pub snapshot: Snapshot,
    pub path: String,
    pub tree: Load<Listing<Entry>, Failure>,
    /// The id of the open folder: there is none for the top of the snapshot.
    id: Option<String>,
    back: Vec<Step>,
    from: usize,
}

/// Why a key did nothing, said once and gone with the next key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    NothingToRestore,
    OpenASnapshot,
    RestoreGoing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done { name: String, delivered: Delivered },
    Failed(Failure),
    Hint(Hint),
}

#[derive(Debug)]
pub struct Browser {
    pub snapshots: Load<Listing<Snapshot>, Failure>,
    pub place: Option<Place>,
    pub cursor: usize,
    pub confirm: Option<Pin>,
    pub running: Option<Pin>,
    pub outcome: Option<Outcome>,
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            snapshots: Load::Idle,
            place: None,
            cursor: 0,
            confirm: None,
            running: None,
            outcome: None,
        }
    }
}

impl Browser {
    pub fn load_snapshots(&mut self) -> Command {
        self.snapshots = Load::Loading;
        Command::Snapshots
    }

    /// Reads again what is on screen. A question that waits and a restore that goes are not touched.
    pub fn reload(&mut self) -> Command {
        let Some(place) = self.place.as_mut() else {
            return self.load_snapshots();
        };
        place.tree = Load::Loading;
        Command::Tree {
            snapshot: place.snapshot.id.clone(),
            path: place.path.clone(),
        }
    }

    /// How many rows are on screen.
    pub fn len(&self) -> usize {
        match &self.place {
            None => match &self.snapshots {
                Load::Ready(list) => list.rows.len(),
                _ => 0,
            },
            Some(place) => match &place.tree {
                Load::Ready(list) => list.rows.len(),
                _ => 0,
            },
        }
    }

    pub fn step(&mut self, by: isize) {
        let last = self.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }

    pub fn move_to(&mut self, row: usize) {
        self.cursor = row.min(self.len().saturating_sub(1));
    }

    pub fn entry(&self) -> Option<&Entry> {
        match &self.place.as_ref()?.tree {
            Load::Ready(list) => list.rows.get(self.cursor),
            _ => None,
        }
    }

    /// Goes into the snapshot or the folder that the cursor is on.
    pub fn enter(&mut self) -> Option<Command> {
        let Some(place) = self.place.as_mut() else {
            let Load::Ready(list) = &self.snapshots else {
                return None;
            };
            let snapshot = list.rows.get(self.cursor)?.clone();
            let command = Command::Tree {
                snapshot: snapshot.id.clone(),
                path: "/".into(),
            };
            self.place = Some(Place {
                snapshot,
                path: "/".into(),
                tree: Load::Loading,
                id: None,
                back: Vec::new(),
                from: self.cursor,
            });
            self.cursor = 0;
            return Some(command);
        };
        let Load::Ready(list) = &place.tree else {
            return None;
        };
        let entry = list.rows.get(self.cursor)?.clone();
        if entry.kind != Kind::Folder {
            return None;
        }
        let path = join(&place.path, &entry.name);
        let step = Step {
            path: std::mem::replace(&mut place.path, path.clone()),
            id: place.id.replace(entry.id),
            tree: std::mem::replace(&mut place.tree, Load::Loading),
            cursor: self.cursor,
        };
        place.back.push(step);
        self.cursor = 0;
        Some(Command::Tree {
            snapshot: place.snapshot.id.clone(),
            path,
        })
    }

    /// Goes back one folder, or out of the snapshot.
    pub fn up(&mut self) {
        let Some(place) = self.place.as_mut() else {
            return;
        };
        match place.back.pop() {
            Some(step) => {
                (place.path, place.id, place.tree) = (step.path, step.id, step.tree);
                self.cursor = step.cursor;
            }
            None => {
                self.cursor = place.from;
                self.place = None;
            }
        }
    }

    /// `r`: pins the entry under the cursor and waits for the answer to the question.
    pub fn ask_restore(&mut self) {
        self.outcome = None;
        if self.running.is_some() {
            self.outcome = Some(Outcome::Hint(Hint::RestoreGoing));
            return;
        }
        let Some(place) = self.place.as_ref() else {
            self.outcome = Some(Outcome::Hint(Hint::OpenASnapshot));
            return;
        };
        let Some(entry) = self.entry().filter(|entry| entry.restorable()) else {
            self.outcome = Some(Outcome::Hint(Hint::NothingToRestore));
            return;
        };
        self.confirm = Some(Pin {
            snapshot: place.snapshot.id.clone(),
            path: join(&place.path, &entry.name),
            id: entry.id.clone(),
            name: entry.name.clone(),
        });
    }

    /// The answer to the question: `yes` sends what was pinned, anything else drops it.
    pub fn answer(&mut self, yes: bool) -> Option<Command> {
        let pin = self.confirm.take()?;
        if !yes {
            return None;
        }
        self.outcome = None;
        self.running = Some(pin.clone());
        Some(Command::Restore(pin))
    }

    pub fn took_snapshots(&mut self, read: Result<Listing<Snapshot>, Failure>) {
        self.snapshots = match read {
            Ok(list) => Load::Ready(list),
            Err(failure) => Load::Failed(failure),
        };
        if self.place.is_none() {
            self.move_to(self.cursor);
        }
    }

    /// A folder that arrives only counts if it is the one that is open: the person may have left.
    pub fn took_tree(&mut self, snapshot: &str, path: &str, read: Result<Listing<Entry>, Failure>) {
        let Some(place) = self.place.as_mut() else {
            return;
        };
        if place.snapshot.id != snapshot || place.path != path {
            return;
        }
        place.tree = match read {
            Ok(list) => Load::Ready(list),
            Err(failure) => Load::Failed(failure),
        };
        self.move_to(self.cursor);
    }

    /// The end of the restore that goes; the answer of any other is not this panel's.
    pub fn restored(&mut self, pin: &Pin, read: Result<Delivered, Failure>) {
        if self.running.as_ref() != Some(pin) {
            return;
        }
        self.running = None;
        self.outcome = Some(match read {
            Ok(delivered) => Outcome::Done {
                name: pin.name.clone(),
                delivered,
            },
            Err(failure) => Outcome::Failed(failure),
        });
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder == "/" {
        format!("/{name}")
    } else {
        format!("{folder}/{name}")
    }
}

#[cfg(test)]
mod tests;
