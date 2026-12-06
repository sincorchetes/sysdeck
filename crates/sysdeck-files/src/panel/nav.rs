//! Going from folder to folder, and what is asked of the disk on the way.

use std::path::{Path, PathBuf};

use rust_i18n::t;
use sysdeck_panel::Load;

use super::{FilesPanel, REMEMBERED};
use crate::{
    job::{Command, Role},
    model::{Listing, Preview, sort},
};

impl FilesPanel {
    /// Goes into `folder`: it is asked for, together with the one above it. What was under
    /// the cursor in the folder that is left is remembered.
    pub(crate) fn enter(&mut self, folder: PathBuf) {
        if let Some(name) = self.selected.take() {
            if self.remembered.len() >= REMEMBERED {
                self.remembered.clear();
            }
            self.remembered.insert(self.folder.clone(), name);
        }
        self.work.marks.clear();
        self.selected = self.remembered.get(&folder).cloned();
        self.folder = folder;
        self.entries = Load::Loading;
        self.above = None;
        self.reset_preview();
        self.read_folders();
    }

    /// Asks for the folder and the one above it.
    fn read_folders(&mut self) {
        let (id, path) = (self.id(), self.folder.clone());
        self.wanted.current = id;
        self.send(Command::List {
            id,
            path,
            role: Role::Current,
        });
        let id = self.id();
        self.wanted.above = id;
        match self.folder.parent().map(Path::to_path_buf) {
            Some(path) => {
                self.send(Command::List {
                    id,
                    path,
                    role: Role::Parent,
                });
            }
            None => self.above = None,
        }
    }

    /// Goes up to the folder above, with the cursor on the one it came from.
    pub(super) fn up(&mut self) {
        let Some(parent) = self.folder.parent().map(Path::to_path_buf) else {
            self.notice = Some(t!("at_the_root").into_owned());
            return;
        };
        let came_from = self
            .folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        self.enter(parent);
        if came_from.is_some() {
            self.selected = came_from;
        }
    }

    /// Goes into the folder under the cursor, or opens the file.
    pub(super) fn down(&mut self) {
        let Some(entry) = self.current() else {
            return;
        };
        if entry.is_folder() {
            let folder = self.folder.join(&entry.name);
            self.enter(folder);
        } else {
            self.open_current(false);
        }
    }

    /// Reads the folder again, keeping the cursor where it is.
    pub(super) fn reload(&mut self) {
        self.reset_preview();
        self.read_folders();
    }

    fn reset_preview(&mut self) {
        self.preview = Preview::Nothing;
        self.preview_error = None;
        self.wanted.previewed = None;
        self.wanted.preview = 0;
    }

    /// Asks for what the entry under the cursor looks like, unless it is already known.
    pub(super) fn preview_current(&mut self) {
        let Some(entry) = self.current() else {
            self.reset_preview();
            return;
        };
        let (path, kind) = (self.folder.join(&entry.name), entry.kind);
        if self.wanted.previewed.as_ref() == Some(&path) {
            return;
        }
        self.preview = Preview::Nothing;
        self.preview_error = None;
        let id = self.id();
        self.wanted.preview = id;
        self.wanted.previewed = Some(path.clone());
        self.send(Command::Preview { id, path, kind });
    }

    /// A folder was read: it is sorted, and the cursor goes where it was, or to the first.
    pub(super) fn listed(&mut self, id: u64, role: Role, result: Result<Listing, String>) {
        match role {
            Role::Current if id == self.wanted.current => match result {
                Ok(mut listing) => {
                    sort(&mut listing.entries, self.sort);
                    self.entries = Load::Ready(listing);
                    self.settle_cursor();
                }
                Err(reason) => self.entries = Load::Failed(reason),
            },
            Role::Parent if id == self.wanted.above => {
                self.above = result.ok().map(|mut listing| {
                    sort(&mut listing.entries, self.sort);
                    listing
                });
            }
            _ => {}
        }
    }

    /// After a folder is read, the cursor is on the entry it was on if that is still there,
    /// and on the first one if not.
    fn settle_cursor(&mut self) {
        let names: Vec<String> = self.visible().iter().map(|e| e.name.clone()).collect();
        let keep = self.selected.clone().filter(|name| names.contains(name));
        match keep.or_else(|| names.first().cloned()) {
            Some(name) => self.select(name),
            None => self.reset_preview(),
        }
    }

    /// A preview arrived: it is shown if it is the one that was asked for last.
    pub(super) fn previewed(&mut self, id: u64, result: Result<Preview, String>) {
        if id != self.wanted.preview {
            return;
        }
        match result {
            Ok(preview) => self.preview = preview,
            Err(reason) => self.preview_error = Some(reason),
        }
    }

    /// Orders the folders again, with the cursor where it was.
    pub(super) fn resort(&mut self) {
        let by = self.sort;
        if let Load::Ready(listing) = &mut self.entries {
            sort(&mut listing.entries, by);
        }
        if let Some(listing) = &mut self.above {
            sort(&mut listing.entries, by);
        }
    }
}
