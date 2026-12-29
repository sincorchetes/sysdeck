//! A folder that its group can write: allowed only when the group is the owner's private one,
//! read from account files that a test writes, and never when it lists anyone else.

use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

use sysdeck_testutil::TempDir;

use super::*;

/// A folder the group can write, with a package in it, and the accounts of the test.
struct Place {
    dir: TempDir,
    file: PathBuf,
    uid: u32,
    gid: u32,
}

impl Place {
    fn new(mode: u32) -> Self {
        let dir = TempDir::new("private");
        let sub = dir.path().join("sub");
        fs::create_dir(&sub).unwrap();
        fs::set_permissions(&sub, fs::Permissions::from_mode(mode)).unwrap();
        let file = sub.join("a.deb");
        fs::write(&file, "package").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        let found = fs::metadata(&sub).unwrap();
        Self {
            dir,
            file,
            uid: found.uid(),
            gid: found.gid(),
        }
    }

    fn accounts(&self, passwd: &str, group: &str) -> Trust {
        let (passwd_file, group_file) = (
            self.dir.path().join("passwd"),
            self.dir.path().join("group"),
        );
        fs::write(&passwd_file, passwd).unwrap();
        fs::write(&group_file, group).unwrap();
        Trust::through(&std::env::temp_dir()).with_accounts(&passwd_file, &group_file)
    }

    /// The accounts of a user with a private group: just the owner, alone in their group.
    fn private(&self) -> Trust {
        self.accounts(&self.own_account(), &self.own_group(""))
    }

    fn own_account(&self) -> String {
        format!("me:x:{}:{}::/home/me:/bin/sh\n", self.uid, self.gid)
    }

    fn own_group(&self, members: &str) -> String {
        format!("mine:x:{}:{members}\n", self.gid)
    }

    fn take(&self, trust: &Trust) -> Result<(), Problem> {
        Pin::take(&self.file, trust).map(|_| ())
    }
}

#[test]
fn a_folder_of_a_private_group_that_the_group_can_write_is_accepted() {
    let place = Place::new(0o770);
    assert_eq!(place.take(&place.private()), Ok(()));
    let listing_the_owner = place.accounts(&place.own_account(), &place.own_group("me"));
    assert_eq!(place.take(&listing_the_owner), Ok(()));
}

#[test]
fn the_same_folder_is_refused_without_account_files_that_say_it_is_private() {
    let place = Place::new(0o770);
    let nowhere = Trust::through(&std::env::temp_dir());
    assert_eq!(place.take(&nowhere), Err(Problem::Unsafe));
    let missing = Path::new("/nonexistent/accounts");
    let trust = nowhere.with_accounts(missing, missing);
    assert_eq!(place.take(&trust), Err(Problem::Unsafe));
}

#[test]
fn a_folder_that_everyone_can_write_is_refused_even_with_a_private_group() {
    for open in [0o777, 0o707, 0o772] {
        let place = Place::new(open);
        assert_eq!(
            place.take(&place.private()),
            Err(Problem::Unsafe),
            "{open:o}"
        );
    }
}

#[test]
fn a_folder_the_group_cannot_write_needs_no_account_at_all() {
    let place = Place::new(0o750);
    let nowhere = Trust::through(&std::env::temp_dir());
    assert_eq!(place.take(&nowhere), Ok(()));
}

#[test]
fn a_group_with_another_member_is_refused() {
    let place = Place::new(0o770);
    for members in ["mallory", "me,mallory", "mallory,me"] {
        let trust = place.accounts(&place.own_account(), &place.own_group(members));
        assert_eq!(place.take(&trust), Err(Problem::Unsafe), "{members}");
    }
}

#[test]
fn a_group_that_is_the_main_group_of_another_account_is_refused() {
    let place = Place::new(0o770);
    let passwd = format!(
        "{}mallory:x:4001:{}::/h:/bin/sh\n",
        place.own_account(),
        place.gid
    );
    let trust = place.accounts(&passwd, &place.own_group(""));
    assert_eq!(place.take(&trust), Err(Problem::Unsafe));
}

#[test]
fn a_group_that_is_not_the_main_group_of_the_owner_is_refused() {
    let place = Place::new(0o770);
    let passwd = format!("me:x:{}:{}::/home/me:/bin/sh\n", place.uid, place.gid + 1);
    let trust = place.accounts(&passwd, &place.own_group(""));
    assert_eq!(place.take(&trust), Err(Problem::Unsafe));
}

#[test]
fn a_group_file_that_is_hostile_or_too_big_is_refused() {
    let place = Place::new(0o770);
    let gid = place.gid;
    let hostile = [
        format!("mine:x:{gid}:\nmine2:x:{gid}:\n"),
        format!("mine:x:{gid}\n"),
        format!("+::0:\nmine:x:{gid}:\n"),
        "#".repeat(MAX_ACCOUNT_BYTES + 1),
        String::new(),
    ];
    for group in hostile {
        let trust = place.accounts(&place.own_account(), &group);
        assert_eq!(place.take(&trust), Err(Problem::Unsafe), "{:.40}", group);
    }
}

#[test]
fn a_group_that_becomes_shared_after_the_file_was_pinned_is_refused_before_the_install() {
    let place = Place::new(0o770);
    let trust = place.private();
    let pin = Pin::take(&place.file, &trust).unwrap();
    assert_eq!(pin.verify(&place.file), Ok(()));
    let group = place.dir.path().join("group");
    fs::write(&group, place.own_group("mallory")).unwrap();
    assert_eq!(pin.verify(&place.file), Err(Problem::Unsafe));
}

