use super::*;

const EPEL: &str = "# Fedora's extra packages.\n\
[epel]\nname=Extra Packages\n# baseurl=https://old.example/\n\
metalink=https://mirrors.example/metalink?repo=epel\n     &arch=$basearch\n\
enabled=1\ngpgcheck=1\ngpgkey=file:///etc/pki/rpm-gpg/KEY\n\n\
[epel-debuginfo]\nname=Debug\nmetalink=https://mirrors.example/debug\nenabled=0\n";

fn changes(list: &[(&str, &str)]) -> Changes {
    Changes(
        list.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    )
}

#[test]
fn a_section_is_read_as_it_is_key_by_key() {
    let epel = read(EPEL, "epel").unwrap();
    let keys: Vec<&str> = epel.entries.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["name", "metalink", "enabled", "gpgcheck", "gpgkey"]);
    assert_eq!(
        epel.value("metalink"),
        Some("https://mirrors.example/metalink?repo=epel &arch=$basearch")
    );
    assert_eq!(
        epel.commented_baseurl.as_deref(),
        Some("https://old.example/")
    );
    assert_eq!(
        read(EPEL, "epel-debuginfo").unwrap().value("enabled"),
        Some("0")
    );
    assert_eq!(read(EPEL, "none"), None);
    assert_eq!(read("[a]\nx=1\n[a]\n", "a"), None, "twice is not one");
    assert_eq!(read("[a]\nx=1\nx=2\n", "a").unwrap().value("x"), Some("2"));
}

#[test]
fn only_the_lines_that_change_are_touched() {
    let new = edit(EPEL, "epel", &changes(&[("name", "Mine")])).unwrap();
    assert_eq!(new, EPEL.replacen("name=Extra Packages", "name=Mine", 1));
}

#[test]
fn an_emptied_value_comments_the_line_out_with_what_follows_it_only_there() {
    let new = edit(
        EPEL,
        "epel",
        &changes(&[("baseurl", "https://e.org/r"), ("metalink", "")]),
    )
    .unwrap();
    assert!(
        new.contains("[epel]\nbaseurl=https://e.org/r\nname="),
        "{new}"
    );
    assert!(new.contains("\n#metalink=https://mirrors.example/metalink?repo=epel\n#     &arch"));
    assert!(new.ends_with(
        "[epel-debuginfo]\nname=Debug\nmetalink=https://mirrors.example/debug\nenabled=0\n"
    ));
    assert!(new.contains("gpgcheck=1\ngpgkey=file:///etc/pki/rpm-gpg/KEY\n"));
}

#[test]
fn a_value_of_several_lines_is_replaced_whole_and_a_repeated_key_dropped() {
    let text = "[a]\r\nbaseurl=https://one/\r\n  https://two/\r\nbaseurl=https://three/\r\nx=1";
    let new = edit(text, "a", &changes(&[("baseurl", "https://new/")])).unwrap();
    assert_eq!(new, "[a]\r\nbaseurl=https://new/\r\nx=1");
}

#[test]
fn only_an_address_or_the_signed_index_can_be_added() {
    assert_eq!(
        edit("[a]", "a", &changes(&[("repo_gpgcheck", "1")])).unwrap(),
        "[a]\nrepo_gpgcheck=1\n"
    );
    assert_eq!(edit("[a]\n", "a", &changes(&[("proxy", "x")])), None);
    assert_eq!(edit(EPEL, "none", &changes(&[("name", "x")])), None);
}

#[test]
fn the_keys_of_signatures_and_of_the_certificates_are_the_ones_that_decide_trust() {
    let why = |key: &str| {
        changes(&[(key, "/etc/pki/mine")])
            .check()
            .map_err(|r| r.why)
    };
    for key in [
        "gpgcheck",
        "pkg_gpgcheck",
        "gpgkey",
        "gpgcakey",
        "sslverify",
        "sslcacert",
        "sslclientcert",
        "sslclientkey",
    ] {
        assert!(LOCKED.contains(&key), "{key}");
        assert_eq!(why(key), Err(Refusal::Key), "{key}");
    }
    // What the user asked to be able to change stays changeable.
    for key in ["name", "enabled", "repo_gpgcheck", "priority", "proxy"] {
        assert_eq!(why(key), Ok(()), "{key}");
    }
}

#[test]
fn what_decides_trust_and_what_would_add_a_line_are_refused() {
    let why = |list: &[(&str, &str)]| changes(list).check().map_err(|r| r.why);
    for locked in LOCKED {
        assert_eq!(why(&[(locked, "0")]), Err(Refusal::Key), "{locked}");
    }
    assert_eq!(why(&[("a\ngpgcheck", "0")]), Err(Refusal::Key));
    assert_eq!(why(&[("name", "a\ngpgcheck=0")]), Err(Refusal::Value));
    assert_eq!(why(&[("name", " a")]), Err(Refusal::Value));
    assert_eq!(why(&[("name", "")]), Err(Refusal::Value));
    assert_eq!(why(&[("name", "a"), ("name", "b")]), Err(Refusal::Key));
    assert_eq!(why(&[("baseurl", "http://plain/")]), Err(Refusal::Url));
    assert_eq!(
        why(&[("mirrorlist", "https://m/?a=1 b")]),
        Err(Refusal::Url)
    );
    assert_eq!(
        why(&[
            ("name", "AlmaLinux $releasever - Mine"),
            (
                "metalink",
                "https://m.org/metalink?repo=epel-$releasever&arch=$basearch"
            ),
            ("mirrorlist", ""),
            ("countme", "1"),
        ]),
        Ok(())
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
