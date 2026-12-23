//! `sysdeck-powerd` on the private bus: it writes down the profile it is asked to apply.

use zbus::interface;

use super::{Calls, Fake, Machine};

/// `sysdeck-powerd` as the panel sees it: it writes down the profile it is asked to apply.
struct FakeSysdeckPower {
    calls: Calls,
}

#[interface(name = "org.sysdeck.Power1")]
impl FakeSysdeckPower {
    fn apply_profile(&self, profile: String, interactive: bool) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("Apply {profile} {interactive}"));
    }
}

impl Fake {
    /// Puts `sysdeck-powerd` on the bus too.
    pub async fn with_sysdeck_power(machine: Machine) -> Self {
        let fake = Self::start(machine).await;
        fake._server
            .request_name("org.sysdeck.Power1")
            .await
            .unwrap();
        fake._server
            .object_server()
            .at(
                "/org/sysdeck/Power1",
                FakeSysdeckPower {
                    calls: fake.calls.clone(),
                },
            )
            .await
            .unwrap();
        fake
    }
}