#[test]
fn a_file_that_its_group_can_write_is_taken_only_when_the_group_is_private() {
    let place = Place::new(0o750);
    fs::set_permissions(&place.file, fs::Permissions::from_mode(0o664)).unwrap();
    assert_eq!(place.take(&place.private()), Ok(()));
    let shared = place.accounts(&place.own_account(), &place.own_group("me,mallory"));
    assert_eq!(place.take(&shared), Err(Problem::Unsafe));
    let nowhere = Trust::through(&std::env::temp_dir());
    assert_eq!(place.take(&nowhere), Err(Problem::Unsafe));
}

#[test]
fn a_file_of_a_private_group_that_becomes_shared_after_it_was_pinned_is_refused() {
    let place = Place::new(0o750);
    fs::set_permissions(&place.file, fs::Permissions::from_mode(0o664)).unwrap();
    let pin = Pin::take(&place.file, &place.private()).unwrap();
    let group = place.dir.path().join("group");
    fs::write(&group, place.own_group("mallory")).unwrap();
    assert_eq!(pin.verify(&place.file), Err(Problem::Unsafe));
}

/// Gives `path` an access list that lets one more user write it, with `full` as the bits of
/// the owner, the group and the mask: the group bits of its mode are then the mask.
fn let_another_user_write(path: &Path, full: u16) {
    const OWNER: u16 = 0x01;
    const USER: u16 = 0x02;
    const GROUP: u16 = 0x04;
    const MASK: u16 = 0x10;
    const OTHERS: u16 = 0x20;
    let mut list = 2u32.to_le_bytes().to_vec();
    for (tag, bits, id) in [
        (OWNER, full, u32::MAX),
        (USER, full, 4001),
        (GROUP, full, u32::MAX),
        (MASK, full, u32::MAX),
        (OTHERS, 0, u32::MAX),
    ] {
        list.extend(tag.to_le_bytes());
        list.extend(bits.to_le_bytes());
        list.extend(id.to_le_bytes());
    }
    let opened = fs::File::open(path).unwrap();
    rustix::fs::fsetxattr(&opened, ACCESS_LIST, &list, rustix::fs::XattrFlags::empty()).unwrap();
    assert!(has_access_list(&OwnedFd::from(opened)));
}

#[test]
fn an_access_list_that_names_another_user_refuses_a_private_group_folder() {
    let place = Place::new(0o770);
    assert_eq!(place.take(&place.private()), Ok(()));
    let_another_user_write(place.file.parent().unwrap(), 7);
    assert_eq!(place.take(&place.private()), Err(Problem::Unsafe));
}

#[test]
fn an_access_list_that_names_another_user_refuses_a_private_group_file() {
    let place = Place::new(0o750);
    fs::set_permissions(&place.file, fs::Permissions::from_mode(0o664)).unwrap();
    assert_eq!(place.take(&place.private()), Ok(()));
    let_another_user_write(&place.file, 6);
    assert_eq!(place.take(&place.private()), Err(Problem::Unsafe));
}

#[test]
fn a_file_system_with_no_access_lists_has_none() {
    // The files of /proc cannot have one: the kernel answers that it does not know them.
    let opened = OwnedFd::from(fs::File::open("/proc/self/stat").unwrap());
    assert!(!has_access_list(&opened));
}

#[test]
fn a_file_with_no_access_list_has_none_and_one_with_a_list_whose_mask_cannot_write_is_taken() {
    let place = Place::new(0o750);
    let opened = OwnedFd::from(fs::File::open(&place.file).unwrap());
    assert!(!has_access_list(&opened));
    // With the mask read-only, the user it names cannot write, and neither can the group.
    let_another_user_write(&place.file, 4);
    fs::set_permissions(&place.file, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(place.take(&place.private()), Ok(()));
}

/// A group file of exactly `len` bytes whose last line is the owner's own private group: the
/// blank lines before it carry nothing, so only the last bytes can say yes or no.
fn group_file_of(place: &Place, len: usize, ends_in_line_break: bool) -> String {
    let last = format!(
        "mine:x:{}:me{}",
        place.gid,
        if ends_in_line_break { "\n" } else { "" }
    );
    format!("{}{last}", "\n".repeat(len - last.len()))
}

#[test]
fn a_group_file_of_exactly_the_bound_is_read_whole_and_one_byte_more_is_not_read_at_all() {
    let place = Place::new(0o770);
    // The very last byte matters: cut off, the member would be "m" and not the owner.
    let exact = group_file_of(&place, MAX_ACCOUNT_BYTES, false);
    assert_eq!(exact.len(), MAX_ACCOUNT_BYTES);
    let trust = place.accounts(&place.own_account(), &exact);
    assert_eq!(place.take(&trust), Ok(()));
    // One byte more is a file that is too big, not one that is cut at the bound and then read.
    let over = group_file_of(&place, MAX_ACCOUNT_BYTES + 1, true);
    assert_eq!(over.len(), MAX_ACCOUNT_BYTES + 1);
    let trust = place.accounts(&place.own_account(), &over);
    assert_eq!(place.take(&trust), Err(Problem::Unsafe));
}
