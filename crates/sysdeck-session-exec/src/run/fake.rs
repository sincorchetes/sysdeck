use std::{collections::VecDeque, ffi::OsString, fs::File, io, os::fd::OwnedFd};

use super::*;

/// A machine that fakes every call, writes down the ones that matter and can be made to fail or
/// to drop privileges badly.
pub(super) struct Fake {
    pub(super) calls: Vec<String>,
    pub(super) effective_uid: u32,
    pub(super) account: Option<Account>,
    pub(super) descriptors: Vec<i32>,
    /// What is open across exec when it is looked at again, after the lookups of the user.
    pub(super) inherited: Vec<i32>,
    /// The parent that each look gives; the last one stays.
    pub(super) parents: VecDeque<u32>,
    pub(super) uids: Ids,
    pub(super) gids: Ids,
    pub(super) groups: Vec<u32>,
    /// The call that fails, by name.
    pub(super) fails: Option<&'static str>,
    /// The drop changes the effective id and leaves the saved one as it was.
    pub(super) leaves_saved_root: bool,
    /// The drop sets no groups.
    pub(super) ignores_groups: bool,
    pub(super) can_become_root_again: bool,
    pub(super) home_is_there: bool,
}

fn ana() -> Account {
    Account {
        uid: 1000,
        gid: 1000,
        groups: vec![1000, 10, 100],
        home: "/home/ana".into(),
    }
}

impl Fake {
    pub(super) fn new() -> Self {
        Self {
            calls: vec![],
            effective_uid: 0,
            account: Some(ana()),
            descriptors: vec![0, 1, 2],
            inherited: vec![],
            parents: VecDeque::from([500]),
            uids: Ids::all(0),
            gids: Ids::all(0),
            groups: vec![0],
            fails: None,
            leaves_saved_root: false,
            ignores_groups: false,
            can_become_root_again: false,
            home_is_there: true,
        }
    }

    fn step(&mut self, name: &'static str, what: String) -> io::Result<()> {
        self.calls.push(what);
        if self.fails == Some(name) {
            return Err(io::Error::other(format!("{name} was made to fail")));
        }
        Ok(())
    }
}

impl System for Fake {
    fn effective_uid(&self) -> u32 {
        self.effective_uid
    }

    fn open_descriptors(&self) -> io::Result<Vec<i32>> {
        Ok(self.descriptors.clone())
    }

    fn inherited_descriptors(&self) -> io::Result<Vec<i32>> {
        Ok(self.inherited.clone())
    }

    fn account(&mut self, _: &str) -> io::Result<Option<Account>> {
        Ok(self.account.clone())
    }

    fn parent(&mut self) -> u32 {
        if self.parents.len() > 1 {
            self.parents.pop_front().unwrap()
        } else {
            self.parents[0]
        }
    }

    fn set_groups(&mut self, groups: &[u32]) -> io::Result<()> {
        self.step("set_groups", format!("set_groups {groups:?}"))?;
        if !self.ignores_groups {
            self.groups = groups.to_vec();
        }
        Ok(())
    }

    fn set_gid(&mut self, gid: u32) -> io::Result<()> {
        self.step("set_gid", format!("set_gid {gid}"))?;
        self.gids = Ids::all(gid);
        Ok(())
    }

    fn set_uid(&mut self, uid: u32) -> io::Result<()> {
        self.step("set_uid", format!("set_uid {uid}"))?;
        self.uids = if self.leaves_saved_root {
            Ids {
                real: uid,
                effective: uid,
                saved: 0,
            }
        } else {
            Ids::all(uid)
        };
        Ok(())
    }

    fn uids(&mut self) -> io::Result<Ids> {
        Ok(self.uids)
    }

    fn gids(&mut self) -> io::Result<Ids> {
        Ok(self.gids)
    }

    fn groups(&mut self) -> io::Result<Vec<u32>> {
        Ok(self.groups.clone())
    }

    fn can_become_root_again(&mut self) -> bool {
        self.calls.push("can_become_root_again".to_owned());
        self.can_become_root_again
    }

    fn die_with_parent(&mut self) -> io::Result<()> {
        self.step("die_with_parent", "die_with_parent".to_owned())
    }

    fn new_session(&mut self) -> io::Result<()> {
        self.step("new_session", "new_session".to_owned())
    }

    fn change_directory(&mut self, path: &Path) -> io::Result<()> {
        self.calls.push(format!("chdir {}", path.display()));
        if path == Path::new("/") || self.home_is_there {
            Ok(())
        } else {
            Err(io::Error::other("no such directory"))
        }
    }

    fn journal_stream(&mut self, identifier: &str) -> io::Result<OwnedFd> {
        self.step("journal_stream", format!("journal_stream {identifier}"))?;
        Ok(File::open("/dev/null")?.into())
    }

    fn exec(&mut self, request: &Request, _: OwnedFd) -> io::Error {
        self.calls
            .push(format!("exec {}", request.program.to_string_lossy()));
        // The stream is the last thing before the session: nothing is opened after it.
        assert!(self.calls[self.calls.len() - 2].starts_with("journal_stream "));
        io::Error::other("exec was faked")
    }
}

fn request() -> Request {
    Request {
        user: "ana".to_owned(),
        program: OsString::from("/usr/bin/niri-session"),
        args: vec![],
        env: vec![],
        keep_input: false,
    }
}

pub(super) fn run_fake(fake: &mut Fake) -> Error {
    run(fake, &request())
}
