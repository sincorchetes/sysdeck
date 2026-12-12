use std::{
    os::unix::net::UnixStream,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};

use sysdeck_core::session_power::Action;
use wayland_protocols::ext::idle_notify::v1::server::{
    ext_idle_notification_v1::ExtIdleNotificationV1 as Notification,
    ext_idle_notifier_v1::{ExtIdleNotifierV1 as Notifier, Request},
};
use wayland_server::{
    Client, DataInit, Dispatch as Serve, Display, DisplayHandle, GlobalDispatch, New,
    protocol::wl_seat::WlSeat as Seat,
};

use super::*;

/// A compositor that says "idle" at once to whatever is asked of it, then that somebody is back,
/// and records the waits.
struct Compositor(Sender<u32>);

impl Serve<Notifier, ()> for Compositor {
    fn request(
        compositor: &mut Self,
        _: &Client,
        _: &Notifier,
        request: Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let Request::GetIdleNotification { id, timeout, .. } = request {
            let notification = data.init(id, ());
            notification.idled();
            notification.resumed();
            compositor.0.send(timeout).unwrap();
        }
    }
}

macro_rules! offers {
    ($interface:ty) => {
        impl GlobalDispatch<$interface, ()> for Compositor {
            fn bind(
                _: &mut Self,
                _: &DisplayHandle,
                _: &Client,
                new: New<$interface>,
                _: &(),
                data: &mut DataInit<'_, Self>,
            ) {
                data.init(new, ());
            }
        }
    };
}
offers!(Notifier);
offers!(Seat);

macro_rules! ignores {
    ($interface:ty) => {
        impl Serve<$interface, ()> for Compositor {
            fn request(
                _: &mut Self,
                _: &Client,
                _: &$interface,
                _: <$interface as wayland_server::Resource>::Request,
                _: &(),
                _: &DisplayHandle,
                _: &mut DataInit<'_, Self>,
            ) {
            }
        }
    };
}
ignores!(Seat);
ignores!(Notification);

struct NoData;
impl wayland_server::backend::ClientData for NoData {}

/// The client side, and the waits the compositor was asked for.
fn compositor() -> (Idle, Receiver<u32>) {
    let (client_side, server_side) = UnixStream::pair().unwrap();
    let mut display = Display::<Compositor>::new().unwrap();
    let mut handle = display.handle();
    handle.create_global::<Compositor, Seat, _>(1, ());
    handle.create_global::<Compositor, Notifier, _>(1, ());
    handle.insert_client(server_side, Arc::new(NoData)).unwrap();
    let (asked, waits) = mpsc::channel();
    std::thread::spawn(move || {
        let mut state = Compositor(asked);
        loop {
            display.dispatch_clients(&mut state).unwrap();
            display.flush_clients().unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let connection = Connection::from_socket(client_side).unwrap();
    (Idle::over(connection).unwrap(), waits)
}

fn lock_after(minutes: u32) -> IdleStep {
    IdleStep {
        seconds: minutes * 60,
        then: IdleThen::Lock,
    }
}

async fn due(idle: &mut Idle) -> Heard {
    tokio::time::timeout(Duration::from_secs(5), idle.due())
        .await
        .expect("the compositor answers")
        .expect("the compositor is there")
}

#[tokio::test(flavor = "multi_thread")]
async fn each_step_is_asked_for_in_milliseconds_and_told_when_due() {
    let (mut idle, waits) = compositor();
    let suspend = IdleThen::Do(Action::Suspend);

    idle.follow(vec![
        lock_after(5),
        IdleStep {
            seconds: 30 * 60,
            then: suspend,
        },
    ])
    .unwrap();
    let told = [due(&mut idle).await, due(&mut idle).await];

    // Somebody coming back after these says nothing: only the dimming is undone by it.
    assert_eq!(told, [Heard::Due(IdleThen::Lock), Heard::Due(suspend)]);
    assert_eq!(waits.try_iter().collect::<Vec<_>>(), [300_000, 1_800_000]);
}

#[tokio::test(flavor = "multi_thread")]
async fn somebody_coming_back_is_told_only_after_a_dimming() {
    let (mut idle, waits) = compositor();

    idle.follow(vec![IdleStep {
        seconds: 30,
        then: IdleThen::Dim,
    }])
    .unwrap();
    let told = [due(&mut idle).await, due(&mut idle).await];

    assert_eq!(told, [Heard::Due(IdleThen::Dim), Heard::Active]);
    assert_eq!(waits.try_iter().collect::<Vec<_>>(), [30_000]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_plan_is_not_asked_for_again_and_a_new_one_is() {
    let (mut idle, waits) = compositor();

    idle.follow(vec![lock_after(5)]).unwrap();
    due(&mut idle).await;
    idle.follow(vec![lock_after(5)]).unwrap();
    idle.follow(vec![lock_after(1)]).unwrap();
    due(&mut idle).await;

    assert_eq!(waits.try_iter().collect::<Vec<_>>(), [300_000, 60_000]);
}
