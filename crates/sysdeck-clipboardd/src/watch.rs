//! Following the selection of the clipboard through `wlr-data-control`, with no window: each time
//! a program copies, what is offered is looked at (`choose`), read through a pipe with a limit
//! and a time (`read`), and kept (`history`). It runs on a thread of its own, and every read of
//! a program that is slow runs on another, so one program cannot stop the rest.

use std::{
    os::fd::AsFd,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use smithay_client_toolkit::reexports::{
    client::{
        Connection, Dispatch, Proxy, QueueHandle, event_created_child,
        globals::{GlobalListContents, registry_queue_init},
        protocol::{wl_registry::WlRegistry, wl_seat::WlSeat},
    },
    protocols_wlr::data_control::v1::client::{
        zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
        zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
        zwlr_data_control_offer_v1::{self, ZwlrDataControlOfferV1},
    },
};
use zeroize::Zeroizing;

use crate::{capture, choose, choose::remember, history::History, read};

/// The history, as the watcher and the service share it.
pub type Shared = Arc<Mutex<History>>;

/// The types that an offer says it has, as they come.
#[derive(Default)]
struct Offered(Mutex<Vec<String>>);

struct Watch {
    connection: Connection,
    history: Shared,
    reading: Arc<AtomicUsize>,
    finished: bool,
}

/// Follows the selection of the session until the compositor takes the device away. Blocks.
pub fn follow(history: Shared) -> Result<(), String> {
    let connection = Connection::connect_to_env().map_err(|error| error.to_string())?;
    let (globals, mut queue) =
        registry_queue_init::<Watch>(&connection).map_err(|error| error.to_string())?;
    let qh = queue.handle();
    let seat: WlSeat = globals
        .bind(&qh, 1..=1, ())
        .map_err(|error| format!("no seat: {error}"))?;
    let manager: ZwlrDataControlManagerV1 = globals
        .bind(&qh, 1..=2, ())
        .map_err(|error| format!("the compositor has no data control: {error}"))?;
    let _device = manager.get_data_device(&seat, &qh, ());
    let mut watch = Watch {
        connection,
        history,
        reading: Arc::new(AtomicUsize::new(0)),
        finished: false,
    };
    while !watch.finished {
        queue
            .blocking_dispatch(&mut watch)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

impl Watch {
    fn selection(&mut self, offer: ZwlrDataControlOfferV1) {
        let offered = offer
            .data::<Offered>()
            .map(|offered| {
                offered
                    .0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()
            })
            .unwrap_or_default();
        let reads = self
            .history
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reads();
        let Some(pick) = choose::pick(&offered, reads) else {
            offer.destroy();
            return;
        };
        if !read::may_start(self.reading.load(Ordering::SeqCst)) {
            offer.destroy();
            return;
        }
        let Ok((pipe, write)) = rustix::pipe::pipe() else {
            offer.destroy();
            return;
        };
        offer.receive(pick.mime.clone(), write.as_fd());
        drop(write);
        let _ = self.connection.flush();
        offer.destroy();
        self.reading.fetch_add(1, Ordering::SeqCst);
        let (history, reading) = (self.history.clone(), self.reading.clone());
        thread::spawn(move || {
            if let Ok(bytes) = read::up_to(&pipe, pick.limit, read::WAIT)
                && let Some(content) = capture::content_of(&pick, Zeroizing::new(bytes))
            {
                history
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .offer(content);
            }
            reading.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Watch {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for Watch {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: <WlSeat as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrDataControlManagerV1, ()> for Watch {
    fn event(
        _: &mut Self,
        _: &ZwlrDataControlManagerV1,
        _: <ZwlrDataControlManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrDataControlOfferV1, Offered> for Watch {
    fn event(
        _: &mut Self,
        _: &ZwlrDataControlOfferV1,
        event: zwlr_data_control_offer_v1::Event,
        offered: &Offered,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_data_control_offer_v1::Event::Offer { mime_type } = event {
            let mut types = offered.0.lock().unwrap_or_else(PoisonError::into_inner);
            remember(&mut types, mime_type);
        }
    }
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for Watch {
    fn event(
        watch: &mut Self,
        _: &ZwlrDataControlDeviceV1,
        event: zwlr_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_data_control_device_v1::Event;
        match event {
            Event::Selection { id: Some(offer) } => watch.selection(offer),
            // The primary selection changes with every text that is selected: not kept.
            Event::PrimarySelection { id: Some(offer) } => offer.destroy(),
            Event::Finished => watch.finished = true,
            _ => {}
        }
    }

    event_created_child!(Watch, ZwlrDataControlDeviceV1, [
        zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, Offered::default()),
    ]);
}
