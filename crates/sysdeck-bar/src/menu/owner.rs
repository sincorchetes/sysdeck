//! Whose menu is open, and so who is told of a choice.

use sysdeck_core::bar_indicators::Indicator;
use sysdeck_tray::Address;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    /// An app of the tray, which draws nothing and says what is in it.
    Tray { address: Address, path: String },
    /// An indicator of the bar, which makes its own.
    Indicator(Indicator),
}
