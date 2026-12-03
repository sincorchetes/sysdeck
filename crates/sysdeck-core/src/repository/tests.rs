use super::*;

fn dnf(name: &str, url: &str) -> Result<Repository, Refusal> {
    Repository::new(Family::Dnf, name, url, "", &[], true)
}

fn apt(suite: &str, components: &[&str]) -> Result<Repository, Refusal> {
    let components: Vec<String> = components.iter().map(|c| (*c).to_owned()).collect();
    Repository::new(
        Family::Apt,
        "acme",
        "https://deb.example.org/apt",
        suite,
        &components,
        true,
    )
}

#[test]
fn the_family_comes_from_the_distribution_and_declarative_ones_have_none() {
    for (text, family) in [
        ("ID=fedora\n", Some(Family::Dnf)),
        (
            "ID=\"almalinux\"\nID_LIKE=\"rhel centos fedora\"\n",
            Some(Family::Dnf),
        ),
        ("ID=ubuntu\nID_LIKE=debian\n", Some(Family::Apt)),
        ("ID=debian\n", Some(Family::Apt)),
        ("ID=nixos\n", None),
        ("ID=arch\n", None),
        ("", None),
    ] {
        assert_eq!(Family::of_os_release(text), family, "{text:?}");
    }
}

#[test]
fn a_name_cannot_leave_its_folder() {
    for bad in ["", "-a", "a/b", "..", "A", "a b", "a.repo", &"x".repeat(41)] {
        assert_eq!(dnf(bad, "https://e.org/r"), Err(Refusal::Name), "{bad:?}");
    }
    let name = Name::parse("acme-9").unwrap();
    assert_eq!(
        Family::Dnf.paths(&name),
        (
            "etc/yum.repos.d/sysdeck-acme-9.repo".to_owned(),
            "etc/pki/rpm-gpg/sysdeck-acme-9.asc".to_owned()
        )
    );
}

#[test]
fn only_a_plain_https_address_is_taken() {
    for bad in [
        "http://e.org",
        "file:///etc",
        "https://",
        "https://user@e.org",
        "https://e.org/a b",
        "https://e.org/a,https://evil.org",
        "https://e.org/r\ngpgcheck=0",
        "https://e.org/?q=1",
        "https://e.org/#x",
        "https://-e.org",
    ] {
        assert_eq!(dnf("a", bad), Err(Refusal::Url), "{bad:?}");
    }
    assert!(dnf("a", "https://e.org:8443/el/$releasever/$basearch/").is_ok());
}

#[test]
fn a_dnf_file_always_checks_signatures() {
    let file = dnf("acme", "https://e.org/r").unwrap().file();
    assert_eq!(
        file,
        "# Added by sysdeck.\n[sysdeck-acme]\nname=sysdeck-acme\nbaseurl=https://e.org/r\n\
         enabled=1\ngpgcheck=1\nrepo_gpgcheck=1\ngpgkey=file:///etc/pki/rpm-gpg/sysdeck-acme.asc\n\
         sslverify=1\n"
    );
}

#[test]
fn an_apt_file_ties_the_key_to_the_repository() {
    assert_eq!(
        apt("bookworm", &["main", "contrib"]).unwrap().file(),
        "# Added by sysdeck.\nTypes: deb\nURIs: https://deb.example.org/apt\nSuites: bookworm\n\
         Components: main contrib\nSigned-By: /etc/apt/keyrings/sysdeck-acme.asc\n"
    );
    assert!(!apt("stable/", &[]).unwrap().file().contains("Components"));
}

#[test]
fn apt_wants_a_suite_and_components_that_agree() {
    assert_eq!(apt("", &["main"]), Err(Refusal::Suite));
    assert_eq!(apt("a b", &["main"]), Err(Refusal::Suite));
    assert_eq!(apt("stable", &[]), Err(Refusal::Components));
    assert_eq!(apt("stable/", &["main"]), Err(Refusal::Components));
    assert_eq!(
        apt("stable", &["main\nTrusted: yes"]),
        Err(Refusal::Components)
    );
}
