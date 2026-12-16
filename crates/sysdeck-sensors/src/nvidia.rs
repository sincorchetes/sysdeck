//! NVIDIA's proprietary driver, read through NVML.
//!
//! The driver keeps nothing in `/sys` that says how hot or busy a card is, and NVML is a C
//! library, not a D-Bus service, so this is **a documented exception of its own**: it is
//! only tried when the driver's kernel module is loaded, the library is found at run time
//! (never linked), what it says is read-only, and where it is not there nothing is shown.
//! The library's `unsafe` is its crate's own, behind the `Nvidia` trait, so the exception can
//! be left out of the build (the `nvidia` feature) or replaced.

use std::{path::Path, sync::Arc};

use crate::model::{Kind, Sensor, clean};

/// What NVML says of one card. A reading it cannot give is `None`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Card {
    /// Where it is on the bus: `0000:01:00.0`, the same as in `/sys`.
    pub pci: String,
    pub name: String,
    pub temperature: Option<f64>,
    pub fan_percent: Option<f64>,
    pub power_watts: Option<f64>,
    pub graphics_mhz: Option<f64>,
    pub memory_mhz: Option<f64>,
    pub busy_percent: Option<f64>,
    pub vram_percent: Option<f64>,
}

pub trait Nvidia: Send + Sync + 'static {
    /// The cards, read now. At most 16. The ones in `asleep` (by PCI address) are left
    /// alone: asking a card that the driver has put to sleep wakes it.
    fn read(&self, asleep: &[String]) -> Vec<Card>;
}

/// The reader of this machine, if the NVIDIA module is loaded and NVML answers.
pub fn open(sys: &Path) -> Option<Arc<dyn Nvidia>> {
    if !sys.join("module/nvidia").exists() {
        return None;
    }
    real::open()
}

/// NVML says the bus id as `00000000:01:00.0`; `/sys` writes it `0000:01:00.0`.
pub fn pci_address(bus_id: &str) -> Option<String> {
    let (domain, rest) = bus_id.split_once(':')?;
    let domain = domain.get(domain.len().saturating_sub(4)..)?;
    let text = format!("{domain}:{rest}").to_ascii_lowercase();
    let ok = text.len() == 12
        && text
            .chars()
            .all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '.'));
    ok.then_some(text)
}

/// The sensors of the cards, grouped by card under its place on the bus.
pub fn sensors(cards: &[Card]) -> Vec<Sensor> {
    let mut found = vec![];
    for card in cards.iter().take(16) {
        let chip = clean(&format!("NVIDIA GPU {} ({})", card.pci, card.name), 48);
        let mut add = |id: &str, label: &str, kind, value: Option<f64>| {
            if let Some(value) = value.filter(|v| v.is_finite() && *v >= 0.0) {
                found.push(Sensor {
                    id: format!("nvml/{}/{id}", card.pci),
                    chip: chip.clone(),
                    label: label.into(),
                    kind,
                    value,
                    high: None,
                    critical: None,
                });
            }
        };
        add("temp", "GPU", Kind::Temperature, card.temperature);
        add("fan", "fan", Kind::Load, card.fan_percent);
        add("power", "power", Kind::Power, card.power_watts);
        add("sclk", "core clock", Kind::Frequency, card.graphics_mhz);
        add("mclk", "memory clock", Kind::Frequency, card.memory_mhz);
        add("busy", "core busy", Kind::Load, card.busy_percent);
        add("vram", "VRAM used", Kind::Load, card.vram_percent);
    }
    found
}

#[cfg(feature = "nvidia")]
mod real {
    use std::sync::Arc;

    use nvml_wrapper::{
        Nvml,
        enum_wrappers::device::{Clock, TemperatureSensor},
    };

    use super::{Card, Nvidia, pci_address};

    struct Library(Nvml);

    /// Where distributions put the driver's library when the loader's own search does not find
    /// it (NixOS keeps it out of the default path). Fixed places only: nothing comes from the
    /// environment, so what is loaded cannot be chosen by whoever sets a variable.
    const LIBRARIES: [&str; 4] = [
        "/run/opengl-driver/lib/libnvidia-ml.so.1",
        "/usr/lib/x86_64-linux-gnu/libnvidia-ml.so.1",
        "/usr/lib64/libnvidia-ml.so.1",
        "/usr/lib/libnvidia-ml.so.1",
    ];

    pub fn open() -> Option<Arc<dyn Nvidia>> {
        let nvml = Nvml::init().ok().or_else(|| {
            LIBRARIES
                .iter()
                .filter(|path| std::path::Path::new(path).exists())
                .find_map(|path| Nvml::builder().lib_path(path.as_ref()).init().ok())
        })?;
        Some(Arc::new(Library(nvml)) as Arc<dyn Nvidia>)
    }

    impl Nvidia for Library {
        fn read(&self, asleep: &[String]) -> Vec<Card> {
            let count = self.0.device_count().unwrap_or(0).min(16);
            (0..count)
                .filter_map(|index| {
                    let device = self.0.device_by_index(index).ok()?;
                    let pci = pci_address(&device.pci_info().ok()?.bus_id)?;
                    if asleep.contains(&pci) {
                        return None;
                    }
                    let memory = device.memory_info().ok();
                    Some(Card {
                        pci,
                        name: device.name().unwrap_or_default(),
                        temperature: device
                            .temperature(TemperatureSensor::Gpu)
                            .ok()
                            .map(f64::from),
                        fan_percent: device.fan_speed(0).ok().map(f64::from),
                        power_watts: device.power_usage().ok().map(|mw| f64::from(mw) / 1000.0),
                        graphics_mhz: device.clock_info(Clock::Graphics).ok().map(f64::from),
                        memory_mhz: device.clock_info(Clock::Memory).ok().map(f64::from),
                        busy_percent: device.utilization_rates().ok().map(|u| f64::from(u.gpu)),
                        vram_percent: memory
                            .filter(|m| m.total > 0)
                            .map(|m| m.used as f64 / m.total as f64 * 100.0),
                    })
                })
                .collect()
        }
    }
}

#[cfg(not(feature = "nvidia"))]
mod real {
    use std::sync::Arc;

    use super::Nvidia;

    pub fn open() -> Option<Arc<dyn Nvidia>> {
        None
    }
}

#[cfg(test)]
mod tests;
