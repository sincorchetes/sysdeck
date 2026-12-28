#![allow(clippy::unwrap_used)]

use super::*;

fn one(line: &str) -> Result<Rule, Fault> {
    parse(line).map(|mut rules| rules.remove(0))
}

#[test]
fn the_three_kinds_are_read_with_their_fields() {
    let rules = parse(
        "# a comment\n\nz /etc/group  0664 -  sysdeck-group -\n\
         f /etc/sysctl.d/90-sysdeck.conf 0664 root sysdeck-sysctl -\n\
         d /etc/systemd/logind.conf.d 0755 root root -\n",
    )
    .unwrap();
    assert_eq!(
        rules,
        [
            Rule {
                kind: Kind::Adjust,
                path: "/etc/group".into(),
                mode: 0o664,
                user: None,
                group: Some("sysdeck-group".into()),
            },
            Rule {
                kind: Kind::File,
                path: "/etc/sysctl.d/90-sysdeck.conf".into(),
                mode: 0o664,
                user: Some("root".into()),
                group: Some("sysdeck-sysctl".into()),
            },
            Rule {
                kind: Kind::Folder,
                path: "/etc/systemd/logind.conf.d".into(),
                mode: 0o755,
                user: Some("root".into()),
                group: Some("root".into()),
            },
        ]
    );
}

#[test]
fn only_a_group_that_is_not_roots_is_given_something() {
    let rules = parse(
        "z /etc/a 0664 - sysdeck-group -\nd /etc/b 0755 root root -\nz /etc/c 0644 root - -\n",
    )
    .unwrap();
    let grantees: Vec<_> = rules.iter().map(Rule::grantee).collect();
    assert_eq!(grantees, [Some("sysdeck-group"), None, None]);
}

#[test]
fn a_star_starts_the_last_part_of_a_z_rule_and_nothing_else() {
    let rule = one("z /etc/yum.repos.d/*.repo 0664 - sysdeck-repo -").unwrap();
    assert_eq!(rule.pattern(), Some(("/etc/yum.repos.d", ".repo")));
    let all = one("z /sys/fs/selinux/booleans/* 0664 root sysdeck-selinux -").unwrap();
    assert_eq!(all.pattern(), Some(("/sys/fs/selinux/booleans", "")));
    assert_eq!(one("z /etc/group 0664 - g -").unwrap().pattern(), None);
    for path in [
        "/etc/*/a",
        "/etc/a*",
        "/etc/**",
        "/etc/*a*",
        "/etc/a/*.r*",
        "/etc/?",
        "/etc/[a]",
    ] {
        let line = format!("z {path} 0664 - g -");
        assert_eq!(one(&line), Err(Fault::Path(1)), "{path}");
    }
    for kind in ["f", "d"] {
        let line = format!("{kind} /etc/a/*.conf 0664 root g -");
        assert_eq!(one(&line), Err(Fault::Path(1)), "{kind}");
    }
}

#[test]
fn a_path_outside_the_places_or_with_odd_parts_is_refused() {
    for path in [
        "etc/group",
        "/",
        "/etc",
        "/etc/",
        "/usr/bin/su",
        "/etcetera/x",
        "/etc/../root/x",
        "/etc/./x",
        "/etc//x",
        "/etc/x/",
        "/etc/a b",
        "/sys/fs/selinuxfs",
        "/sys/kernel/x",
        "/etc/%h",
    ] {
        let line = format!("z {path} 0664 - g -");
        let fault = one(&line).unwrap_err();
        assert!(matches!(fault, Fault::Path(1) | Fault::Shape(1)), "{path}");
    }
    assert!(one("z /sys/fs/selinux/enforce 0664 root g -").is_ok());
    assert!(one("z /etc/a.b_c-d/e 0664 root g -").is_ok());
}

