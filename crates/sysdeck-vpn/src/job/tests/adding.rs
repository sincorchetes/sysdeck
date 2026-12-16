use super::*;

#[tokio::test]
async fn the_plugins_are_sent_as_such() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    job.commands.send(Command::LoadPlugins).await.unwrap();
    loop {
        if let Message::Plugins(_) = job.next().await {
            return;
        }
    }
}

#[tokio::test]
async fn a_vpn_that_cannot_be_added_is_sent_as_a_failed_creation() {
    let fake = Fake::start().await;
    let mut job = Watching::start(&fake, LONG).await;
    let command = Command::Create {
        service: "org.freedesktop.NetworkManager.nothing".into(),
        name: "x".into(),
    };
    job.commands.send(command).await.unwrap();
    loop {
        if let Message::Created(result) = job.next().await {
            assert!(result.is_err());
            return;
        }
    }
}
