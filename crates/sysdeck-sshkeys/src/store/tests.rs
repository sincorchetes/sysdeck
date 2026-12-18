use std::{
    fs,
    os::unix::fs::{MetadataExt, symlink},
    path::PathBuf,
};

use sysdeck_testutil::TempDir;

use super::*;
use crate::{
    model::{MAX_FILE, MAX_NAME, Private},
    secret::Passphrase,
};

/// A new folder of our own, with a name nobody can guess, that goes away when the test ends,
/// also when it fails.
pub(crate) struct Folder(
    pub PathBuf,
    /// Removes the folder when it is dropped.
    #[allow(dead_code)]
    TempDir,
);

impl Folder {
    pub(crate) fn new() -> Self {
        let dir = TempDir::new("sshkeys");
        Self(dir.path().to_owned(), dir)
    }

    /// The temporary files of a replacement that are still there.
    fn temporaries(&self) -> Vec<String> {
        fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".sysdeck-tmp"))
            .collect()
    }
}

pub(crate) fn spec(name: &str, passphrase: &str) -> Spec {
    Spec {
        name: name.into(),
        kind: Kind::Ed25519,
        comment: "ana@laptop".into(),
        passphrase: Passphrase::new(passphrase),
    }
}

fn mode(path: &std::path::Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o777
}

#[test]
fn a_key_is_made_with_the_rights_of_a_key_and_listed() {
    let folder = Folder::new();
    let key = generate(&folder.0, &spec("id_ed25519", "")).unwrap();
    assert_eq!(key.name, "id_ed25519");
    assert_eq!(key.kind, "ed25519");
    assert_eq!(key.comment, "ana@laptop");
    assert_eq!(key.private, Private::Open);
    assert!(key.fingerprint.starts_with("SHA256:") && key.fingerprint.len() > 40);
    assert!(key.public_line.starts_with("ssh-ed25519 ") && key.public_line.ends_with("ana@laptop"));
    assert_eq!(mode(&folder.0.join("id_ed25519")), 0o600);
    assert_eq!(mode(&folder.0.join("id_ed25519.pub")), 0o644);
    assert_eq!(list(&folder.0).unwrap(), [key]);
}

