//! The words of a notice: numbers and no name, in each language, and both catalogs say the same.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_watch::{notices::Notice, words::text};

fn said(locale: &str, notice: Notice) -> (String, String) {
    rust_i18n::set_locale(locale);
    text(&notice)
}

#[test]
fn each_notice_says_how_many_and_how_old_in_each_language() {
    let (title, body) = said("en-US", Notice::Failing { sources: 0 });
    assert_eq!(title, "Backup problem");
    assert!(body.contains("have a problem"), "{body}");
    assert!(
        said("en-US", Notice::Failing { sources: 1 })
            .1
            .starts_with("A backup failed")
    );
    assert!(
        said("en-US", Notice::Failing { sources: 7 })
            .1
            .starts_with("7 backups failed")
    );
    let late = said(
        "en-US",
        Notice::Late {
            sources: 1,
            hours: Some(60),
        },
    );
    assert_eq!(late.0, "Backup late");
    assert!(
        late.1.starts_with("A backup is late") && late.1.contains("60 hours"),
        "{late:?}"
    );
    let many = said(
        "en-US",
        Notice::Late {
            sources: 3,
            hours: Some(5),
        },
    )
    .1;
    assert!(
        many.starts_with("3 backups are late") && many.contains("5 hours"),
        "{many}"
    );
    assert!(
        said(
            "en-US",
            Notice::Late {
                sources: 1,
                hours: None
            }
        )
        .1
        .contains("no good copy yet")
    );
    assert!(
        said(
            "en-US",
            Notice::Late {
                sources: 2,
                hours: None
            }
        )
        .1
        .starts_with("2 backups are late")
    );
    let check = said("en-US", Notice::Integrity);
    assert_eq!(check.0, "Backup check problem");
    assert!(check.1.contains("may not be restorable"), "{check:?}");
    let stopped = said("en-US", Notice::Stale);
    assert_eq!(stopped.0, "Backup checks stopped");
    assert!(stopped.1.contains("two weeks"), "{stopped:?}");
    assert_eq!(said("en-US", Notice::Finished).0, "Backup finished");
    in_spanish();
}

/// The locale is the process's, so the two languages are tried one after the other, in one test.
fn in_spanish() {
    let stopped = said("es-ES", Notice::Stale);
    assert_eq!(stopped.0, "Comprobaciones de copias paradas");
    assert!(stopped.1.contains("dos semanas"), "{stopped:?}");
    let check = said("es-ES", Notice::Integrity);
    assert_eq!(check.0, "Problema al comprobar las copias");
    assert!(
        check.1.contains("puede que no se puedan restaurar"),
        "{check:?}"
    );
    assert!(
        said("es-ES", Notice::Failing { sources: 4 })
            .1
            .starts_with("4 copias")
    );
    assert!(
        said("es-ES", Notice::Failing { sources: 1 })
            .1
            .starts_with("Una copia")
    );
    let late = said(
        "es-ES",
        Notice::Late {
            sources: 2,
            hours: Some(60),
        },
    )
    .1;
    assert!(
        late.starts_with("2 copias") && late.contains("60 horas"),
        "{late}"
    );
    assert_eq!(
        said("es-ES", Notice::Finished).0,
        "Copia de seguridad terminada"
    );
}

#[test]
fn both_catalogs_have_the_same_keys() {
    let keys = |text: &str| -> Vec<String> {
        let mut keys: Vec<String> = text
            .lines()
            .filter_map(|line| line.split_once(": ").map(|(key, _)| key.to_owned()))
            .collect();
        keys.sort();
        keys
    };
    let english = keys(include_str!("../locales/en-US.yml"));
    let spanish = keys(include_str!("../locales/es-ES.yml"));
    assert_eq!(english, spanish);
    assert!(english.len() > 10);
}
