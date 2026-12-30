//! The closing half of a pass: the thaw, the record and the lock.

use sysdeck_backup_guest::{MAX_RECORD_BYTES, Outcome, Record};
use sysdeck_libvirt::{DomainUuid, Hypervisor};

use super::{Pass, RECORD, RECORD_MODE, THAW_PAUSE_MS, THAW_TRIES, UNTOUCHED, Verdict};
use crate::{clock::Clock, sweep::thawed};

impl<H: Hypervisor + ?Sized, C: Clock> Pass<'_, H, C> {
    pub(super) fn close(&mut self) {
        self.open = false;
        if !self.abort.is_empty() {
            self.verdict = Verdict::Abort(self.abort.clone());
            // No copy is made on an abort: what the record said of the machines that were not the
            // reason is still the word of the last copy that was.
            for (_, outcome) in &mut self.outcomes {
                if !matches!(outcome, Outcome::Aborted(_) | Outcome::ThawFailed) {
                    *outcome = UNTOUCHED;
                }
            }
        }
        self.write_record();
        self._lock = None;
        self._guests = None;
    }

    fn write_record(&mut self) {
        let limit = u64::try_from(MAX_RECORD_BYTES).unwrap_or(u64::MAX);
        let before = match self.state.read(RECORD, limit) {
            Ok(Some(text)) => Record::parse(&text).unwrap_or_default(),
            _ => Record::default(),
        };
        let profile: Vec<DomainUuid> = self.wanted.iter().map(|each| each.uuid).collect();
        let merged = before.merge(&self.outcomes, self.clock.unix(), &profile);
        let wrote = self
            .state
            .write_atomic(RECORD, merged.render().as_bytes(), RECORD_MODE);
        self.record_failed = wrote.is_err();
    }

    /// Thaws every machine that is frozen, one at a time. The journal is rewritten after each thaw that works,
    /// and always names the machines that wait for their turn and the ones that could not be thawed
    /// (`stuck`): a machine that waits is never dropped from it.
    pub(super) fn thaw_all(&mut self) {
        while let Some(uuid) = self.frozen.first().copied() {
            self.frozen.remove(0);
            if self.thaw_with_tries(uuid) {
                let _ = self.journal().record(&self.may_be_frozen());
            } else {
                self.stuck.push(uuid);
                self.set(uuid, Outcome::ThawFailed);
            }
        }
    }

    /// Up to [`THAW_TRIES`] times, [`THAW_PAUSE_MS`] apart; `true` when nothing is frozen any more.
    pub(crate) fn thaw_with_tries(&self, uuid: DomainUuid) -> bool {
        for attempt in 0..THAW_TRIES {
            if thawed(self.libvirt, uuid) {
                return true;
            }
            if attempt.saturating_add(1) < THAW_TRIES {
                self.clock.sleep_ms(THAW_PAUSE_MS);
            }
        }
        false
    }
}
