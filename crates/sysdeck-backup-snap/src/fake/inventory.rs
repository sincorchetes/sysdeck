use std::path::Path;

use crate::{
    error::RunnerError,
    inventory::{Inventory, Seen},
    name::LvmName,
    report::Step,
};

use super::runner::{FakeRunner, Lv};

impl FakeRunner {
    /// A volume that a crashed run left, or that belongs to someone else, in volume group `vg`.
    pub fn seed(&mut self, lv: &str, tagged: bool, mounted_at: Option<&Path>) {
        self.serial += 1;
        let uuid = format!("{:038}", self.serial);
        let Ok(uuid) = crate::volume::LvUuid::new(&uuid) else {
            return;
        };
        let made = Lv {
            uuid,
            tagged,
            activated: true,
        };
        self.lvs.insert(lv.to_owned(), made);
        if let Some(at) = mounted_at {
            self.mounted.insert(at.to_path_buf(), lv.to_owned());
        }
    }

    /// The volume is replaced by another one of the same name (a new uuid) the next time it is
    /// looked up: what a sweep must notice between its list and its removal.
    pub fn replace_when_found(&mut self, lv: &str) {
        self.replace = Some(lv.to_owned());
    }

    fn seen(&self, name: &str, lv: &Lv) -> Option<Seen> {
        let mounted_at = self
            .mounted
            .iter()
            .find_map(|(at, mounted)| (mounted == name).then(|| at.clone()));
        Some(Seen {
            vg: LvmName::new("vg0").ok()?,
            lv: LvmName::new(name).ok()?,
            uuid: lv.uuid.clone(),
            tagged: lv.tagged,
            mounted_at,
        })
    }
}

impl Inventory for FakeRunner {
    fn list(&mut self) -> Result<Vec<Seen>, RunnerError> {
        self.enter(Step::List)?;
        Ok(self
            .lvs
            .iter()
            .filter_map(|(name, lv)| self.seen(name, lv))
            .collect())
    }

    fn find(&mut self, _vg: &LvmName, lv: &LvmName) -> Result<Option<Seen>, RunnerError> {
        self.enter(Step::Find)?;
        if self.replace.as_deref() == Some(lv.as_str()) {
            self.replace = None;
            let uuid = self.next_uuid()?;
            if let Some(found) = self.lvs.get_mut(lv.as_str()) {
                found.uuid = uuid;
            }
        }
        Ok(self
            .lvs
            .get(lv.as_str())
            .and_then(|found| self.seen(lv.as_str(), found)))
    }
}
