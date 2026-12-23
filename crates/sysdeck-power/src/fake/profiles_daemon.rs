//! `power-profiles-daemon` on the private bus: three profiles and a log of what is asked.

use std::collections::HashMap;

use zbus::{OwnedVariant, Variant, fdo, interface};

use super::{Calls, Machine};

fn var<'a, T: Into<Variant<'a>>>(value: T) -> OwnedVariant {
    OwnedVariant::try_from(value.into()).unwrap()
}

pub(super) struct FakeDaemon {
    pub(super) active: String,
    pub(super) machine: Machine,
    pub(super) calls: Calls,
}

#[interface(name = "org.freedesktop.UPower.PowerProfiles")]
impl FakeDaemon {
    #[zbus(property)]
    fn active_profile(&self) -> String {
        self.active.clone()
    }

    #[zbus(property)]
    fn set_active_profile(&mut self, name: String) -> zbus::Result<()> {
        self.calls.lock().unwrap().push(format!("Set {name}"));
        if self.machine.refuses {
            return Err(fdo::Error::AccessDenied("not allowed".into()).into());
        }
        self.active = name;
        Ok(())
    }

    #[zbus(property)]
    fn profiles(&self) -> Vec<HashMap<String, OwnedVariant>> {
        ["power-saver", "balanced", "performance"]
            .iter()
            .map(|name| {
                HashMap::from([
                    ("Profile".to_owned(), var(*name)),
                    ("Driver".to_owned(), var("amd_pstate")),
                ])
            })
            .collect()
    }

    #[zbus(property)]
    fn performance_degraded(&self) -> String {
        self.machine.degraded.into()
    }

    #[zbus(property)]
    fn active_profile_holds(&self) -> Vec<HashMap<String, OwnedVariant>> {
        vec![HashMap::from([
            ("Profile".to_owned(), var("performance")),
            ("ApplicationId".to_owned(), var("org.game.Play")),
            ("Reason".to_owned(), var("Playing")),
        ])]
    }

    #[zbus(property)]
    fn battery_aware(&self) -> bool {
        true
    }
}
