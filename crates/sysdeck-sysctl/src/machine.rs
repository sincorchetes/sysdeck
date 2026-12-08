//! What the machine has now: the value of each setting sysdeck knows, which profile its file
//! holds, and which later files win over it. All read from a root so tests use their own.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use sysdeck_core::sysctl::{FILE_NAME, FILE_PATH, keys::KEYS, parse, profile_of, split_line};

use crate::store::read_text;

/// Where `sysctl.d` files live, the ones that win over a same name first.
const FOLDERS: [&str; 3] = ["etc/sysctl.d", "run/sysctl.d", "usr/lib/sysctl.d"];
const MAX_FILES: usize = 128;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Machine {
    pub values: BTreeMap<String, String>,
    /// The profile applied from sysdeck, if its file holds any setting.
    pub applied: Option<String>,
    /// Keys a file applied after sysdeck's also sets, with the name of the file.
    pub overridden: BTreeMap<String, String>,
}

pub fn read(root: &Path) -> Machine {
    Machine {
        values: values(root),
        applied: applied(root),
        overridden: overridden(root),
    }
}

fn values(root: &Path) -> BTreeMap<String, String> {
    KEYS.iter()
        .filter_map(|(key, _)| {
            let path = root.join("proc/sys").join(key.replace('.', "/"));
            let text = read_text(&path).ok()?;
            let words: Vec<_> = text.split_whitespace().collect();
            let value = words.join(" ").chars().take(64).collect();
            Some(((*key).to_owned(), value))
        })
        .collect()
}

fn applied(root: &Path) -> Option<String> {
    let text = read_text(&root.join(FILE_PATH.trim_start_matches('/'))).ok()?;
    let name = profile_of(&text)?;
    (!parse(&text).settings.is_empty()).then(|| name.to_owned())
}

/// The files that are applied after sysdeck's, in the order they are applied.
fn later_files(root: &Path) -> BTreeMap<String, PathBuf> {
    let mut files = BTreeMap::new();
    for folder in FOLDERS {
        let Ok(entries) = fs::read_dir(root.join(folder)) else {
            continue;
        };
        for entry in entries.flatten().take(MAX_FILES) {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if name.ends_with(".conf") && name.as_str() > FILE_NAME {
                files.entry(name).or_insert_with(|| entry.path());
            }
        }
    }
    files
}

fn overridden(root: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for (name, path) in later_files(root).into_iter().take(MAX_FILES) {
        let Ok(text) = read_text(&path) else {
            continue;
        };
        let shown: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
        for (key, _) in text.lines().filter_map(split_line) {
            if sysdeck_core::sysctl::keys::rule(&key).is_some() {
                found.insert(key, shown.clone());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, path: &str, text: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn values_the_applied_profile_and_later_files_are_read() {
        let root = std::env::temp_dir().join(format!("sysdeck-machine-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        write(
            &root,
            "proc/sys/net/ipv4/tcp_rmem",
            "4096\t131072\t6291456\n",
        );
        write(
            &root,
            "etc/sysctl.d/90-sysdeck.conf",
            "# profile: server\n-vm.swappiness = 1\n",
        );
        write(
            &root,
            "usr/lib/sysctl.d/10-early.conf",
            "vm.swappiness = 60\n",
        );
        write(
            &root,
            "usr/lib/sysctl.d/99-late.conf",
            "vm.swappiness = 60\n",
        );
        let machine = read(&root);
        assert_eq!(machine.values["net.ipv4.tcp_rmem"], "4096 131072 6291456");
        assert_eq!(machine.applied.as_deref(), Some("server"));
        assert_eq!(machine.overridden["vm.swappiness"], "99-late.conf");
        write(&root, "etc/sysctl.d/90-sysdeck.conf", "# profile: none\n");
        assert_eq!(read(&root).applied, None);
    }
}
