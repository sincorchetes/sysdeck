//! The door of the keyring for the tests of its owners (feature `testing`): opened next to the bus
//! of a test, as the service opens it next to the bus of a session, with this test program as the
//! owner that comes in (a probe of the test tells it, with the user's own build standing in for
//! root's). Never in the service.

use std::{
    fs,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::Path,
    sync::Arc,
    time::Duration,
};

use sysdeck_core::keyring::door as place;
use sysdeck_owners::{Owners, Probe, door::Probes, testing};

use crate::{
    prompt::Inside,
    service::{Service, unsaved::Unsaved},
    shared::Shared,
};

/// The probe of the test, for the program that runs it, which the user keeps.
fn probe() -> std::io::Result<Arc<Probe>> {
    testing::probe_of_this_program()
        .ok_or_else(|| std::io::Error::other("this program is not kept as an installed one is"))
}

/// The runtime folder of the bus at `address` (`unix:path=<folder>/<socket>`).
pub fn runtime_of(address: &str) -> Option<&Path> {
    let socket = address.strip_prefix("unix:path=")?.split(',').next()?;
    Path::new(socket).parent()
}

/// Opens the door in the runtime folder `runtime`, where the keyring of `shared` serves its
/// owners, told by `owners` on each call as the service tells them. On the runtime of the caller.
pub fn open(runtime: &Path, shared: Arc<Shared>, owners: Arc<dyn Owners>) -> std::io::Result<()> {
    let socket = place::path_in(runtime);
    let folder = socket
        .parent()
        .ok_or_else(|| std::io::Error::other("a door with no folder"))?;
    fs::create_dir_all(folder)?;
    fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    let listener = UnixListener::bind(&socket)?;
    let probes = Probes {
        owner: Some(probe()?),
        prompter: None,
    };
    let serving = super::Serving {
        owners: Box::new(move || {
            (
                Service::new(shared.clone(), owners.clone()),
                Unsaved::new(shared.clone(), owners.clone()),
            )
        }),
        prompter: Arc::new(Inside::new(|| Box::pin(async { true }), Duration::ZERO)),
    };
    tokio::spawn(super::serve(listener, probes, serving));
    Ok(())
}
