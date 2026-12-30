//! A locked keyring: asking to open it, the prompt objects, and locking from the outside.

use futures_util::StreamExt;
use sysdeck_core::keyring::prompt::Verdict;
use zbus::OwnedObjectPath;

use super::*;

const LOCKED: &str = "org.freedesktop.Secret.Error.IsLocked";

#[tokio::test(flavor = "multi_thread")]
async fn a_search_of_a_locked_keyring_asks_for_the_password_and_then_for_the_program() {
    let rig = rig("search-locked", true, vec![Some(Verdict::Always); 2]).await;
    rig.shared
        .with(|state, now| {
            let fields = crate::state::Fields {
                name: "Site".to_owned(),
                attributes: [("user".to_owned(), "ana".to_owned())].into(),
                secret: zeroize::Zeroizing::new("s".to_owned()),
                notes: zeroize::Zeroizing::default(),
            };
            state.add(sysdeck_vault::Kind::Password, fields, 1, now)
        })
        .unwrap();
    rig.shared.lock();
    let found = rig.search(&rig.client, &[("user", "ana")]).await.unwrap();
    assert_eq!(found.len(), 1);
    assert!(rig.shared.with(|state, _| state.is_unlocked()));
    assert_eq!(rig.asked(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_who_does_not_open_the_keyring_makes_a_search_that_finds_nothing() {
    let rig = rig("search-closed", false, vec![Some(Verdict::Always); 2]).await;
    rig.user.passwords.lock().unwrap().clear();
    rig.user.passwords.lock().unwrap().push_back(None);
    assert!(rig.search(&rig.client, &[]).await.unwrap().is_empty());
    assert!(!rig.shared.with(|state, _| state.is_unlocked()));
    assert_eq!(rig.asked(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn storing_in_a_keyring_that_stays_locked_says_it_is_locked() {
    let rig = rig("store-locked", false, vec![Some(Verdict::Always); 2]).await;
    rig.user.passwords.lock().unwrap().clear();
    rig.user.passwords.lock().unwrap().push_back(None);
    let session = rig.open_session(&rig.client).await;
    let stored = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await;
    assert_eq!(error_name(&stored.unwrap_err()), LOCKED);
}

#[tokio::test(flavor = "multi_thread")]
async fn unlock_of_an_open_keyring_answers_at_once_with_the_objects_that_are_ours() {
    let rig = rig("unlock-open", true, vec![]).await;
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let asked = vec![
        object(COLLECTION_PATH),
        object("/org/elsewhere"),
        object(ALIAS_PATH),
    ];
    let (done, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
        service.call("Unlock", &(asked,)).await.unwrap();
    assert_eq!(done, [object(COLLECTION_PATH), object(ALIAS_PATH)]);
    assert_eq!(prompt.as_str(), "/");
}

#[tokio::test(flavor = "multi_thread")]
async fn unlock_of_a_locked_keyring_gives_a_prompt_that_opens_it_and_says_so() {
    let rig = rig("unlock-locked", false, vec![]).await;
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let (done, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = service
        .call("Unlock", &(vec![object(COLLECTION_PATH)],))
        .await
        .unwrap();
    assert!(done.is_empty());
    assert!(
        prompt
            .as_str()
            .starts_with("/org/freedesktop/secrets/prompt/p")
    );
    let prompt = rig
        .proxy(
            &rig.client,
            prompt.as_str(),
            "org.freedesktop.Secret.Prompt",
        )
        .await;
    let mut completed = prompt.receive_signal("Completed").await.unwrap();
    prompt.call::<_, _, ()>("Prompt", &("",)).await.unwrap();
    let signal = completed.next().await.unwrap();
    let (dismissed, result): (bool, OwnedValue) = signal.body().deserialize().unwrap();
    assert!(!dismissed);
    let objects: Vec<OwnedObjectPath> = result.try_into().unwrap();
    assert_eq!(objects, [object(COLLECTION_PATH)]);
    assert!(rig.shared.with(|state, _| state.is_unlocked()));
    // The prompt ended: its object is gone.
    for _ in 0..100 {
        if prompt.call::<_, _, ()>("Dismiss", &()).await.is_err() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the prompt is still there");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_that_the_user_closes_is_dismissed_and_the_keyring_stays_locked() {
    let rig = rig("unlock-closed", false, vec![]).await;
    rig.user.passwords.lock().unwrap().clear();
    rig.user.passwords.lock().unwrap().push_back(None);
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = service
        .call("Unlock", &(vec![object(COLLECTION_PATH)],))
        .await
        .unwrap();
    let prompt = rig
        .proxy(
            &rig.client,
            prompt.as_str(),
            "org.freedesktop.Secret.Prompt",
        )
        .await;
    let mut completed = prompt.receive_signal("Completed").await.unwrap();
    prompt.call::<_, _, ()>("Prompt", &("",)).await.unwrap();
    let signal = completed.next().await.unwrap();
    let (dismissed, result): (bool, OwnedValue) = signal.body().deserialize().unwrap();
    assert!(dismissed);
    let objects: Vec<OwnedObjectPath> = result.try_into().unwrap();
    assert!(objects.is_empty());
    assert!(!rig.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn lock_wipes_the_key_and_the_collection_says_it_is_locked() {
    let rig = rig("lock", true, vec![]).await;
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let (done, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = service
        .call(
            "Lock",
            &(vec![object(COLLECTION_PATH), object("/org/elsewhere")],),
        )
        .await
        .unwrap();
    assert_eq!(done, [object(COLLECTION_PATH)]);
    assert_eq!(prompt.as_str(), "/");
    assert!(!rig.shared.with(|state, _| state.is_unlocked()));
    let collection = rig.proxy(&rig.client, COLLECTION_PATH, COLLECTION).await;
    assert!(collection.get_property::<bool>("Locked").await.unwrap());
    let items: Vec<OwnedObjectPath> = collection.get_property("Items").await.unwrap();
    assert!(items.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_item_of_a_locked_keyring_says_it_is_locked_and_says_nothing_else() {
    let rig = rig("item-locked", true, vec![Some(Verdict::Always); 2]).await;
    let session = rig.open_session(&rig.client).await;
    let item = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await
        .unwrap();
    let proxy = rig.proxy(&rig.client, item.as_str(), ITEM).await;
    assert!(!proxy.get_property::<bool>("Locked").await.unwrap());
    rig.shared.lock();
    assert!(proxy.get_property::<bool>("Locked").await.unwrap());
    assert_eq!(proxy.get_property::<String>("Label").await.unwrap(), "");
    assert!(
        proxy
            .get_property::<HashMap<String, String>>("Attributes")
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_that_was_dismissed_ends_dismissed_with_nothing_unlocked() {
    let rig = rig("dismissed", false, vec![]).await;
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = service
        .call("Unlock", &(vec![object(COLLECTION_PATH)],))
        .await
        .unwrap();
    let prompt = rig
        .proxy(
            &rig.client,
            prompt.as_str(),
            "org.freedesktop.Secret.Prompt",
        )
        .await;
    let mut completed = prompt.receive_signal("Completed").await.unwrap();
    prompt.call::<_, _, ()>("Dismiss", &()).await.unwrap();
    prompt.call::<_, _, ()>("Prompt", &("",)).await.unwrap();
    let signal = completed.next().await.unwrap();
    let (dismissed, result): (bool, OwnedValue) = signal.body().deserialize().unwrap();
    assert!(dismissed);
    let objects: Vec<OwnedObjectPath> = result.try_into().unwrap();
    assert!(objects.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn locking_what_is_not_ours_locks_nothing() {
    let rig = rig("lock-none", true, vec![]).await;
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let (done, _): (Vec<OwnedObjectPath>, OwnedObjectPath) = service
        .call("Lock", &(vec![object("/org/elsewhere")],))
        .await
        .unwrap();
    assert!(done.is_empty());
    assert!(rig.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn too_many_prompts_waiting_for_their_client_drop_the_oldest() {
    let rig = rig("prompts", false, vec![]).await;
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let mut paths = Vec::new();
    for _ in 0..=prompt::MOST_WAITING {
        let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = service
            .call("Unlock", &(vec![object(COLLECTION_PATH)],))
            .await
            .unwrap();
        paths.push(prompt);
    }
    let oldest = rig
        .proxy(
            &rig.client,
            paths[0].as_str(),
            "org.freedesktop.Secret.Prompt",
        )
        .await;
    assert!(oldest.call::<_, _, ()>("Dismiss", &()).await.is_err());
    let newest = rig
        .proxy(
            &rig.client,
            paths[paths.len() - 1].as_str(),
            "org.freedesktop.Secret.Prompt",
        )
        .await;
    assert!(newest.call::<_, _, ()>("Dismiss", &()).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn after_the_user_closes_the_window_a_program_does_not_bring_it_up_again_at_once() {
    let rig = rig("unlock-calm", false, vec![]).await;
    // The user closes the first window; the right password would be typed in a second one.
    rig.user.passwords.lock().unwrap().clear();
    rig.user.passwords.lock().unwrap().push_back(None);
    rig.user.passwords.lock().unwrap().push_back(Some(PASSWORD));
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    for _ in 0..2 {
        let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = service
            .call("Unlock", &(vec![object(COLLECTION_PATH)],))
            .await
            .unwrap();
        let prompt = rig
            .proxy(
                &rig.client,
                prompt.as_str(),
                "org.freedesktop.Secret.Prompt",
            )
            .await;
        let mut completed = prompt.receive_signal("Completed").await.unwrap();
        prompt.call::<_, _, ()>("Prompt", &("",)).await.unwrap();
        let signal = completed.next().await.unwrap();
        let (dismissed, _): (bool, OwnedValue) = signal.body().deserialize().unwrap();
        assert!(dismissed);
    }
    // Nobody was asked the second time: the password is still to be typed, the vault locked.
    assert_eq!(rig.user.passwords.lock().unwrap().len(), 1);
    assert!(!rig.shared.with(|state, _| state.is_unlocked()));
    // And a search, which needs the vault, does not ask either.
    assert!(rig.search(&rig.client, &[]).await.unwrap().is_empty());
    assert_eq!(rig.user.passwords.lock().unwrap().len(), 1);
}
