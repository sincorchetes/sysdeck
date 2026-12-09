//! The job that reads the audit each time the panel asks. It changes nothing.

use std::sync::Arc;

use sysdeck_core::security::Audit;
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{ID, bus::Auditor};

/// What the job answers: whose services were read (the user's own when `user`) and what came of it.
#[derive(Debug)]
pub struct Reading {
    pub user: bool,
    pub result: Result<Audit, String>,
}

/// The job, to be started once. It ends when the panel or the UI is gone. Each `bool` it receives
/// asks for one reading, of the user's own services when true.
pub fn job(auditor: Arc<dyn Auditor>, asks: mpsc::Receiver<bool>) -> Job {
    Job::new(ID, move |out| run(auditor, asks, out))
}

async fn run(auditor: Arc<dyn Auditor>, mut asks: mpsc::Receiver<bool>, out: Outbox) {
    while let Some(user) = asks.recv().await {
        let result = auditor.audit(user).await;
        if !out.send(Reading { user, result }).await {
            return;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use futures_util::future::BoxFuture;
    use sysdeck_panel::Update;

    use super::*;

    /// An auditor that answers with an empty audit, or refuses.
    pub struct Fake {
        pub refuse: bool,
    }

    impl Auditor for Fake {
        fn audit(&self, _user: bool) -> BoxFuture<'_, Result<Audit, String>> {
            let refuse = self.refuse;
            Box::pin(async move {
                if refuse {
                    Err("no".into())
                } else {
                    Ok(Audit::default())
                }
            })
        }
    }

    async fn answer(refuse: bool, user: bool) -> Reading {
        let (asks, waiting) = mpsc::channel(1);
        let (tx, mut updates) = mpsc::channel::<Update>(4);
        tokio::spawn(job(Arc::new(Fake { refuse }), waiting).into_future(tx));
        asks.send(user).await.unwrap();
        *updates
            .recv()
            .await
            .unwrap()
            .message
            .downcast::<Reading>()
            .unwrap()
    }

    #[tokio::test]
    async fn each_ask_is_answered_with_whose_services_were_read() {
        let reading = answer(false, true).await;
        assert!(reading.user && reading.result.is_ok());
    }

    #[tokio::test]
    async fn a_refusal_is_reported_not_raised() {
        assert_eq!(answer(true, false).await.result.unwrap_err(), "no");
    }

    #[tokio::test]
    async fn the_job_ends_when_the_panel_is_gone() {
        let (asks, waiting) = mpsc::channel(1);
        let (tx, _updates) = mpsc::channel::<Update>(1);
        let done = tokio::spawn(job(Arc::new(Fake { refuse: false }), waiting).into_future(tx));
        drop(asks);
        done.await.unwrap();
    }
}
