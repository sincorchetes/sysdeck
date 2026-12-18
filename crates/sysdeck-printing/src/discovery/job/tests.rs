use sysdeck_panel::Visibility;
use tokio::{
    sync::mpsc,
    time::{Instant, sleep},
};

use super::*;
use crate::discovery::samples::{Fixed, found};

fn fixed() -> Arc<Fixed> {
    Arc::new(Fixed::new(found()))
}

#[tokio::test]
async fn one_look_has_the_usb_printers_and_the_network_ones_and_is_tagged_with_the_panel() {
    let fixed = fixed();
    let discovery: Arc<dyn Discovery> = fixed.clone();
    let (tx, mut rx) = mpsc::channel(4);
    ask(&discovery).into_future(tx).await;
    let update = rx.recv().await.unwrap();
    assert_eq!(update.panel, ID);
    let reply = update.message.downcast::<Reply>().unwrap();
    assert!(matches!(*reply, Reply::Found(f) if f == found()));
    assert_eq!(fixed.looks(), 1);
    assert!(rx.recv().await.is_none());
}

#[tokio::test]
async fn a_look_without_avahi_still_reports_the_usb_ones() {
    let mut only_usb = found();
    only_usb.network = None;
    let discovery: Arc<dyn Discovery> = Arc::new(Fixed::new(only_usb.clone()));
    assert_eq!(look(&discovery).await, Some(only_usb));
}

#[tokio::test(start_paused = true)]
async fn the_look_is_repeated_every_half_minute_and_only_while_the_panel_is_shown() {
    assert_eq!(EVERY, Duration::from_secs(30));
    let fixed = fixed();
    let discovery: Arc<dyn Discovery> = fixed.clone();
    let shown = Visibility::default();
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(poll(&discovery).into_future_in(tx, &shown));

    sleep(Duration::from_secs(120)).await;
    assert_eq!(
        fixed.looks(),
        0,
        "nothing is looked for while the panel is hidden"
    );

    shown.show_only(Some(ID));
    rx.recv().await.unwrap();
    let first = Instant::now();
    assert_eq!(fixed.looks(), 1);
    sleep(Duration::from_secs(29)).await;
    assert_eq!(fixed.looks(), 1, "not before the interval");
    rx.recv().await.unwrap();
    assert_eq!(first.elapsed(), EVERY);
    assert_eq!(fixed.looks(), 2);

    shown.show_only(None);
    sleep(Duration::from_secs(120)).await;
    assert_eq!(fixed.looks(), 2, "it rests again when the panel is hidden");
}

#[tokio::test(start_paused = true)]
async fn a_poll_stops_when_nobody_listens() {
    let fixed = fixed();
    let discovery: Arc<dyn Discovery> = fixed.clone();
    let (tx, rx) = mpsc::channel(1);
    drop(rx);
    poll(&discovery).into_future(tx).await;
    assert_eq!(fixed.looks(), 1);
}
