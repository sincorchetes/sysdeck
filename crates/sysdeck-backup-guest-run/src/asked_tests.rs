use std::fs;

use sysdeck_testutil::TempDir;

use super::*;

const SAID: &str = "# Access control\naccess_drivers = [ \"polkit\" ]\n";

fn folder(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new("guest-asked");
    for (name, text) in files {
        fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn asked(files: &[(&str, &str)]) -> Result<(), NotAsked> {
    libvirt_asks_polkit(folder(files).path())
}

#[test]
fn a_file_that_says_polkit_is_enough_whichever_of_the_two_it_is() {
    assert_eq!(asked(&[("libvirtd.conf", SAID)]), Ok(()));
    assert_eq!(asked(&[("virtqemud.conf", SAID)]), Ok(()));
    assert_eq!(
        asked(&[("libvirtd.conf", SAID), ("virtqemud.conf", SAID)]),
        Ok(())
    );
}

#[test]
fn with_no_file_nothing_is_known_and_that_is_a_no() {
    assert_eq!(asked(&[]), Err(NotAsked::NoFile));
    assert_eq!(asked(&[("qemu.conf", SAID)]), Err(NotAsked::NoFile));
}

#[test]
fn each_file_that_is_there_must_say_it() {
    assert_eq!(
        asked(&[("libvirtd.conf", SAID), ("virtqemud.conf", "")]),
        Err(NotAsked::NotSaid("virtqemud.conf"))
    );
    assert_eq!(
        asked(&[("libvirtd.conf", "# nothing\n"), ("virtqemud.conf", SAID)]),
        Err(NotAsked::NotSaid("libvirtd.conf"))
    );
}

#[test]
fn a_line_that_is_a_comment_or_another_key_or_another_driver_does_not_say_it() {
    for text in [
        "",
        "#access_drivers = [ \"polkit\" ]\n",
        "  # access_drivers = [ \"polkit\" ]\n",
        "access_drivers = [ \"none\" ]\n",
        "access_drivers = [ ]\n",
        "access_drivers = \"polkit\"\n",
        "access_drivers = [ polkit ]\n",
        "access_drivers = [ \"polkit\"\n",
        "access_drivers = [ \"polkit\" ] trailing\n",
        "access_drivers = [ \"polkitd\" ]\n",
        "other_access_drivers = [ \"polkit\" ]\n",
        "access_drivers_x = [ \"polkit\" ]\n",
        "access_drivers = [\n  \"polkit\"\n]\n",
    ] {
        assert_eq!(
            asked(&[("libvirtd.conf", text)]),
            Err(NotAsked::NotSaid("libvirtd.conf")),
            "{text:?}"
        );
    }
}

#[test]
fn the_ways_it_can_be_written_on_one_line_are_read() {
    for text in [
        "access_drivers=[\"polkit\"]",
        "  access_drivers  =  [  \"polkit\"  ]  \n",
        "access_drivers = [ \"polkit\" ] # asked for each call\n",
        "access_drivers = [ \"none\", \"polkit\" ]\n",
        "access_drivers = [ \"polkit\", \"none\" ]\n",
        "log_level = 3\naccess_drivers = [ \"polkit\" ]\nauth_unix_rw = \"polkit\"\n",
    ] {
        assert_eq!(asked(&[("libvirtd.conf", text)]), Ok(()), "{text:?}");
    }
}

#[test]
fn the_last_line_that_sets_it_is_the_one_that_counts() {
    let taken_back = "access_drivers = [ \"polkit\" ]\naccess_drivers = [ \"none\" ]\n";
    assert_eq!(
        asked(&[("libvirtd.conf", taken_back)]),
        Err(NotAsked::NotSaid("libvirtd.conf"))
    );
    let given = "access_drivers = [ \"none\" ]\naccess_drivers = [ \"polkit\" ]\n";
    assert_eq!(asked(&[("libvirtd.conf", given)]), Ok(()));
}

#[test]
fn a_file_of_exactly_the_most_is_read_and_one_byte_more_is_not() {
    let padded = |len: usize| {
        let mut text = SAID.to_owned();
        text.push_str(&"#".repeat(len - SAID.len()));
        text
    };
    assert_eq!(asked(&[("libvirtd.conf", &padded(MOST as usize))]), Ok(()));
    assert_eq!(
        asked(&[("libvirtd.conf", &padded(MOST as usize + 1))]),
        Err(NotAsked::Unreadable("libvirtd.conf"))
    );
}

#[test]
fn a_file_that_is_not_text_or_is_a_folder_cannot_be_read() {
    let dir = folder(&[]);
    fs::write(dir.path().join("libvirtd.conf"), [0xff, 0xfe, b'\n']).unwrap();
    assert_eq!(
        libvirt_asks_polkit(dir.path()),
        Err(NotAsked::Unreadable("libvirtd.conf"))
    );
    let dir = folder(&[("libvirtd.conf", SAID)]);
    fs::create_dir(dir.path().join("virtqemud.conf")).unwrap();
    assert_eq!(
        libvirt_asks_polkit(dir.path()),
        Err(NotAsked::Unreadable("virtqemud.conf"))
    );
}

#[test]
fn a_file_that_is_there_and_may_not_be_opened_is_not_a_file_that_is_missing() {
    use std::os::unix::fs::PermissionsExt;
    // Root opens anything: there the case cannot be made.
    if rustix::process::geteuid().is_root() {
        return;
    }
    let dir = folder(&[("libvirtd.conf", SAID), ("virtqemud.conf", SAID)]);
    let shut = dir.path().join("virtqemud.conf");
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(
        libvirt_asks_polkit(dir.path()),
        Err(NotAsked::Unreadable("virtqemud.conf"))
    );
}

#[test]
fn the_most_that_is_read_is_a_quarter_of_a_mebibyte() {
    assert_eq!(MOST, 262_144);
}

#[test]
fn each_reason_says_which_file_and_what() {
    assert_eq!(
        NotAsked::NoFile.to_string(),
        "no libvirtd.conf and no virtqemud.conf"
    );
    assert_eq!(
        NotAsked::Unreadable("libvirtd.conf").to_string(),
        "libvirtd.conf cannot be read"
    );
    assert_eq!(
        NotAsked::NotSaid("virtqemud.conf").to_string(),
        "virtqemud.conf does not say access_drivers = [ \"polkit\" ]"
    );
}
