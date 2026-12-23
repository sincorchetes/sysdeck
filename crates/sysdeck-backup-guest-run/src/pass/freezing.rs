//! The freezing half of a pass: one machine after another, the journal first, and what each answer of
//! libvirt means. The table is in `docs/design/backups.md`.

use sysdeck_backup_guest::{Action, OnAgentFailure, Outcome, Plan, Skipped, Why};
use sysdeck_libvirt::{DomainUuid, GuestFault, HvError, Hypervisor};

use super::{FREEZE_WINDOW_MS, Pass, UNTOUCHED, Verdict};
use crate::clock::Clock;

impl<H: Hypervisor + ?Sized, C: Clock> Pass<'_, H, C> {
    /// Freezes what the plan says, or stops the run if it says to.
    pub(super) fn freeze_all(&mut self, plan: &Plan) {
        if !plan.may_go_on() {
            self.abort = plan
                .aborts()
                .into_iter()
                .map(|(uuid, cause)| (uuid, Why::from(cause)))
                .collect();
            self.close();
            return;
        }
        let mut go_on = true;
        for item in plan.items() {
            let Action::Freeze { partial } = item.action else {
                continue;
            };
            if !go_on {
                self.set(item.uuid, UNTOUCHED);
            } else if self.window_passed() {
                go_on = self.refuse(item.uuid, Why::TimedOut);
            } else {
                go_on = self.freeze_one(item.uuid, partial);
            }
        }
        if !self.abort.is_empty() {
            self.thaw_all();
        } else if !self.frozen.is_empty() {
            self.verdict = Verdict::Ready {
                frozen: self.frozen.len(),
            };
            self.open = true;
            return;
        }
        self.close();
    }

    /// No machine is frozen once the window of the freeze has passed: the rest of it is for the
    /// snapshot and the thaw.
    fn window_passed(&self) -> bool {
        self.started_ms
            .is_some_and(|start| self.clock.now_ms().saturating_sub(start) >= FREEZE_WINDOW_MS)
    }

    /// `false` when the run must stop.
    fn freeze_one(&mut self, uuid: DomainUuid, partial: bool) -> bool {
        // The journal names the machine **before** the call: a failure here means nothing is frozen
        // that the journal does not name, so the pass stops, whatever the policy says.
        let mut listed = self.may_be_frozen();
        listed.push(uuid);
        if self.journal().record(&listed).is_err() {
            self.set(uuid, Outcome::Aborted(Why::Failed));
            self.abort.push((uuid, Why::Failed));
            return false;
        }
        if self.started_ms.is_none() {
            self.started_ms = Some(self.clock.now_ms());
        }
        match self.libvirt.freeze_guest(uuid) {
            Ok(_) => {
                self.frozen.push(uuid);
                self.set(uuid, Outcome::Frozen { partial });
                true
            }
            Err(HvError::Guest(GuestFault::NotRunning)) => {
                self.forget();
                self.set(uuid, Outcome::Skipped(Skipped::NotRunning));
                true
            }
            Err(HvError::NotFound) => self.refuse(uuid, Why::Missing),
            Err(HvError::Guest(GuestFault::AgentUnavailable)) => {
                self.refuse(uuid, Why::AgentUnavailable)
            }
            // Refused before anything was sent: a rule of polkit that is missing.
            Err(HvError::Denied) => self.refuse(uuid, Why::Failed),
            // Anything else may have frozen the guest (the agent answers late): it is thawed now.
            Err(error) => {
                let why = if error == HvError::TimedOut {
                    Why::TimedOut
                } else {
                    Why::Failed
                };
                if self.thaw_with_tries(uuid) {
                    return self.refuse(uuid, why);
                }
                self.stuck.push(uuid);
                self.set(uuid, Outcome::ThawFailed);
                self.stop_if_it_says_so(uuid, why)
            }
        }
    }

    /// The machine is not frozen, and what that means is the policy of the machine: the run goes on
    /// and the record says so, or the run stops. `true` if it goes on.
    fn refuse(&mut self, uuid: DomainUuid, why: Why) -> bool {
        self.forget();
        if self.stop_if_it_says_so(uuid, why) {
            self.set(uuid, Outcome::CrashConsistent(why));
            true
        } else {
            self.set(uuid, Outcome::Aborted(why));
            false
        }
    }

    /// `true` if the run goes on: the policy is to continue.
    fn stop_if_it_says_so(&mut self, uuid: DomainUuid, why: Why) -> bool {
        let goes_on = self.policy(uuid) == OnAgentFailure::Continue;
        if !goes_on {
            self.abort.push((uuid, why));
        }
        goes_on
    }

    /// The journal as it is now, without the machine that was added to it and is not frozen. If it
    /// cannot be rewritten it names one machine too many, which costs a thaw that is no error.
    fn forget(&mut self) {
        let _ = self.journal().record(&self.may_be_frozen());
    }
}
