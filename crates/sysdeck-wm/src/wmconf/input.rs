//! What `wm.conf` says of the keyboard and the pointers:
//!
//! ```text
//! keyboard layout us,es
//! keyboard variant ,
//! keyboard options grp:alt_shift_toggle
//! keyboard repeat 30 400
//! touchpad natural-scroll on
//! touchpad accel-speed 0.3
//! mouse accel-profile flat
//! ```
//!
//! A setting that is not said is left as the machine has it. Everything is checked here, so
//! what reaches libinput and xkb is a value of a closed list or a number in its range.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accel {
    Flat,
    Adaptive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// Buttons at the bottom of the pad.
    Areas,
    /// The number of fingers says which button.
    Fingers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scroll {
    TwoFinger,
    Edge,
    /// With a button held while the pointer moves.
    Button,
    Off,
}

/// The settings of one kind of pointer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pointer {
    pub tap: Option<bool>,
    pub natural_scroll: Option<bool>,
    pub accel: Option<Accel>,
    /// From -1000 to 1000, thousandths: libinput takes -1.0 to 1.0.
    pub speed: Option<i16>,
    pub disable_while_typing: Option<bool>,
    pub click: Option<Click>,
    pub scroll: Option<Scroll>,
    pub middle_emulation: Option<bool>,
    pub left_handed: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keyboard {
    pub layout: Option<String>,
    pub variant: Option<String>,
    pub options: Option<String>,
    /// Keys a second, and milliseconds before the first repeats.
    pub repeat: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Input {
    pub keyboard: Keyboard,
    pub touchpad: Pointer,
    pub mouse: Pointer,
}

/// The longest value of a layout, a variant or the options.
const LONGEST_NAMES: usize = 128;
const REPEATS: std::ops::RangeInclusive<i32> = 1..=100;
const DELAYS: std::ops::RangeInclusive<i32> = 100..=2000;

fn switch(value: &str) -> Result<bool, String> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        other => Err(format!("{other} is not on or off")),
    }
}

/// A list of names of xkb: letters, digits and `_ , : ( ) + -`, and it may be empty.
fn names(value: &str) -> Result<String, String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_,:()+-".contains(c);
    match value.len() <= LONGEST_NAMES && value.chars().all(plain) {
        true => Ok(value.to_owned()),
        false => Err(format!("{value:?} is not a list of names of xkb")),
    }
}

fn number<T: std::str::FromStr + PartialOrd>(
    value: &str,
    range: &std::ops::RangeInclusive<T>,
    what: &str,
) -> Result<T, String> {
    value
        .parse::<T>()
        .ok()
        .filter(|number| range.contains(number))
        .ok_or_else(|| format!("{value} is not a {what} in its range"))
}

fn keyboard(setting: &str, values: &[String], keyboard: &mut Keyboard) -> Result<(), String> {
    match (setting, values) {
        ("layout", [value]) => keyboard.layout = Some(names(value)?),
        ("variant", [value]) => keyboard.variant = Some(names(value)?),
        ("options", [value]) => keyboard.options = Some(names(value)?),
        ("repeat", [rate, delay]) => {
            let rate = number(rate, &REPEATS, "rate")?;
            let delay = number(delay, &DELAYS, "delay")?;
            keyboard.repeat = Some((rate, delay));
        }
        ("layout" | "variant" | "options", _) => return Err(format!("{setting} takes one value")),
        ("repeat", _) => return Err("repeat takes a rate and a delay".to_owned()),
        (other, _) => return Err(format!("{other} is not a setting of the keyboard")),
    }
    Ok(())
}

/// -1.0 to 1.0, with up to three decimals, in thousandths.
fn speed(value: &str) -> Result<i16, String> {
    let wrong = || format!("{value} is not a speed from -1 to 1");
    let parsed: f64 = value.parse().map_err(|_| wrong())?;
    match parsed.is_finite() && (-1.0..=1.0).contains(&parsed) {
        true => Ok(i16::try_from((parsed * 1000.0).round() as i64).map_err(|_| wrong())?),
        false => Err(wrong()),
    }
}

fn pointer(setting: &str, value: &str, pointer: &mut Pointer) -> Result<(), String> {
    match setting {
        "tap" => pointer.tap = Some(switch(value)?),
        "natural-scroll" => pointer.natural_scroll = Some(switch(value)?),
        "disable-while-typing" => pointer.disable_while_typing = Some(switch(value)?),
        "middle-emulation" => pointer.middle_emulation = Some(switch(value)?),
        "left-handed" => pointer.left_handed = Some(switch(value)?),
        "accel-speed" => pointer.speed = Some(speed(value)?),
        "accel-profile" => {
            pointer.accel = Some(match value {
                "flat" => Accel::Flat,
                "adaptive" => Accel::Adaptive,
                other => return Err(format!("{other} is not flat or adaptive")),
            })
        }
        "click-method" => {
            pointer.click = Some(match value {
                "areas" => Click::Areas,
                "fingers" => Click::Fingers,
                other => return Err(format!("{other} is not areas or fingers")),
            })
        }
        "scroll-method" => {
            pointer.scroll = Some(match value {
                "two-finger" => Scroll::TwoFinger,
                "edge" => Scroll::Edge,
                "button" => Scroll::Button,
                "off" => Scroll::Off,
                other => return Err(format!("{other} is not two-finger, edge, button or off")),
            })
        }
        other => return Err(format!("{other} is not a setting of a pointer")),
    }
    Ok(())
}

/// Takes a line that begins with `keyboard`, `touchpad` or `mouse`.
pub fn directive(name: &str, rest: &[String], input: &mut Input) -> Result<(), String> {
    match (name, rest) {
        ("keyboard", [setting, values @ ..]) => keyboard(setting, values, &mut input.keyboard),
        ("touchpad", [setting, value]) => pointer(setting, value, &mut input.touchpad),
        ("mouse", [setting, value]) => pointer(setting, value, &mut input.mouse),
        (name, _) => Err(format!("{name} needs a setting and its value")),
    }
}

#[cfg(test)]
mod tests;