#[test]
fn a_key_with_a_passphrase_is_locked_and_says_so() {
    let folder = Folder::new();
    let key = generate(&folder.0, &spec("locked", "correct horse")).unwrap();
    assert_eq!(key.private, Private::Locked);
    let text = fs::read_to_string(folder.0.join("locked")).unwrap();
    assert!(text.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"));
}

#[test]
fn the_other_kinds_are_made_too() {
    let folder = Folder::new();
    let mut ecdsa = spec("e", "");
    ecdsa.kind = Kind::EcdsaP256;
    assert_eq!(generate(&folder.0, &ecdsa).unwrap().kind, "ecdsa-p256");
}

#[test]
fn what_is_there_is_never_replaced() {
    let folder = Folder::new();
    fs::write(folder.0.join("mine"), "precious").unwrap();
    assert_eq!(generate(&folder.0, &spec("mine", "")), Err(Error::Exists));
    assert_eq!(
        fs::read_to_string(folder.0.join("mine")).unwrap(),
        "precious"
    );
    fs::write(folder.0.join("only_pub.pub"), "x").unwrap();
    assert_eq!(
        generate(&folder.0, &spec("only_pub", "")),
        Err(Error::Exists)
    );
    symlink("/nonexistent", folder.0.join("dangling")).unwrap();
    assert_eq!(
        generate(&folder.0, &spec("dangling", "")),
        Err(Error::Exists)
    );
}

#[test]
fn a_name_is_a_plain_file_name() {
    let folder = Folder::new();
    let long = "k".repeat(MAX_NAME + 1);
    for name in [
        "", ".hidden", "a/b", "../x", "x.pub", "sp ace", "n\u{e9}", "x\n", &long,
    ] {
        assert_eq!(
            generate(&folder.0, &spec(name, "")),
            Err(Error::BadName),
            "{name:?}"
        );
    }
    assert!(is_name("id_rsa.old-2") && is_name(&"k".repeat(MAX_NAME)));
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
}

#[test]
fn a_folder_that_is_not_there_is_made_private_for_the_user() {
    let folder = Folder::new();
    let inner = folder.0.join("ssh");
    generate(&inner, &spec("k", "")).unwrap();
    assert_eq!(mode(&inner), 0o700);
    assert_eq!(list(&folder.0.join("nothing")).unwrap(), []);
}

#[test]
fn what_is_not_a_key_is_not_listed() {
    let folder = Folder::new();
    for (name, text) in [
        ("config", "Host *\n  User ana\n"),
        ("known_hosts", "github.com ssh-ed25519 AAAA\n"),
        ("authorized_keys", "ssh-ed25519 AAAA x\n"),
        ("junk.pub", "not a key"),
        ("fake", "-----BEGIN OPENSSH PRIVATE KEY-----\nnope\n"),
    ] {
        fs::write(folder.0.join(name), text).unwrap();
    }
    fs::create_dir(folder.0.join("dir")).unwrap();
    fs::write(folder.0.join("big"), vec![b'a'; MAX_FILE as usize + 1]).unwrap();
    assert_eq!(list(&folder.0).unwrap(), []);
}

#[test]
fn a_link_is_never_followed() {
    let folder = Folder::new();
    let other = Folder::new();
    generate(&other.0, &spec("real", "")).unwrap();
    symlink(other.0.join("real"), folder.0.join("linked")).unwrap();
    symlink(other.0.join("real.pub"), folder.0.join("linked.pub")).unwrap();
    assert_eq!(list(&folder.0).unwrap(), []);
}

#[test]
fn a_private_key_without_its_public_half_is_listed_and_a_public_one_alone_too() {
    let folder = Folder::new();
    let key = generate(&folder.0, &spec("both", "")).unwrap();
    fs::rename(folder.0.join("both.pub"), folder.0.join("pub_only.pub")).unwrap();
    fs::copy(folder.0.join("both"), folder.0.join("private_only")).unwrap();
    let keys = list(&folder.0).unwrap();
    let names: Vec<_> = keys.iter().map(|k| (k.name.as_str(), k.private)).collect();
    assert_eq!(
        names,
        [
            ("both", Private::Open),
            ("private_only", Private::Open),
            ("pub_only", Private::Missing)
        ]
    );
    assert!(keys.iter().all(|k| k.fingerprint == key.fingerprint));
}

#[test]
fn deleting_asks_for_the_key_the_user_saw_and_removes_both_files() {
    let folder = Folder::new();
    let key = generate(&folder.0, &spec("k", "")).unwrap();
    let other = generate(&folder.0, &spec("other", "")).unwrap();
    assert_eq!(
        delete(&folder.0, "k", &other.fingerprint),
        Err(Error::Changed)
    );
    assert!(folder.0.join("k").exists());
    assert_eq!(
        delete(&folder.0, "gone", &key.fingerprint),
        Err(Error::Missing)
    );
    assert_eq!(
        delete(&folder.0, "../k", &key.fingerprint),
        Err(Error::BadName)
    );
    delete(&folder.0, "k", &key.fingerprint).unwrap();
    assert!(!folder.0.join("k").exists() && !folder.0.join("k.pub").exists());
    assert_eq!(list(&folder.0).unwrap(), [other]);
}

#[test]
fn a_comment_changes_in_the_public_file_only() {
    let folder = Folder::new();
    let key = generate(&folder.0, &spec("k", "pass")).unwrap();
    let private = fs::read(folder.0.join("k")).unwrap();
    set_comment(&folder.0, "k", &key.fingerprint, "  work\u{7} laptop ").unwrap();
    let now = list(&folder.0).unwrap().remove(0);
    assert_eq!(now.comment, "work  laptop");
    assert_eq!(now.fingerprint, key.fingerprint);
    assert_eq!(fs::read(folder.0.join("k")).unwrap(), private);
    assert_eq!(mode(&folder.0.join("k.pub")), 0o644);
    assert_eq!(
        set_comment(&folder.0, "k", "SHA256:other", "x"),
        Err(Error::Changed)
    );
    assert_eq!(folder.temporaries(), Vec::<String>::new());
}

#[test]
fn a_passphrase_is_put_changed_and_taken_off() {
    let folder = Folder::new();
    let key = generate(&folder.0, &spec("k", "")).unwrap();
    let none = Passphrase::default();
    let first = Passphrase::new("first");
    let second = Passphrase::new("second");
    let state = || list(&folder.0).unwrap().remove(0).private;

    change_passphrase(&folder.0, "k", &key.fingerprint, &none, &first).unwrap();
    assert_eq!(state(), Private::Locked);
    assert_eq!(mode(&folder.0.join("k")), 0o600);
    assert_eq!(
        change_passphrase(&folder.0, "k", &key.fingerprint, &second, &second),
        Err(Error::Passphrase)
    );
    assert_eq!(
        change_passphrase(&folder.0, "k", &key.fingerprint, &none, &second),
        Err(Error::Passphrase)
    );
    change_passphrase(&folder.0, "k", &key.fingerprint, &first, &second).unwrap();
    change_passphrase(&folder.0, "k", &key.fingerprint, &second, &none).unwrap();
    assert_eq!(state(), Private::Open);
    let after = list(&folder.0).unwrap().remove(0);
    assert_eq!(
        (after.fingerprint, after.comment),
        (key.fingerprint, key.comment)
    );
    assert_eq!(folder.temporaries(), Vec::<String>::new());
}

#[test]
fn a_passphrase_cannot_be_changed_where_there_is_no_private_key() {
    let folder = Folder::new();
    let key = generate(&folder.0, &spec("k", "")).unwrap();
    fs::remove_file(folder.0.join("k")).unwrap();
    let none = Passphrase::default();
    assert_eq!(
        change_passphrase(&folder.0, "k", &key.fingerprint, &none, &none),
        Err(Error::NoPrivate)
    );
}

#[test]
fn a_file_planted_at_the_old_fixed_name_of_the_temporary_is_never_written_through() {
    let folder = Folder::new();
    let key = generate(&folder.0, &spec("k", "")).unwrap();
    let elsewhere = folder.0.join("elsewhere");
    fs::write(&elsewhere, "keep").unwrap();
    for planted in [".k.pub.sysdeck-tmp", ".k.sysdeck-tmp"] {
        symlink(&elsewhere, folder.0.join(planted)).unwrap();
    }
    set_comment(&folder.0, "k", &key.fingerprint, "mine").unwrap();
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "keep");
    assert_eq!(list(&folder.0).unwrap()[0].comment, "mine");
}

#[test]
fn the_name_of_a_temporary_file_is_beside_the_file_and_never_the_same_twice() {
    let path = std::path::Path::new("/home/ana/.ssh/id");
    let (first, second) = (write::temporary_for(path), write::temporary_for(path));
    assert_ne!(first, second);
    assert_eq!(first.parent(), path.parent());
    let name = first.file_name().unwrap().to_string_lossy();
    assert!(
        name.starts_with(".id.") && name.ends_with(".sysdeck-tmp"),
        "{name}"
    );
    // Sixteen hexadecimal digits between the two.
    assert_eq!(name.len(), ".id.".len() + 16 + ".sysdeck-tmp".len());
}

#[test]
fn a_passphrase_never_shows_in_a_debug() {
    let text = format!("{:?}", spec("k", "very secret"));
    assert!(!text.contains("secret"), "{text}");
}
