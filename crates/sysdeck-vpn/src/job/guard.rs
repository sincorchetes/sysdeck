//! A command always ends with an answer: when what runs it never ends, takes too long or
//! panics, the panel gets a sentence instead of "Working..." for good.

use std::{future::Future, time::Duration};

use rust_i18n::t;

/// The longest a command may take. The slowest is saving a VPN while polkit asks for a
/// password, which the user types.
pub const LIMIT: Duration = Duration::from_secs(90);

/// Runs `work` on a task of its own, so that a panic stays there, and gives up after `limit`.
pub async fn within<T, F>(limit: Duration, work: F) -> Result<T, String>
where
    T: Send + 'static,
    F: Future<Output = Result<T, String>> + Send + 'static,
{
    let task = tokio::spawn(work);
    match tokio::time::timeout(limit, task).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err(t!("command_failed").into_owned()),
        Err(_) => Err(t!("command_timed_out").into_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn what_does_not_end_is_given_up_with_a_sentence() {
        let result = within(LIMIT, std::future::pending::<Result<(), String>>()).await;
        assert_eq!(result, Err(t!("command_timed_out").into_owned()));
    }

    #[tokio::test]
    async fn a_panic_is_an_error_not_a_silence() {
        let result = within(LIMIT, async { panic!("boom") }).await;
        let result: Result<(), String> = result;
        assert_eq!(result, Err(t!("command_failed").into_owned()));
    }

    #[tokio::test]
    async fn what_ends_in_time_gives_its_own_result() {
        assert_eq!(within(LIMIT, async { Ok(7) }).await, Ok(7));
        let refused: Result<u8, String> = within(LIMIT, async { Err("no".to_string()) }).await;
        assert_eq!(refused, Err("no".to_string()));
    }
}
