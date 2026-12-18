use super::tests::{QUICK, announce, search_with};
use crate::discovery::fake_avahi::{Answer, Script};

async fn driverless_for(txt: &[&str]) -> bool {
    let mut script = Script::default();
    script
        .browsers
        .insert("_ipp._tcp".into(), announce(&["P"], true));
    script
        .answers
        .insert("P".into(), Answer::new("h.local", "10.0.0.5", 631, txt));
    let (found, _) = search_with(script, QUICK).await;
    found.unwrap()[0].driverless
}

#[tokio::test]
async fn driverless_is_offered_when_the_printer_says_what_it_prints_in_either_way() {
    assert!(driverless_for(&["URF=CP1,W8"]).await, "only URF");
    assert!(driverless_for(&["pdl=application/pdf"]).await, "only pdl");
    assert!(driverless_for(&["URF=CP1", "pdl=image/urf"]).await);
    assert!(!driverless_for(&["rp=ipp/print"]).await, "says nothing");
}
