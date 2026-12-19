#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_key::Confirmation;
use sysdeck_backup_repo::RepoId;

fn id(digit: &str) -> RepoId {
    RepoId::new(&digit.repeat(64)).unwrap()
}

#[test]
fn a_confirmation_names_its_repository_and_the_time_and_reads_back_the_same() {
    let confirmation = Confirmation {
        repository: id("a"),
        at: 1_800_000_000,
    };
    let text = confirmation.encode();
    assert_eq!(
        text,
        format!(
            "recovery-key-confirmed repository={} at=1800000000\n",
            "a".repeat(64)
        )
    );
    assert_eq!(Confirmation::decode(&text).unwrap(), confirmation);
    assert!(confirmation.is_for(&id("a")));
    assert!(
        !confirmation.is_for(&id("b")),
        "another repository is not confirmed by it"
    );
    assert_eq!(
        Confirmation::decode(
            &Confirmation {
                repository: id("c"),
                at: 0
            }
            .encode()
        )
        .unwrap()
        .at,
        0
    );
}

#[test]
fn anything_that_is_not_exactly_a_confirmation_is_not_one() {
    let good = format!("recovery-key-confirmed repository={} at=1", "a".repeat(64));
    assert!(Confirmation::decode(&format!("{good}\n")).is_ok());
    let short = good.replace(&"a".repeat(64), &"a".repeat(63));
    let upper = good.replace(&"a".repeat(64), &"A".repeat(64));
    for bad in [
        String::new(),
        good.clone(),
        format!("{good}\n\n"),
        format!("{good}\nmore\n"),
        format!("{good} extra\n"),
        format!("{good}\r\n"),
        format!(
            "{}\n",
            good.replace("recovery-key-confirmed", "recovery-confirmed")
        ),
        format!("{}\n", good.replace(" at=1", " at=")),
        format!("{}\n", good.replace(" at=1", " at=01")),
        format!("{}\n", good.replace(" at=1", " at=-1")),
        format!("{}\n", good.replace(" at=1", " at=1.5")),
        format!("{}\n", good.replace(" at=1", " at=99999999999999999999999")),
        format!("{short}\n"),
        format!("{upper}\n"),
        format!("{}\n", good.replace("repository=", "repo=")),
        format!("{}\n", good.replace(" at=1", "  at=1")),
        format!("{}\n", good.replace(" at=1", " when=1")),
    ] {
        assert!(Confirmation::decode(&bad).is_err(), "{bad:?}");
    }
}
