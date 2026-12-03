use std::{sync::Mutex, time::Duration};

use sysdeck_panel::Update;
use tokio::{sync::mpsc, time::timeout};

use super::*;

const WAIT: Duration = Duration::from_secs(5);

/// A source that never touches the network: it counts how often it is asked.
struct Canned {
    body: Result<String, String>,
    asked: Mutex<usize>,
}

impl Fetch for Canned {
    fn get(&self) -> Result<String, String> {
        *self.asked.lock().unwrap() += 1;
        self.body.clone()
    }
}

fn canned(body: Result<&str, &str>) -> Arc<Canned> {
    Arc::new(Canned {
        body: body.map(str::to_owned).map_err(str::to_owned),
        asked: Mutex::new(0),
    })
}

async fn next(updates: &mut mpsc::Receiver<Update>) -> Message {
    let update = timeout(WAIT, updates.recv()).await.unwrap().unwrap();
    *update.message.downcast::<Message>().unwrap()
}

fn machine(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("sysdeck-sysinfo-job-{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join("proc/sys/kernel")).unwrap();
    std::fs::write(root.join("proc/sys/kernel/osrelease"), "6.1.0\n").unwrap();
    root
}

fn start(
    name: &str,
    source: Arc<Canned>,
) -> (mpsc::Sender<Request>, mpsc::Receiver<Update>, PathBuf) {
    let root = machine(name);
    let (requests, request_rx) = mpsc::channel(2);
    let (tx, updates) = mpsc::channel(8);
    tokio::spawn(watch(
        root.clone(),
        None,
        source,
        request_rx,
        Outbox::new(ID, tx),
    ));
    (requests, updates, root)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_machine_is_read_at_once_and_again_for_each_request_and_the_network_is_left_alone() {
    let source = canned(Ok("{}"));
    let (requests, mut updates, root) = start("reads", source.clone());
    assert!(matches!(next(&mut updates).await, Message::Info(i) if i.kernel == "6.1.0"));
    std::fs::write(root.join("proc/sys/kernel/osrelease"), "6.2.0\n").unwrap();
    requests.send(Request::Read).await.unwrap();
    assert!(matches!(next(&mut updates).await, Message::Info(i) if i.kernel == "6.2.0"));
    assert_eq!(
        *source.asked.lock().unwrap(),
        0,
        "nothing was asked of the network"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test(flavor = "multi_thread")]
async fn kernel_org_is_asked_only_by_a_request_and_what_it_sends_is_parsed() {
    let body = r#"{"releases": [{"moniker": "longterm", "version": "6.18.66", "iseol": false}]}"#;
    let source = canned(Ok(body));
    let (requests, mut updates, root) = start("asks", source.clone());
    let _ = next(&mut updates).await;
    requests.send(Request::Kernel).await.unwrap();
    let Message::Kernel(Ok(list)) = next(&mut updates).await else {
        panic!("releases expected");
    };
    assert_eq!(list[0].version, "6.18.66");
    assert_eq!(*source.asked.lock().unwrap(), 1);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_or_an_answer_that_is_not_the_list_is_told_and_the_job_goes_on() {
    for source in [canned(Err("no route")), canned(Ok("<html>"))] {
        let (requests, mut updates, root) = start("fails", source);
        let _ = next(&mut updates).await;
        requests.send(Request::Kernel).await.unwrap();
        assert!(matches!(next(&mut updates).await, Message::Kernel(Err(_))));
        requests.send(Request::Read).await.unwrap();
        assert!(matches!(next(&mut updates).await, Message::Info(_)));
        let _ = std::fs::remove_dir_all(root);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_job_ends_when_the_panel_is_gone() {
    let (requests, updates, root) = start("ends", canned(Ok("{}")));
    drop(requests);
    drop(updates);
    tokio::time::sleep(Duration::from_millis(50)).await;
    let _ = std::fs::remove_dir_all(root);
}
