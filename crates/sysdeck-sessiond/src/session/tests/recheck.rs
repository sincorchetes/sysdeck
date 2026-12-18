//! The machine is looked at, and a moment later acted on: the reason may be gone by then.

use super::*;

fn suspend_when_low() -> SessionPower {
    let mut power = SessionPower {
        low_battery: Some("suspend".to_owned()),
        ..SessionPower::default()
    };
    power.battery.lid = Some("nothing".to_owned());
    power
}

#[tokio::test(flavor = "multi_thread")]
async fn a_charger_plugged_in_while_the_notice_is_shown_cancels_the_action() {
    let (mut session, machine, server, _bus) = fake().await;
    with_notifications(&server, &machine).await;
    session.look(&suspend_when_low()).await.unwrap();
    {
        let mut machine = machine.lock().unwrap();
        machine.percentage = 15.0;
        machine.plug_on_notice = true;
    }

    session.look(&suspend_when_low()).await.unwrap();

    let all = calls(&machine);
    assert!(all.iter().any(|c| c.starts_with("Notify")), "{all:?}");
    assert!(!all.iter().any(|c| c.starts_with("Suspend")), "{all:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_charger_that_stays_unplugged_still_acts() {
    let (mut session, machine, server, _bus) = fake().await;
    with_notifications(&server, &machine).await;
    session.look(&suspend_when_low()).await.unwrap();
    machine.lock().unwrap().percentage = 15.0;

    session.look(&suspend_when_low()).await.unwrap();

    assert!(calls(&machine).iter().any(|c| c.starts_with("Suspend")));
}
