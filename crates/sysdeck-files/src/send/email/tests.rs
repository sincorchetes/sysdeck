use std::{os::unix::fs::symlink, path::PathBuf, time::Duration};

use super::{
    fake::{Seen, fake},
    *,
};
use crate::scratch::Scratch;

fn mail(to: &[&str]) -> Mail {
    Mail {
        to: to.iter().map(|a| (*a).to_owned()).collect(),
        cc: vec!["cc@example.com".into()],
        bcc: vec![],
        subject: "Pictures".into(),
        body: "Here they are".into(),
    }
}

const SOON: Duration = Duration::from_secs(5);

#[tokio::test]
async fn the_mail_client_is_opened_with_the_message_and_the_files_that_were_opened_here() {
    let scratch = Scratch::new();
    let files: Vec<PathBuf> = vec![
        scratch.file("a.txt", "first"),
        scratch.file("b.txt", "second"),
    ];
    let fake = fake(Some(0)).await;
    let result = compose(
        SOON,
        &fake.client,
        &mail(&["ana@example.com", "bob@example.org"]),
        &files,
    )
    .await;
    assert_eq!(result, Ok(()));
    let seen = fake.seen.lock().unwrap().clone();
    assert_eq!(
        seen,
        [Seen {
            to: Some(vec!["ana@example.com".into(), "bob@example.org".into()]),
            cc: Some(vec!["cc@example.com".into()]),
            bcc: None,
            subject: "Pictures".into(),
            body: "Here they are".into(),
            attachments: vec!["first".into(), "second".into()],
        }]
    );
}

#[tokio::test]
async fn a_message_to_nobody_yet_sends_no_addresses() {
    let scratch = Scratch::new();
    let fake = fake(Some(0)).await;
    compose(SOON, &fake.client, &mail(&[]), &[scratch.file("a", "x")])
        .await
        .unwrap();
    assert_eq!(fake.seen.lock().unwrap()[0].to, None);
}

#[tokio::test]
async fn a_user_who_gives_up_and_a_portal_that_cannot_are_told_apart() {
    let scratch = Scratch::new();
    let file = vec![scratch.file("a", "x")];
    let gave_up = fake(Some(1)).await;
    assert_eq!(
        compose(SOON, &gave_up.client, &mail(&[]), &file).await,
        Err(Trouble::Cancelled)
    );
    let failed = fake(Some(2)).await;
    assert_eq!(
        compose(SOON, &failed.client, &mail(&[]), &file).await,
        Err(Trouble::NoMailClient)
    );
}

#[tokio::test]
async fn a_portal_that_never_answers_is_given_up() {
    let scratch = Scratch::new();
    let silent = fake(None).await;
    let result = compose(
        Duration::from_millis(300),
        &silent.client,
        &mail(&[]),
        &[scratch.file("a", "x")],
    )
    .await;
    assert!(
        matches!(&result, Err(Trouble::Other(m)) if m.contains("did not answer")),
        "{result:?}"
    );
}

#[tokio::test]
async fn what_is_not_a_regular_file_is_never_opened_and_the_portal_is_not_asked() {
    let scratch = Scratch::new();
    let real = scratch.file("a", "x");
    std::fs::create_dir(scratch.path("dir")).unwrap();
    symlink(&real, scratch.path("link")).unwrap();
    let fake = fake(Some(0)).await;
    for bad in [
        scratch.path("dir"),
        scratch.path("link"),
        scratch.path("missing"),
    ] {
        let result = compose(SOON, &fake.client, &mail(&[]), std::slice::from_ref(&bad)).await;
        assert!(
            matches!(result, Err(Trouble::Other(_))),
            "{bad:?}: {result:?}"
        );
    }
    assert!(fake.seen.lock().unwrap().is_empty());
}
