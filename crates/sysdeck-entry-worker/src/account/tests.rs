use super::*;

struct Fake(fn() -> io::Result<Option<Account>>);

impl Accounts for Fake {
    fn find(&self, _: &str) -> io::Result<Option<Account>> {
        (self.0)()
    }
}

fn with_uid(uid: u32) -> Account {
    Account {
        uid,
        home: "/home/ana".into(),
        shell: "/bin/sh".into(),
    }
}

fn ana() -> UserName {
    UserName::new("ana").unwrap()
}

#[test]
fn a_user_who_is_not_root_has_an_account() {
    let found = account_of(&Fake(|| Ok(Some(with_uid(1000)))), &ana());

    assert_eq!(found.unwrap(), with_uid(1000));
}

#[test]
fn root_is_refused_whatever_the_name() {
    let found = account_of(&Fake(|| Ok(Some(with_uid(0)))), &ana());

    assert!(matches!(found, Err(AccountError::Root)));
}

#[test]
fn a_user_that_is_not_there_and_a_lookup_that_fails_are_errors() {
    let unknown = account_of(&Fake(|| Ok(None)), &ana());
    let failed = account_of(&Fake(|| Err(io::Error::other("sssd is down"))), &ana());

    assert_eq!(unknown.unwrap_err().to_string(), "the user does not exist");
    assert_eq!(
        failed.unwrap_err().to_string(),
        "looking up the user failed: sssd is down"
    );
    assert_eq!(AccountError::Root.to_string(), "nobody logs in as uid 0");
}

#[test]
fn the_system_knows_root_and_not_a_name_that_nobody_has() {
    let root = SystemAccounts.find("root").unwrap().unwrap();

    assert_eq!(root.uid, 0);
    assert!(root.home.is_absolute() && root.shell.is_absolute());
    assert_eq!(SystemAccounts.find("sysdeck-no-such-user").unwrap(), None);
}
