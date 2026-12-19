//! The work on a task of its own: libvirt is not asked on the thread that draws, and the
//! blocking hypervisor runs where blocking is allowed.

use crate::{
    ID,
    work::{Opened, Request, Tagged, run},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use sysdeck_libvirt::{DomainUuid, Hypervisor};
use sysdeck_panel::{Job, Outbox};
use tokio::task::spawn_blocking;

/// How often the list is read while the panel is on screen. Each machine takes a few calls, so
/// this is not shorter.
pub const LIST_EVERY: Duration = Duration::from_secs(5);

/// One request, answered once.
pub fn ask(hypervisor: Arc<dyn Hypervisor>, request: Request) -> Job {
    Job::new(ID, move |out| async move {
        read(&hypervisor, request, &out).await;
    })
}

/// The same request again and again, only while the panel is on screen (`Outbox::rest`) and while
/// this connection is the one that is shown: when `live` goes down the job ends, and a new one is
/// made when the connection is shown again.
pub fn poll(
    hypervisor: Arc<dyn Hypervisor>,
    request: Request,
    every: Duration,
    live: Arc<AtomicBool>,
) -> Job {
    Job::new(ID, move |out| async move {
        out.when_shown().await;
        while live.load(Ordering::SeqCst) && read(&hypervisor, request.clone(), &out).await {
            out.rest(every).await;
        }
    })
}

/// Opens the console of a machine, off the thread of the task: the connection that carries it is
/// made for it, and polkit may ask the person for a password while it is.
pub fn open_console(hypervisor: Arc<dyn Hypervisor>, uuid: DomainUuid, name: String) -> Job {
    Job::new(ID, move |out| async move {
        let connection = hypervisor.connection();
        let Ok(result) = spawn_blocking(move || hypervisor.open_console(uuid)).await else {
            return;
        };
        out.send::<Opened>(Opened {
            connection,
            name,
            result,
        })
        .await;
    })
}

/// Runs the request off the thread of the task, and answers tagged with the connection it was
/// asked of. `false` when the panel is gone and the job should stop.
async fn read(hypervisor: &Arc<dyn Hypervisor>, request: Request, out: &Outbox) -> bool {
    let hypervisor = Arc::clone(hypervisor);
    let connection = hypervisor.connection();
    let Ok(reply) = spawn_blocking(move || run(hypervisor.as_ref(), request)).await else {
        return false;
    };
    out.send::<Tagged>(Tagged { connection, reply }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::Reply;
    use sysdeck_libvirt::{Call, FakeHypervisor, World};
    use sysdeck_machine_spec::Connection;
    use sysdeck_panel::Visibility;
    use tokio::{
        sync::mpsc,
        time::{Instant, sleep},
    };

    /// The next message, or a failure: a job that goes silent must not hang the test.
    async fn next<T>(rx: &mut mpsc::Receiver<T>) {
        tokio::time::timeout(Duration::from_secs(30), rx.recv())
            .await
            .expect("a message within 30 seconds")
            .expect("the job is still there");
    }

    fn live() -> Arc<AtomicBool> {
        Arc::new(AtomicBool::new(true))
    }

    #[tokio::test]
    async fn an_answer_names_the_connection_that_was_asked() {
        let system: Arc<dyn Hypervisor> =
            Arc::new(FakeHypervisor::new(Connection::System, World::sample(1)));
        let (tx, mut rx) = mpsc::channel(4);
        ask(system, Request::List).into_future(tx).await;
        let tagged = rx
            .recv()
            .await
            .unwrap()
            .message
            .downcast::<Tagged>()
            .unwrap();
        assert_eq!(tagged.connection, Connection::System);
    }

    #[tokio::test(start_paused = true)]
    async fn a_poll_of_a_connection_that_is_not_shown_any_more_ends() {
        let shown = Visibility::default();
        shown.show_only(Some(ID));
        let flag = live();
        let (tx, mut rx) = mpsc::channel(16);
        let hypervisor: Arc<dyn Hypervisor> = fake();
        let job = poll(hypervisor, Request::List, LIST_EVERY, flag.clone());
        let task = tokio::spawn(job.into_future_in(tx, &shown));
        next(&mut rx).await;
        flag.store(false, Ordering::SeqCst);
        assert!(
            tokio::time::timeout(Duration::from_secs(600), task)
                .await
                .is_ok(),
            "the poll went on reading a connection that is not on screen"
        );
    }

    fn fake() -> Arc<FakeHypervisor> {
        Arc::new(FakeHypervisor::new(Connection::Session, World::sample(1)))
    }

    #[tokio::test]
    async fn an_ask_reads_once_and_reports_tagged_with_the_panel() {
        let fake = fake();
        let (tx, mut rx) = mpsc::channel(4);
        ask(fake.clone(), Request::List).into_future(tx).await;
        let update = rx.recv().await.unwrap();
        assert_eq!(update.panel, ID);
        let tagged = update.message.downcast::<Tagged>().unwrap();
        assert_eq!(tagged.connection, Connection::Session);
        assert!(matches!(tagged.reply, Reply::List(Ok(list)) if list.len() == 1));
        assert_eq!(fake.calls(), [Call::ListDomains]);
        assert!(rx.recv().await.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn a_poll_ends_when_the_panel_is_gone() {
        let shown = Visibility::default();
        shown.show_only(Some(ID));
        let (tx, rx) = mpsc::channel(1);
        drop(rx);
        let hypervisor: Arc<dyn Hypervisor> = fake();
        let job = poll(hypervisor, Request::List, LIST_EVERY, live()).into_future_in(tx, &shown);
        assert!(
            tokio::time::timeout(Duration::from_secs(600), job)
                .await
                .is_ok(),
            "the job went on with nobody to listen"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_list_is_read_every_five_seconds_and_only_while_the_panel_is_shown() {
        let fake = fake();
        let shown = Visibility::default();
        let (tx, mut rx) = mpsc::channel(16);
        let hypervisor: Arc<dyn Hypervisor> = fake.clone();
        tokio::spawn(
            poll(hypervisor, Request::List, LIST_EVERY, live()).into_future_in(tx, &shown),
        );

        sleep(Duration::from_secs(60)).await;
        assert!(
            fake.calls().is_empty(),
            "nothing is read while the panel is hidden"
        );

        shown.show_only(Some(ID));
        next(&mut rx).await;
        let first = Instant::now();
        assert_eq!(fake.calls().len(), 1);

        sleep(Duration::from_millis(4900)).await;
        assert_eq!(fake.calls().len(), 1, "not before the interval");
        next(&mut rx).await;
        assert_eq!(first.elapsed(), LIST_EVERY);

        shown.show_only(None);
        sleep(Duration::from_secs(60)).await;
        assert_eq!(
            fake.calls().len(),
            2,
            "it rests again when the panel is hidden"
        );

        shown.show_only(Some(ID));
        next(&mut rx).await;
        assert_eq!(fake.calls().len(), 3);
    }
}
