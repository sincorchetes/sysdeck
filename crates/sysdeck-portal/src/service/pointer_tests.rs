//! Whether the pointer is in the picture: only when the program asks for it that way.

use super::tests::{SCREEN, SESSION, create, select_with, served, start};
use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn the_pointer_is_in_the_picture_only_if_the_program_asks() {
    for (cursor, wanted) in [(None, false), (Some(1), false), (Some(2), true)] {
        let (proxy, fake, _server, _bus) = served(|| Outcome::Streams(vec![SCREEN])).await;
        create(&proxy, SESSION).await;
        assert_eq!(select_with(&proxy, None, cursor).await, DONE);
        assert_eq!(start(&proxy).await.0, DONE);
        assert_eq!(fake.wanted.lock().unwrap().pointer, wanted, "{cursor:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cursor_mode_that_is_not_offered_is_refused() {
    let (proxy, _fake, _server, _bus) = served(|| Outcome::Failed).await;
    create(&proxy, SESSION).await;
    // The pointer as data on the side, both at once, and none of them.
    for cursor in [4, 3, 0, 8] {
        assert_eq!(
            select_with(&proxy, None, Some(cursor)).await,
            OTHER,
            "{cursor}"
        );
    }
}
