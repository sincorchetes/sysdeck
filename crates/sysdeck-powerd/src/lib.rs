//! sysdeck-powerd: the service that applies a power profile to the CPU and the platform.
//!
//! It is a service of its own, with a user of its own and **no capability at all**: the
//! files a profile sets (the governor, the energy preference, boost, the platform profile)
//! belong to a group that a udev rule gives to that user and to nothing else, so a flaw here
//! can change those few settings and no more. It takes no path and no value from its caller,
//! only the name of a profile; what that writes is decided by `sysdeck_core::power_profile`
//! from what the kernel offers. Every request goes through polkit
//! (`org.sysdeck.power.apply`) and is written to the journal with who asked.

pub mod applier;
pub mod service;
