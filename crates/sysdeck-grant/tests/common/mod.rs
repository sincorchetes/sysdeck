//! A machine in a folder: the rules of the package where the package puts them, an `/etc/group`
//! with the groups of the services, and a stand-in for `systemd-tmpfiles` that applies the modes
//! of a file of rules under that folder. The tests run as an ordinary user, who cannot give a file
//! to another group, so the group of the services is a number that is either nobody's (nothing is
//! held by it: a machine before `enable`) or the user's own (everything is held by it: a machine
//! where an older package gave the grants at install).

#![allow(dead_code, clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use sysdeck_grant::rules::{self, Kind};
use sysdeck_grant::{Grant, Layout, Tmpfiles};
use sysdeck_testutil::TempDir;

pub const GROUPS: [&str; 9] = [
    "sysdeck-group",
    "sysdeck-repo",
    "sysdeck-net",
    "sysdeck-selinux",
    "sysdeck-sysctl",
    "sysdeck-logind",
    "sysdeck-power",
    "sysdeck-fan",
    "sysdeck-gpu",
];
/// A group that holds nothing in the folder of a test.
pub const NOBODYS: u32 = 4_000_000_000;

pub struct Rig {
    pub dir: TempDir,
    pub layout: Layout,
}

pub fn packaged(grant: Grant) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packaging/grants")
        .join(format!("{}.conf", grant.name()))
}

impl Rig {
    /// A machine where the groups of the services have the number `gid`.
    pub fn new(gid: u32) -> Self {
        let dir = TempDir::new("grant");
        let own = fs::metadata(dir.path()).unwrap();
        let layout = Layout {
            root: dir.path().to_owned(),
            owner: own.uid(),
            root_gid: own.gid(),
            ..Layout::system()
        };
        let rig = Self { dir, layout };
        let mut groups = String::from("root:x:0:\n");
        for group in GROUPS {
            groups.push_str(&format!("{group}:x:{gid}:\n"));
        }
        rig.put("/etc/group", 0o644, &groups);
        for grant in Grant::ALL {
            let text = fs::read_to_string(packaged(grant)).unwrap();
            rig.put(rig.layout.source(grant).to_str().unwrap(), 0o644, &text);
        }
        rig
    }

    /// Before any grant: nothing is held by the groups of the services.
    pub fn fresh() -> Self {
        Self::new(NOBODYS)
    }

    /// After an older package: everything is held by the group of the services.
    pub fn given_at_install() -> Self {
        let probe = TempDir::new("grant-gid");
        Self::new(fs::metadata(probe.path()).unwrap().gid())
    }

    pub fn at(&self, path: &str) -> PathBuf {
        self.layout.outside(Path::new(path))
    }

    pub fn put(&self, path: &str, mode: u32, text: &str) {
        let at = self.at(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(&at, text).unwrap();
        fs::set_permissions(&at, PermissionsExt::from_mode(mode)).unwrap();
    }

    pub fn folder(&self, path: &str, mode: u32) {
        let at = self.at(path);
        fs::create_dir_all(&at).unwrap();
        fs::set_permissions(&at, PermissionsExt::from_mode(mode)).unwrap();
    }

    pub fn mode(&self, path: &str) -> u32 {
        fs::symlink_metadata(self.at(path)).unwrap().mode() & 0o7777
    }

    pub fn exists(&self, path: &str) -> bool {
        fs::symlink_metadata(self.at(path)).is_ok()
    }

    pub fn applied(&self, grant: Grant) -> String {
        format!("/etc/tmpfiles.d/sysdeck-{}.conf", grant.name())
    }

    pub fn record(&self, grant: Grant) -> String {
        format!("/var/lib/sysdeck/grants/{}.before", grant.name())
    }

    pub fn fake(&self) -> Fake {
        Fake {
            root: self.dir.path().to_owned(),
            calls: Vec::new(),
            fail: None,
        }
    }
}

/// Stands in for `systemd-tmpfiles --create FILE`: the modes of the rules, on what is under the
/// root. It cannot give a group, as the tests cannot.
pub struct Fake {
    root: PathBuf,
    pub calls: Vec<PathBuf>,
    /// Ends as a failure, after having applied the rules, with this to say.
    pub fail: Option<String>,
}

impl Fake {
    fn under(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    fn matches(&self, rule: &rules::Rule) -> Vec<PathBuf> {
        let Some((folder, end)) = rule.pattern() else {
            return vec![self.under(&rule.path)];
        };
        let Ok(entries) = fs::read_dir(self.under(folder)) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                !name.starts_with('.') && name.ends_with(end)
            })
            .map(|entry| entry.path())
            .collect()
    }
}

impl Tmpfiles for Fake {
    fn create(&mut self, file: &Path) -> Result<(), String> {
        self.calls.push(file.to_owned());
        let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
        for rule in rules::parse(&text).map_err(|fault| fault.to_string())? {
            for path in self.matches(&rule) {
                match rule.kind {
                    Kind::File if !path.exists() => fs::write(&path, b"").unwrap(),
                    Kind::Folder => fs::create_dir_all(&path).unwrap(),
                    _ => {}
                }
                if path.exists() {
                    fs::set_permissions(&path, PermissionsExt::from_mode(rule.mode)).unwrap();
                }
            }
        }
        self.fail.clone().map_or(Ok(()), Err)
    }
}
