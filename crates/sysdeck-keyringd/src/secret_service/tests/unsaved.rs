//! An entry whose save was refused because the vault file changed is not there for the programs
//! that speak Secret Service: they would be told a secret was stored that no file holds.

use std::time::Instant;

use sysdeck_core::keyring::prompt::Verdict;
use sysdeck_vault::Kind;
use zeroize::Zeroizing;

use super::*;
use crate::state::Fields;

/// Another service of the same user unlocks the file and saves an entry.
fn another_service_saves(rig: &Rig) {
    let now = Instant::now();
    let mut other = State::in_folder(&rig.folder).unwrap().with_params(LIGHT);
    other.unlock(PASSWORD.as_bytes(), now).unwrap();
    let theirs = Fields {
        name: "theirs".into(),
        attributes: Default::default(),
        secret: Zeroizing::new("x".into()),
        notes: Zeroizing::new(String::new()),
    };
    other.add(Kind::Password, theirs, 1, now).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_refused_for_a_changed_file_is_not_found_or_read_through_secret_service() {
    // Writing is said always before the file changes; reading is asked after, when nothing can
    // be kept, so each of the three reads is asked.
    let rig = rig("ss-unsaved", true, vec![Some(Verdict::Always); 4]).await;
    let session = rig.open_session(&rig.client).await;
    let kept = rig
        .store(
            &rig.client,
            &session,
            "Kept",
            &[("n", "kept")],
            b"one",
            false,
        )
        .await
        .unwrap();
    another_service_saves(&rig);

    let refused = rig
        .store(
            &rig.client,
            &session,
            "Lost",
            &[("n", "lost")],
            b"two",
            false,
        )
        .await;
    assert!(refused.is_err(), "{refused:?}");

    let found = rig.search(&rig.client, &[("n", "lost")]).await.unwrap();
    assert!(found.is_empty(), "{found:?}");
    let still = rig.search(&rig.client, &[("n", "kept")]).await.unwrap();
    assert_eq!(still, std::slice::from_ref(&kept));
    let (value, _) = rig.secret(&rig.client, &kept, &session).await.unwrap();
    assert_eq!(value, b"one");
    let held = rig.shared.with(|state, _| state.shared_entries().unwrap());
    let names: Vec<_> = held
        .iter()
        .map(|detail| detail.item.name.as_str())
        .collect();
    assert_eq!(names, ["Kept"]);
}
