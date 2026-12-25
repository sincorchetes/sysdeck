//! `linux-drm-syncobj` (explicit sync): a program names the point of a timeline that is
//! reached when its picture is finished, and another for us to signal when we are done with
//! it. A commit is held until the first is reached; `sysdeck_compositor` signals the second when the
//! buffer is replaced.

use sysdeck_compositor::reexports::calloop::{LoopHandle, RegistrationToken};
use sysdeck_compositor::reexports::wayland_server::backend::protocol::ProtocolError;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::reexports::wayland_server::{Client, DisplayHandle, Resource};
use sysdeck_compositor::wayland::compositor::{CompositorHandler, add_blocker, with_states};
use sysdeck_compositor::wayland::drm_syncobj::{
    DrmSyncPoint, DrmSyncobjCachedState, DrmSyncobjHandler, DrmSyncobjState,
};

use sysdeck_compositor::reexports::wayland_protocols::wp::linux_drm_syncobj::v1::server::wp_linux_drm_syncobj_timeline_v1::WpLinuxDrmSyncobjTimelineV1;

use crate::app::App;
use crate::budget::Thing;
use crate::client::ClientState;
use crate::state::State;
use waiting::Waiting;

mod waiting;

/// `wl_display.error.no_memory`.
const NO_MEMORY: u32 = 2;

pub struct ExplicitSync {
    /// `None` when the card cannot tell us when a point is reached: not announced then.
    pub protocol: Option<DrmSyncobjState>,
    events: LoopHandle<'static, App>,
    waiting: Waiting<Client, RegistrationToken>,
}

impl ExplicitSync {
    pub fn new(events: LoopHandle<'static, App>) -> Self {
        Self {
            protocol: None,
            events,
            waiting: Waiting::default(),
        }
    }

    /// Lets go of what was held for programs that left.
    pub fn forget_the_gone(&mut self) {
        let gone = |client: &Client| {
            client
                .get_data::<ClientState>()
                .is_none_or(ClientState::is_gone)
        };
        for source in self.waiting.abandoned(gone) {
            self.events.remove(source);
        }
    }
}

impl DrmSyncobjHandler for State {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.sync.protocol.as_mut()
    }

    fn timeline_imported(&mut self, timeline: &WpLinuxDrmSyncobjTimelineV1) {
        self.count_for(timeline, Thing::Timeline);
    }

    fn timeline_destroyed(&mut self, timeline: &WpLinuxDrmSyncobjTimelineV1) {
        self.discount_for(timeline, Thing::Timeline);
    }
}

/// Run before each commit of a surface.
pub fn wait_for_picture(state: &mut State, display: &DisplayHandle, surface: &WlSurface) {
    let acquire = with_states(surface, |states| {
        let mut cached = states.cached_state.get::<DrmSyncobjCachedState>();
        cached.pending().acquire_point.clone()
    });
    let (Some(acquire), Some(client)) = (acquire, surface.client()) else {
        return;
    };
    if !state.sync.waiting.has_room(&client) {
        refuse(&client, display);
        return;
    }
    if let Err(error) = hold(state, surface, client, &acquire) {
        // The picture may be shown unfinished: the program's own window, nothing else.
        eprintln!("sysdeck-wm: could not wait for a picture: {error}");
    }
}

fn hold(
    state: &mut State,
    surface: &WlSurface,
    client: Client,
    acquire: &DrmSyncPoint,
) -> Result<(), Box<dyn std::error::Error>> {
    let (blocker, reached) = acquire.generate_blocker()?;
    let number = state.sync.waiting.number();
    let waiter = client.clone();
    let source = state
        .sync
        .events
        .insert_source(reached, move |_, _, app| {
            app.state.sync.waiting.finished(number);
            let display = app.state.display.clone();
            app.state
                .client_compositor_state(&waiter)
                .blocker_cleared(&mut app.state, &display);
            Ok(())
        })
        .map_err(|error| error.error)?;
    state.sync.waiting.add(number, client, source);
    add_blocker(surface, blocker);
    Ok(())
}

fn refuse(client: &Client, display: &DisplayHandle) {
    eprintln!("sysdeck-wm: a program left too many pictures unfinished: disconnected");
    client.kill(
        display,
        ProtocolError {
            code: NO_MEMORY,
            object_id: 1,
            object_interface: "wl_display".into(),
            message: "too many commits waiting for their acquire point".into(),
        },
    );
}
