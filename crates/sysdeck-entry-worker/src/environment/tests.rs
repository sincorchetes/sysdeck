use sysdeck_pam::EnvName;
use sysdeck_session_exec::Request;

use super::*;

fn session() -> Session {
    Session {
        id: "sway".into(),
        name: "Sway".into(),
        command: vec!["sway".into()],
        desktops: vec!["sway".into()],
    }
}

fn account(shell: &str) -> Account {
    Account {
        uid: 1000,
        home: "/home/ana".into(),
        shell: shell.into(),
    }
}

fn from_pam(name: &str, value: &str) -> EnvVar {
    EnvVar {
        name: EnvName::new(name).unwrap(),
        value: value.as_bytes().to_vec(),
    }
}

/// The environment as the helper that receives it reads it.
fn read_by_the_helper(shell: &str, pam: &[EnvVar]) -> Vec<(String, String)> {
    let user = UserName::new("ana").unwrap();
    let input = Environment::new(&user, &account(shell), &session(), pam).input();
    let request = Request::parse(["ana".into(), "sway".into()], &input).unwrap();
    request
        .env
        .into_iter()
        .map(|(name, value)| (name, String::from_utf8(value).unwrap()))
        .collect()
}

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn a_session_gets_who_the_user_is_what_it_is_and_a_path_and_nothing_else() {
    assert_eq!(
        read_by_the_helper("/bin/zsh", &[]),
        pairs(&[
            ("HOME", "/home/ana"),
            ("LOGNAME", "ana"),
            ("PATH", DEFAULT_PATH),
            ("SHELL", "/bin/zsh"),
            ("USER", "ana"),
            ("XDG_CURRENT_DESKTOP", "sway"),
            ("XDG_SESSION_DESKTOP", "sway"),
            ("XDG_SESSION_TYPE", "wayland"),
        ])
    );
}

#[test]
fn what_pam_built_is_kept_but_it_does_not_say_who_the_user_is_or_what_the_session_is() {
    let env = read_by_the_helper(
        "/bin/zsh",
        &[
            from_pam("XDG_RUNTIME_DIR", "/run/user/1000"),
            from_pam("PATH", "/opt/bin"),
            from_pam("HOME", "/tmp/elsewhere"),
            from_pam("USER", "root"),
            from_pam("XDG_SESSION_TYPE", "tty"),
        ],
    );

    let value = |name: &str| {
        env.iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(value("XDG_RUNTIME_DIR"), Some("/run/user/1000"));
    assert_eq!(value("PATH"), Some("/opt/bin"));
    assert_eq!(value("HOME"), Some("/home/ana"));
    assert_eq!(value("USER"), Some("ana"));
    assert_eq!(value("XDG_SESSION_TYPE"), Some("wayland"));
}

#[test]
fn an_account_with_no_shell_gets_the_usual_one() {
    let env = read_by_the_helper("", &[]);

    assert!(env.contains(&("SHELL".into(), DEFAULT_SHELL.into())));
}
