use super::*;

#[test]
fn a_device_number_is_two_plain_numbers_and_nothing_else() {
    assert_eq!(Dev::parse("8:1"), Some(Dev::new(8, 1)));
    assert_eq!(Dev::parse("253:0"), Some(Dev::new(253, 0)));
    assert_eq!(
        Dev::parse("4294967295:4294967295"),
        Some(Dev::new(u32::MAX, u32::MAX))
    );
    assert_eq!(Dev::parse("0000000008:1"), Some(Dev::new(8, 1)));
    for bad in [
        "",
        ":",
        "8",
        "8:",
        ":1",
        "a:1",
        "8:b",
        "+8:1",
        "-8:1",
        "8:-1",
        "8 :1",
        "8: 1",
        "8:1:2",
        "8:1 ",
        "٣:1",
        "4294967296:1",
        "99999999999:1",
        "8:99999999999",
    ] {
        assert_eq!(Dev::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn a_device_is_written_the_way_the_kernel_writes_it() {
    assert_eq!(Dev::new(253, 3).to_string(), "253:3");
    let dev = Dev::new(8, 17);
    assert_eq!(Dev::parse(&dev.to_string()), Some(dev));
}
