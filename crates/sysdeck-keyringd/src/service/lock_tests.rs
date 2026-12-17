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
