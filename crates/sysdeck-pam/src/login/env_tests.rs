//! What the manager gives PAM before the session opens (the environment and the terminal) and
//! the environment that comes back, against the PAM module of the tests.

use super::{
    module_support::{PASSWORD, Setup, events, login, setup},
    *,
};
use crate::{EnvName, EnvValue, EnvVar, TtyName};

fn name(text: &str) -> EnvName {
    EnvName::new(text).unwrap()
}

fn value(text: &str) -> EnvValue {
    EnvValue::new(text).unwrap()
}

fn var(text: &str, bytes: &[u8]) -> EnvVar {
    EnvVar {
        name: name(text),
        value: bytes.to_vec(),
    }
}

fn authorized(arguments: &str) -> (Login<Authorized>, Setup) {
    let s = setup(arguments);
    let authorized = login(&s, "ana", Some(PASSWORD))
        .authenticate()
        .unwrap()
        .check_account()
        .unwrap();
    (authorized, s)
}

#[test]
fn what_the_manager_sets_is_read_by_modules_and_comes_back() {
    let (mut authorized, s) = authorized("password=hunter2");
    authorized
        .set_env(&name("XDG_SEAT"), &value("seat0"))
        .unwrap();
    authorized.set_env(&name("XDG_VTNR"), &value("3")).unwrap();
    authorized.set_tty(&TtyName::new("tty3").unwrap()).unwrap();

    let session = authorized.open_session().unwrap();

    // What a module reading the environment of PAM at `open_session` saw.
    let seen = events(&s);
    for line in ["tty tty3", "env XDG_SEAT=seat0", "env XDG_VTNR=3"] {
        assert!(seen.contains(&line.to_owned()), "{line}: {seen:?}");
    }
    let env = session.env().unwrap();
    assert!(env.contains(&var("XDG_SEAT", b"seat0")), "{env:?}");
    assert!(env.contains(&var("XDG_VTNR", b"3")), "{env:?}");
}

#[test]
fn what_a_module_adds_comes_back_too() {
    let (authorized, _s) = authorized("password=hunter2 putenv=FROM_MODULE=yes");

    let env = authorized.open_session().unwrap().env().unwrap();

    assert!(env.contains(&var("FROM_MODULE", b"yes")), "{env:?}");
}

#[test]
fn setting_a_variable_again_replaces_it_and_an_empty_value_is_a_variable() {
    let (mut authorized, _s) = authorized("password=hunter2");
    authorized.set_env(&name("TWICE"), &value("1")).unwrap();
    authorized.set_env(&name("TWICE"), &value("2")).unwrap();
    authorized.set_env(&name("EMPTY"), &value("")).unwrap();

    let env = authorized.open_session().unwrap().env().unwrap();

    let twice: Vec<&EnvVar> = env.iter().filter(|v| v.name.as_str() == "TWICE").collect();
    assert_eq!(twice, [&var("TWICE", b"2")]);
    assert!(env.contains(&var("EMPTY", b"")), "{env:?}");
}

#[test]
fn an_environment_nobody_set_anything_in_is_read_without_a_failure() {
    let (authorized, _s) = authorized("password=hunter2");

    let env = authorized.open_session().unwrap().env().unwrap();

    assert!(env.iter().all(|v| v.name.as_str() != "XDG_SEAT"), "{env:?}");
}

#[test]
fn the_environment_can_be_read_more_than_once() {
    let (mut authorized, _s) = authorized("password=hunter2");
    authorized.set_env(&name("ONCE"), &value("a")).unwrap();
    let session = authorized.open_session().unwrap();

    assert_eq!(session.env().unwrap(), session.env().unwrap());
}