#[test]
fn a_mode_is_four_octal_digits_with_no_special_bit_but_the_sticky_one() {
    for (mode, read) in [
        ("0664", 0o664),
        ("1775", 0o1775),
        ("0660", 0o660),
        ("0000", 0),
    ] {
        let line = format!("z /etc/a {mode} - g -");
        assert_eq!(one(&line).unwrap().mode, read);
    }
    for mode in [
        "664", "00664", "0668", "066x", "4755", "2755", "6755", "0666", "0002", "-", "+664", "0x64",
    ] {
        let line = format!("z /etc/a {mode} - g -");
        assert_eq!(one(&line), Err(Fault::Mode(1)), "{mode}");
    }
}

#[test]
fn a_user_and_a_group_are_a_dash_or_a_plain_name() {
    for name in [
        "Root",
        "0",
        "1000",
        "a_b",
        "a.b",
        "-a",
        "a:b",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ] {
        let as_user = format!("z /etc/a 0664 {name} g -");
        let as_group = format!("z /etc/a 0664 - {name} -");
        assert_eq!(one(&as_user), Err(Fault::Name(1)), "{name}");
        assert_eq!(one(&as_group), Err(Fault::Name(1)), "{name}");
    }
    let longest = "a".repeat(32);
    let rule = one(&format!("z /etc/a 0664 {longest} sysdeck-net2 -")).unwrap();
    assert_eq!(rule.user.as_deref(), Some(longest.as_str()));
    assert_eq!(rule.group.as_deref(), Some("sysdeck-net2"));
}

#[test]
fn a_line_of_another_shape_or_kind_is_a_fault_with_its_number() {
    let cases = [
        ("z /etc/a 0664 - g", Fault::Shape(1)),
        ("z /etc/a 0664 - g - -", Fault::Shape(1)),
        ("z /etc/a 0664 - g 1d", Fault::Shape(1)),
        ("z", Fault::Shape(1)),
        (" # indented comment", Fault::Shape(1)),
        ("Z /etc/a 0664 - g -", Fault::Kind(1)),
        ("L /etc/a 0664 - g -", Fault::Kind(1)),
        ("w /etc/a 0664 - g -", Fault::Kind(1)),
        ("f+ /etc/a 0664 - g -", Fault::Kind(1)),
    ];
    for (line, fault) in cases {
        assert_eq!(one(line), Err(fault), "{line}");
    }
    let text = "# one\nz /etc/a 0664 - g -\n\nx /etc/b 0664 - g -\n";
    assert_eq!(parse(text), Err(Fault::Kind(4)));
    let long = format!("z /etc/{} 0664 - g -", "a".repeat(MOST_LINE));
    assert_eq!(one(&long), Err(Fault::Shape(1)));
}

#[test]
fn a_file_has_at_most_so_many_bytes_and_rules() {
    let line = "z /etc/a 0664 - g -\n";
    assert_eq!(parse(&line.repeat(MOST_RULES)).unwrap().len(), MOST_RULES);
    assert_eq!(parse(&line.repeat(MOST_RULES + 1)), Err(Fault::TooMany));
    let comment = format!("#{}\n", "c".repeat(MOST_BYTES - 2));
    assert_eq!(comment.len(), MOST_BYTES);
    assert_eq!(parse(&comment), Ok(vec![]));
    assert_eq!(parse(&format!("{comment}\n")), Err(Fault::TooLong));
}

#[test]
fn every_fault_says_where_it_is() {
    for (fault, word) in [
        (Fault::TooLong, "longer"),
        (Fault::TooMany, "more rules"),
        (Fault::Shape(3), "line 3"),
        (Fault::Kind(4), "line 4"),
        (Fault::Path(5), "line 5"),
        (Fault::Mode(6), "line 6"),
        (Fault::Name(7), "line 7"),
    ] {
        assert!(fault.to_string().contains(word), "{fault}");
    }
}

#[test]
fn a_line_as_long_as_a_line_may_be_is_read() {
    let start = "z /etc/a 0664 - g";
    let line = format!("{start}{}-", " ".repeat(MOST_LINE - start.len() - 1));
    assert_eq!(line.len(), MOST_LINE);
    assert_eq!(one(&line).unwrap().path, "/etc/a");
    assert_eq!(one(&format!(" {line}")), Err(Fault::Shape(1)));
}
