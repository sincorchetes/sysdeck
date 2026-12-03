//! The power profiles of the machine and what each one means for the kernel.
//!
//! A profile is a few settings of the CPU and the platform (the governor, the energy
//! preference, boost, the platform profile). What a profile writes is decided here, once,
//! from what the kernel offers on this machine, so the service that writes it and the panel
//! that shows what is in use cannot disagree. The service never takes a value from its
//! caller: only a profile by name.

pub mod sysfs;

/// The profiles, from the most power to the least.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// Everything at full speed: for work that must not wait. A laptop needs the mains.
    FullPerformance,
    Performance,
    Balanced,
    PowerSave,
}

impl Profile {
    pub const ALL: [Profile; 4] = [
        Profile::FullPerformance,
        Profile::Performance,
        Profile::Balanced,
        Profile::PowerSave,
    ];

    /// How the profile is named on the bus.
    pub fn key(self) -> &'static str {
        match self {
            Profile::FullPerformance => "full-performance",
            Profile::Performance => "performance",
            Profile::Balanced => "balanced",
            Profile::PowerSave => "power-save",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Machine {
    Desktop,
    Laptop,
}

/// What the machine is powered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Supply {
    pub machine: Machine,
    pub on_battery: bool,
}

/// What a profile sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Setting {
    /// The governor of every processor.
    Governor,
    /// The energy preference of every processor (the EPP of intel_pstate and amd-pstate).
    Preference,
    /// Whether the processors may go above their base speed.
    Boost,
    /// The profile of the platform firmware (fans, power limits).
    Platform,
}

/// One value to write. `Boost` is `on` or `off`; the rest are words the kernel offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    pub setting: Setting,
    pub value: String,
}

/// What the kernel offers on this machine. A setting it does not offer is left alone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Available {
    pub governors: Vec<String>,
    pub preferences: Vec<String>,
    pub platform: Vec<String>,
    pub boost: bool,
}

/// What is set now, for the settings that can be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Current {
    pub governor: Option<String>,
    pub preference: Option<String>,
    pub boost: Option<bool>,
    pub platform: Option<String>,
}

/// Why a profile is not applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A laptop on its battery does not take the full-performance profile.
    NeedsMains,
    /// The kernel offers nothing to change here.
    NothingToSet,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refusal::NeedsMains => "full performance needs a laptop to be on the mains",
            Refusal::NothingToSet => "this machine offers no power setting to change",
        })
    }
}

/// The words a profile wants for each setting, in the order they are preferred.
struct Wanted {
    governor: &'static [&'static str],
    preference: &'static [&'static str],
    boost: bool,
    platform: &'static [&'static str],
}

fn wanted(profile: Profile) -> Wanted {
    match profile {
        Profile::FullPerformance => Wanted {
            governor: &["performance"],
            preference: &["performance"],
            boost: true,
            platform: &["performance"],
        },
        Profile::Performance => Wanted {
            governor: &["schedutil", "ondemand", "powersave"],
            preference: &["balance_performance"],
            boost: true,
            platform: &["performance"],
        },
        Profile::Balanced => Wanted {
            governor: &["schedutil", "ondemand", "powersave"],
            preference: &["default", "balance_performance"],
            boost: true,
            platform: &["balanced"],
        },
        Profile::PowerSave => Wanted {
            governor: &["powersave", "conservative", "schedutil"],
            preference: &["power", "balance_power"],
            boost: false,
            platform: &["low-power", "quiet", "power-saver"],
        },
    }
}

/// The first of `wanted` that the kernel offers.
fn pick(wanted: &[&str], offered: &[String]) -> Option<String> {
    wanted
        .iter()
        .find(|w| offered.iter().any(|o| o == **w))
        .map(|w| (*w).to_owned())
}

/// What to write for `profile` on a machine with this supply and these offers. A laptop on
/// its battery takes no full-performance profile, and gets no boost from the performance one.
pub fn plan(profile: Profile, supply: Supply, offered: &Available) -> Result<Vec<Write>, Refusal> {
    let on_battery = supply.machine == Machine::Laptop && supply.on_battery;
    if on_battery && profile == Profile::FullPerformance {
        return Err(Refusal::NeedsMains);
    }
    let want = wanted(profile);
    let mut writes = vec![];
    let mut add = |setting, value: Option<String>| {
        if let Some(value) = value {
            writes.push(Write { setting, value });
        }
    };
    add(Setting::Governor, pick(want.governor, &offered.governors));
    add(
        Setting::Preference,
        pick(want.preference, &offered.preferences),
    );
    let boost = want.boost && !(on_battery && profile == Profile::Performance);
    add(
        Setting::Boost,
        offered
            .boost
            .then(|| if boost { "on" } else { "off" }.to_owned()),
    );
    add(Setting::Platform, pick(want.platform, &offered.platform));
    if writes.is_empty() {
        return Err(Refusal::NothingToSet);
    }
    Ok(writes)
}

/// The profile that automatic management wants: a laptop is at full performance on the mains and
/// balanced on its battery. A desktop is never unplugged, so it has none.
pub fn auto_profile(supply: Supply) -> Option<Profile> {
    (supply.machine == Machine::Laptop).then_some(if supply.on_battery {
        Profile::Balanced
    } else {
        Profile::FullPerformance
    })
}

/// The profile that is in use, if what is set is exactly what one of them writes on this
/// machine (the most power first). A mix of settings is no profile.
pub fn detect(supply: Supply, offered: &Available, current: &Current) -> Option<Profile> {
    Profile::ALL.into_iter().find(|profile| {
        plan(*profile, supply, offered).is_ok_and(|writes| {
            writes.iter().all(|w| match w.setting {
                Setting::Governor => current.governor.as_deref() == Some(w.value.as_str()),
                Setting::Preference => current.preference.as_deref() == Some(w.value.as_str()),
                Setting::Boost => current.boost == Some(w.value == "on"),
                Setting::Platform => current.platform.as_deref() == Some(w.value.as_str()),
            })
        })
    })
}

#[cfg(test)]
mod tests;
