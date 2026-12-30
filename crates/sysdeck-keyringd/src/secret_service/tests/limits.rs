//! The bounds of what a program can ask, and what the service keeps of its questions.

use futures_util::StreamExt;
use sysdeck_core::keyring::prompt::Verdict;
use zbus::OwnedObjectPath;

use super::*;

const PROMPT: &str = "org.freedesktop.Secret.Prompt";

async fn locked_unlock(rig: &Rig) -> OwnedObjectPath {
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = service
        .call("Unlock", &(vec![object(COLLECTION_PATH)],))
        .await
        .unwrap();
    prompt
}

fn waiting(rig: &Rig) -> Vec<String> {
    rig.ctx.prompts.lock().unwrap().iter().cloned().collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn exactly_the_most_prompts_wait_and_the_next_one_drops_the_oldest() {
    let rig = rig("waiting", false, vec![]).await;
    let mut paths = Vec::new();
    for _ in 0..prompt::MOST_WAITING {
        paths.push(locked_unlock(&rig).await);
    }
    assert_eq!(waiting(&rig).len(), prompt::MOST_WAITING);
    let oldest = rig.proxy(&rig.client, paths[0].as_str(), PROMPT).await;
    oldest.call::<_, _, ()>("Dismiss", &()).await.unwrap();
    paths.push(locked_unlock(&rig).await);
    assert_eq!(waiting(&rig).len(), prompt::MOST_WAITING);
    assert!(oldest.call::<_, _, ()>("Dismiss", &()).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_that_ended_is_no_longer_kept_and_the_others_are() {
    let rig = rig("ended", false, vec![]).await;
    let first = locked_unlock(&rig).await;
    let second = locked_unlock(&rig).await;
    assert_eq!(waiting(&rig), [first.to_string(), second.to_string()]);
    let proxy = rig.proxy(&rig.client, first.as_str(), PROMPT).await;
    let mut completed = proxy.receive_signal("Completed").await.unwrap();
    proxy.call::<_, _, ()>("Prompt", &("",)).await.unwrap();
    completed.next().await.unwrap();
    for _ in 0..100 {
        if waiting(&rig) == [second.to_string()] {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the prompt that ended is still kept: {:?}", waiting(&rig));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_asks_once_however_many_times_it_is_called() {
    let rig = rig("once", false, vec![]).await;
    let prompt = locked_unlock(&rig).await;
    let proxy = rig.proxy(&rig.client, prompt.as_str(), PROMPT).await;
    let mut completed = proxy.receive_signal("Completed").await.unwrap();
    proxy.call::<_, _, ()>("Prompt", &("",)).await.unwrap();
    let _ = proxy.call::<_, _, ()>("Prompt", &("",)).await;
    completed.next().await.unwrap();
    assert!(rig.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn get_secrets_takes_the_most_items_and_no_more() {
    let rig = rig("limits-items", true, vec![Some(Verdict::Always); 2]).await;
    let session = rig.open_session(&rig.client).await;
    let service = rig.proxy(&rig.client, SERVICE_PATH, SERVICE).await;
    let path = object(&format!("{COLLECTION_PATH}/{}", "0".repeat(32)));
    type Wire =
        std::collections::HashMap<OwnedObjectPath, (OwnedObjectPath, Vec<u8>, Vec<u8>, String)>;
    let at_most = vec![path.clone(); service::MOST_ITEMS];
    let got: Wire = service
        .call("GetSecrets", &(at_most, session.clone()))
        .await
        .unwrap();
    assert!(got.is_empty());
    let too_many = vec![path; service::MOST_ITEMS + 1];
    let refused = service
        .call::<_, _, Wire>("GetSecrets", &(too_many, session))
        .await;
    assert_eq!(
        error_name(&refused.unwrap_err()),
        "org.freedesktop.DBus.Error.InvalidArgs"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_item_says_when_it_was_made_and_when_it_was_changed() {
    let rig = rig("times", true, vec![Some(Verdict::Always); 2]).await;
    let session = rig.open_session(&rig.client).await;
    let item = rig
        .store(&rig.client, &session, "A", &[("u", "a")], b"1", false)
        .await
        .unwrap();
    rig.search(&rig.client, &[]).await.unwrap();
    let proxy = rig.proxy(&rig.client, item.as_str(), ITEM).await;
    let made: u64 = proxy.get_property("Created").await.unwrap();
    let changed: u64 = proxy.get_property("Modified").await.unwrap();
    // After 2023 and before the year 3000, as the clock of the service says.
    assert!((1_700_000_000..32_000_000_000).contains(&made));
    assert!((1_700_000_000..32_000_000_000).contains(&changed));
    assert!(changed >= made);
}
