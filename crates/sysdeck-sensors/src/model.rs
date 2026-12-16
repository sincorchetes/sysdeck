//! What the panel shows. Values are kept in the unit a person reads them in.

/// Most sensors taken, whatever the machine lists, so a driver that makes up hundreds of
/// them cannot fill memory.
pub const MAX_SENSORS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Temperature,
    Fan,
    Voltage,
    Current,
    Power,
    Frequency,
    Load,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Temperature,
        Kind::Fan,
        Kind::Voltage,
        Kind::Current,
        Kind::Power,
        Kind::Frequency,
        Kind::Load,
    ];

    pub fn unit(self) -> &'static str {
        match self {
            Kind::Temperature => "\u{b0}C",
            Kind::Fan => "RPM",
            Kind::Voltage => "V",
            Kind::Current => "A",
            Kind::Power => "W",
            Kind::Frequency => "MHz",
            Kind::Load => "%",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sensor {
    /// Stable between readings: where it is in `/sys`.
    pub id: String,
    /// The chip it belongs to, as the driver names it.
    pub chip: String,
    pub label: String,
    pub kind: Kind,
    pub value: f64,
    /// Where the driver says it is getting hot, and where it is too hot.
    pub high: Option<f64>,
    pub critical: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub sensors: Vec<Sensor>,
    /// The fans the machine lets software control, with what they do now.
    pub fans: Vec<sysdeck_core::fan::Fan>,
    /// The graphics cards whose power limit software may change, with what the chip says.
    pub cards: Vec<sysdeck_core::gpu_power::Card>,
    /// The graphics cards the driver has put to sleep, by their label. They are not read, so
    /// that looking at the panel does not wake them.
    pub sleeping: Vec<String>,
    /// The scheduler of the CPU, when it is not the one of the kernel (sched_ext).
    pub scheduler: Option<String>,
}

/// A text from `/sys`: control characters replaced, and bounded.
pub fn clean(text: &str, most: usize) -> String {
    text.chars()
        .take(most)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
