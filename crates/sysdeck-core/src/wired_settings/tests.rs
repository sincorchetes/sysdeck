use super::*;
use crate::netconf::ClientError;

fn settings() -> WiredSettings {
    WiredSettings {
        autoconnect: true,
        priority: 0,
        metered: Metered::Unknown,
        mac: MacMode::Default,
        mtu: 0,
        negotiation: Negotiation::Default,
        wake_on_lan: WakeOnLan::Default,
    }
}

fn check(change: fn(&mut WiredSettings)) -> Result<(), Invalid> {
    let mut s = settings();
    change(&mut s);
    validate(&s)
}

#[test]
fn good_settings_pass_and_each_fault_is_told_apart() {
    assert_eq!(validate(&settings()), Ok(()));
    assert_eq!(check(|s| s.priority = 1000), Err(Invalid::Priority));
    assert_eq!(check(|s| s.mtu = 9000), Ok(()));
    assert_eq!(check(|s| s.mtu = 67), Err(Invalid::Mtu));
    assert_eq!(check(|s| s.mtu = 70_000), Err(Invalid::Mtu));
    assert_eq!(
        check(|s| s.mac = MacMode::Fixed("nope".into())),
        Err(Invalid::Mac)
    );
}

#[test]
fn only_the_speeds_of_the_list_can_be_forced() {
    for speed in SPEEDS {
        assert_eq!(
            check(|s| s.negotiation = Negotiation::Fixed {
                speed: 1000,
                full_duplex: true
            }),
            Ok(())
        );
        let mut s = settings();
        s.negotiation = Negotiation::Fixed {
            speed,
            full_duplex: false,
        };
        assert_eq!(validate(&s), Ok(()));
    }
    let odd = check(|s| {
        s.negotiation = Negotiation::Fixed {
            speed: 777,
            full_duplex: true,
        }
    });
    assert_eq!(odd, Err(Invalid::Speed));
}

#[test]
fn a_refused_edit_of_the_client_is_the_wrong_kind_and_a_bus_reason_is_kept() {
    let edit = ClientError::Edit(crate::netconf::EditError::Invalid(
        crate::netconf::ConfigError::NoAddress,
    ));
    assert_eq!(SettingsError::from(edit), SettingsError::WrongKind);
    let bus = ClientError::Bus("denied".into());
    assert_eq!(
        SettingsError::from(bus),
        SettingsError::Bus("denied".into())
    );
}
