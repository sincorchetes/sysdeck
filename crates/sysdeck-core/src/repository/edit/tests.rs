use super::*;

const EPEL: &str = "# Fedora's extra packages.\n\
[epel]\nname=Extra Packages\n# baseurl=https://old.example/\n\
metalink=https://mirrors.example/metalink?repo=epel\n     &arch=$basearch\n\
enabled=1\ngpgcheck=1\ngpgkey=file:///etc/pki/rpm-gpg/KEY\n\n\
[epel-debuginfo]\nname=Debug\nmetalink=https://mirrors.example/debug\nenabled=0\n";

fn address(url: &str) -> Changes {
    Changes {
        baseurl: Some(url.into()),
        ..Changes::default()
    }
}

#[test]
fn what_a_section_says_is_its_own() {
    let epel = fields(EPEL, "epel").unwrap();
    assert_eq!(epel.name, "Extra Packages");
    assert_eq!((epel.baseurl.as_str(), epel.mirrored), ("", true));
    assert!(!epel.signed_metadata);
    assert_eq!(fields(EPEL, "epel-debuginfo").unwrap().name, "Debug");
    assert_eq!(fields(EPEL, "none"), None);
    assert_eq!(fields("[a]\nx=1\n[a]\n", "a"), None, "twice is not one");
}

#[test]
fn only_the_lines_that_change_are_touched() {
    let changes = Changes {
        name: Some("Mine".into()),
        ..Changes::default()
    };
    let new = edit(EPEL, "epel", &changes).unwrap();
    assert_eq!(new, EPEL.replacen("name=Extra Packages", "name=Mine", 1));
}

#[test]
fn a_new_address_comments_out_the_mirrors_with_what_follows_them_only_there() {
    let new = edit(EPEL, "epel", &address("https://e.org/r")).unwrap();
    assert!(
        new.contains("[epel]\nbaseurl=https://e.org/r\nname="),
        "{new}"
    );
    assert!(new.contains("\n#metalink=https://mirrors.example/metalink?repo=epel\n#     &arch"));
    assert!(new.ends_with(
        "[epel-debuginfo]\nname=Debug\nmetalink=https://mirrors.example/debug\nenabled=0\n"
    ));
    assert!(new.contains("gpgcheck=1\ngpgkey=file:///etc/pki/rpm-gpg/KEY\n"));
    let epel = fields(&new, "epel").unwrap();
    assert_eq!(
        (epel.baseurl.as_str(), epel.mirrored),
        ("https://e.org/r", false)
    );
}

#[test]
fn a_value_of_several_lines_is_replaced_whole_and_a_repeated_key_dropped() {
    let text = "[a]\r\nbaseurl=https://one/\r\n  https://two/\r\nbaseurl=https://three/\r\nx=1";
    let new = edit(text, "a", &address("https://new/")).unwrap();
    assert_eq!(new, "[a]\r\nbaseurl=https://new/\r\nx=1");
}

#[test]
fn a_missing_key_is_added_after_the_header() {
    let changes = Changes {
        signed_metadata: Some(true),
        ..Changes::default()
    };
    assert_eq!(
        edit("[a]", "a", &changes).unwrap(),
        "[a]\nrepo_gpgcheck=1\n"
    );
    assert_eq!(edit(EPEL, "none", &changes), None);
}

#[test]
fn a_value_that_would_add_a_line_is_refused() {
    let name = |n: &str| Changes {
        name: Some(n.into()),
        ..Changes::default()
    };
    assert_eq!(name("a\ngpgcheck=0").check(), Err(Refusal::Name));
    assert_eq!(name(" a").check(), Err(Refusal::Name));
    assert_eq!(name("").check(), Err(Refusal::Name));
    assert!(name("AlmaLinux $releasever - Mine").check().is_ok());
    assert_eq!(
        address("https://e.org/\ngpgcheck=0").check(),
        Err(Refusal::Url)
    );
}

#[test]
fn the_file_of_a_repository_is_found_only_when_it_is_one_regular_file() {
    let folder = std::env::temp_dir().join(format!("sysdeck-find-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("epel.repo"), EPEL).unwrap();
    fs::write(folder.join("note.txt"), "[epel]\n").unwrap();
    std::os::unix::fs::symlink("/etc/passwd", folder.join("link.repo")).unwrap();
    let (path, text) = find(&folder, "epel").unwrap();
    assert!(path.ends_with("epel.repo") && text == EPEL);
    assert_eq!(find(&folder, "none"), None);
    fs::write(folder.join("again.repo"), "[epel]\n").unwrap();
    assert_eq!(find(&folder, "epel"), None);
    fs::remove_dir_all(&folder).unwrap();
}
