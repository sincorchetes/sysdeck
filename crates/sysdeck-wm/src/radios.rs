//! The keys of the radios: Wi-Fi, Bluetooth and the airplane mode. They are done by
//! `sysdeck --radio WORD`, which asks NetworkManager and BlueZ and shows what is left. As the
//! keys typed with Fn, and unlike those that start a program, they work behind the lock:
//! they open nothing, and a laptop in a bag is where the radio has to be turned off. A binding of
//! `wm.conf` wins over them, and `unbind` turns them off.

use sysdeck_compositor::input::keyboard::Keysym;

/// The word `sysdeck --radio` takes for the key, if it is one of the radios.
pub fn word_of(key: Keysym) -> Option<&'static str> {
    match key {
        Keysym::XF86_WLAN => Some("wifi"),
        Keysym::XF86_Bluetooth => Some("bluetooth"),
        Keysym::XF86_RFKill => Some("airplane"),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
