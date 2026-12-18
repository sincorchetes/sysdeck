//! The lock command and the nudge, over the bus.

use super::tests::{create, fixture};
use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn the_command_to_lock_locks_the_running_service() {
    let fixture = fixture("command").await;
    create(&fixture).await;
    let client = fixture._bus.connect().await;
    ask_to_lock(&client).await.unwrap();
    assert!(!fixture.shared.with(|state, _| state.is_unlocked()));
}

#[tokio::test(flavor = "multi_thread")]
async fn touching_says_someone_is_there_and_is_fine_when_locked() {
    let fixture = fixture("touch").await;
    fixture.client.call::<_, _, ()>("Touch", &()).await.unwrap();
    create(&fixture).await;
    fixture.client.call::<_, _, ()>("Touch", &()).await.unwrap();
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    fixture.client.call::<_, _, ()>("Touch", &()).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_vault_written_by_another_service_is_refused_as_changed_and_nothing_is_lost() {
    use sysdeck_vault::{Kind, crypto::Params};

    use super::tests::{PASSWORD, error_name, fd};
    use crate::state::{Fields, State};

    let fixture = fixture("changed").await;
    create(&fixture).await;
    // The other service of the same user: unlocked from the same file, it writes first.
    let light = Params {
        memory_kib: 8,
        passes: 1,
        lanes: 1,
    };
    let mut other = State::in_folder(&fixture.folder)
        .unwrap()
        .with_params(light);
    let now = std::time::Instant::now();
    other.unlock(PASSWORD.as_bytes(), now).unwrap();
    let theirs = Fields {
        name: "theirs".into(),
        attributes: Default::default(),
        secret: "x".to_owned().into(),
        notes: String::new().into(),
    };
    other.add(Kind::Password, theirs, 1, now).unwrap();

    let attributes: HashMap<String, String> = HashMap::new();
    let refused = fixture
        .client
        .call::<_, _, String>("Add", &("password", "mine", attributes, fd("y"), fd("")))
        .await
        .unwrap_err();
    assert_eq!(error_name(&refused), "org.sysdeck.Keyring1.Error.Changed");
    // The way out: lock, and the file as the other service left it comes back with its entry.
    fixture.client.call::<_, _, ()>("Lock", &()).await.unwrap();
    fixture
        .client
        .call::<_, _, ()>("Unlock", &(fd(PASSWORD),))
        .await
        .unwrap();
    let rows: Vec<(String, String, String, HashMap<String, String>)> =
        fixture.client.call("List", &()).await.unwrap();
    assert_eq!(
        rows.iter().map(|r| r.2.as_str()).collect::<Vec<_>>(),
        ["theirs"]
    );
}
