use super::*;

#[test]
fn what_the_fake_is_told_is_what_it_says() {
    let host = FakeHost::new()
        .file("/f", Dev::new(1, 2))
        .block("/b", Dev::new(3, 4))
        .other("/o")
        .mounts("table")
        .made_of(Dev::new(3, 4), &[Dev::new(5, 6)])
        .unreadable(Dev::new(7, 8));
    let file = host.identify("/f").unwrap();
    assert_eq!((file.kind, file.dev), (Kind::Regular, Dev::new(1, 2)));
    let block = host.identify("/b").unwrap();
    assert_eq!((block.kind, block.rdev), (Kind::Block, Dev::new(3, 4)));
    assert_eq!(host.identify("/o").unwrap().kind, Kind::Other);
    assert_eq!(host.identify("/nothing"), Err(HostError));
    assert_eq!(host.mountinfo().unwrap(), "table");
    assert_eq!(FakeHost::new().mountinfo(), Err(HostError));
    assert_eq!(host.slaves(Dev::new(3, 4)).unwrap(), [Dev::new(5, 6)]);
    assert_eq!(host.slaves(Dev::new(9, 9)).unwrap(), []);
    assert_eq!(host.slaves(Dev::new(7, 8)), Err(HostError));
}
