use super::*;
use crate::discovery::samples::usb;

#[test]
fn the_device_id_is_read_by_key_without_regard_to_case_or_spaces() {
    let mut printer = usb();
    printer.device_id = Some(SafeText::new("MFG:HP; MDL : LaserJet ;cmd:PCL,PJL;", 120));
    assert_eq!(printer.device_id_field("MFG").unwrap().as_str(), "HP");
    assert_eq!(printer.device_id_field("mdl").unwrap().as_str(), "LaserJet");
    assert_eq!(printer.device_id_field("CMD").unwrap().as_str(), "PCL,PJL");
    assert_eq!(printer.device_id_field("CLS"), None);
}

#[test]
fn a_device_id_without_the_key_or_with_an_empty_value_says_nothing() {
    let mut printer = usb();
    printer.device_id = Some(SafeText::new("MFG:;MDL:x;garbage", 120));
    assert_eq!(printer.device_id_field("MFG"), None);
    assert_eq!(printer.device_id_field("garbage"), None);
    printer.device_id = None;
    assert_eq!(printer.device_id_field("MDL"), None);
}

#[test]
fn make_and_model_come_from_the_device_id_first_then_from_the_descriptors() {
    let mut printer = usb();
    printer.device_id = Some(SafeText::new("MFG:Hewlett-Packard;MDL:LJ 1020;", 120));
    let (make, model) = printer.make_and_model();
    assert_eq!(make.unwrap().as_str(), "Hewlett-Packard");
    assert_eq!(model.unwrap().as_str(), "LJ 1020");
    printer.device_id = Some(SafeText::new("MFG:Only;", 120));
    let (make, model) = printer.make_and_model();
    assert_eq!(make.unwrap().as_str(), "Only");
    assert_eq!(
        model.unwrap().as_str(),
        "LaserJet 1020",
        "model from the product"
    );
    printer.device_id = None;
    printer.manufacturer = None;
    let (make, model) = printer.make_and_model();
    assert_eq!(make, None);
    assert_eq!(model.unwrap().as_str(), "LaserJet 1020");
}

#[test]
fn the_service_types_are_the_ones_of_dns_sd_with_ipps_first() {
    assert_eq!(ServiceKind::Ipp.service_type(), "_ipp._tcp");
    assert_eq!(ServiceKind::Ipps.service_type(), "_ipps._tcp");
    assert_eq!(ServiceKind::Lpd.service_type(), "_printer._tcp");
    assert_eq!(ServiceKind::ALL[0], ServiceKind::Ipps);
    assert_eq!(ServiceKind::ALL.len(), 3);
}
