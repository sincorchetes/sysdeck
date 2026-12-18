use sysdeck_testutil::PrivateBus;
use tokio::task::spawn_blocking;

use super::{fake::*, *};
use crate::connection::Kind;

fn hp() -> PrinterName {
    PrinterName::new("hp").unwrap()
}

/// What the panel does: the call blocks on a thread where blocking is allowed.
async fn run(
    answer: Option<Answer>,
    ask: impl FnOnce(Helper) -> Result<(), AdminError> + Send + 'static,
) -> (Result<(), AdminError>, Vec<String>) {
    let bus = PrivateBus::start();
    let served = match answer {
        Some(answer) => Some(serve(&bus, answer).await),
        None => None,
    };
    let helper = Helper::on(bus.connect().await);
    let result = spawn_blocking(move || ask(helper)).await.unwrap();
    let calls = served.map_or_else(Vec::new, |(_, calls)| calls.lock().unwrap().clone());
    (result, calls)
}

#[tokio::test(flavor = "multi_thread")]
async fn each_write_is_one_call_with_the_arguments_it_was_given() {
    let (result, calls) = run(Some(Answer::Done), |helper| {
        helper.remove(&hp())?;
        helper.set_default(&hp())?;
        helper.set_enabled(&hp(), false)?;
        helper.set_enabled(&hp(), true)?;
        helper.set_accepting(&hp(), false)
    })
    .await;
    assert_eq!(result, Ok(()));
    assert_eq!(
        calls,
        [
            "PrinterDelete hp",
            "PrinterSetDefault hp",
            "PrinterSetEnabled hp false",
            "PrinterSetEnabled hp true",
            "PrinterSetAcceptJobs hp false \"\"",
        ]
    );
}

fn office() -> NewPrinter {
    NewPrinter {
        name: PrinterName::new("office").unwrap(),
        uri: DeviceUri::build(Kind::Ipps, "office.lan", "", "").unwrap(),
        driver: Driver::Driverless,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_printer_is_added_with_the_uri_and_the_ppd_it_was_given() {
    let by_name = NewPrinter {
        driver: Driver::Installed(PpdName::new("lsb/acme.ppd").unwrap()),
        ..office()
    };
    let (result, calls) = run(Some(Answer::Done), move |helper| {
        helper.add(&office())?;
        helper.add(&by_name)
    })
    .await;
    assert_eq!(result, Ok(()));
    assert_eq!(
        calls,
        [
            "PrinterAdd office ipps://office.lan:631/ipp/print everywhere \"\" \"\"",
            "PrinterAdd office ipps://office.lan:631/ipp/print lsb/acme.ppd \"\" \"\"",
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_of_error_is_a_failure_and_is_not_shown() {
    let (result, calls) = run(Some(Answer::Text("client-error-not-possible")), |helper| {
        helper.set_default(&hp())
    })
    .await;
    assert_eq!(result, Err(AdminError::Failed));
    assert_eq!(calls.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_polkit_refusal_is_denied() {
    let (result, _) = run(Some(Answer::NotPrivileged), |helper| helper.remove(&hp())).await;
    assert_eq!(result, Err(AdminError::Denied));
}

#[tokio::test(flavor = "multi_thread")]
async fn another_error_of_the_helper_is_a_failure() {
    let (result, _) = run(Some(Answer::Broken), |helper| helper.remove(&hp())).await;
    assert_eq!(result, Err(AdminError::Failed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_helper_that_is_not_on_the_bus_is_missing() {
    let (result, _) = run(None, |helper| helper.remove(&hp())).await;
    assert_eq!(result, Err(AdminError::HelperMissing));
}

#[test]
fn a_call_made_off_the_runtime_is_a_failure_and_not_a_panic() {
    assert_eq!(Helper::system().remove(&hp()), Err(AdminError::Failed));
}

#[test]
fn errors_are_classified_by_name() {
    let error = |name: &str| {
        let message = zbus::message::Message::method_call("/", "X")
            .build(&())
            .unwrap();
        classify(zbus::Error::MethodError(
            name.to_owned().try_into().unwrap(),
            None,
            message,
        ))
    };
    assert_eq!(error(NOT_PRIVILEGED), AdminError::Denied);
    let fdo = |error: fdo::Error| classify(zbus::Error::FDO(Box::new(error)));
    for missing in [
        fdo::Error::ServiceUnknown("x".into()),
        fdo::Error::NameHasNoOwner("x".into()),
        fdo::Error::SpawnServiceNotFound("x".into()),
        fdo::Error::SpawnExecFailed("x".into()),
    ] {
        assert_eq!(fdo(missing), AdminError::HelperMissing);
    }
    assert_eq!(
        fdo(fdo::Error::AccessDenied("x".into())),
        AdminError::Failed
    );
    assert_eq!(
        error("org.opensuse.CupsPkHelper.Mechanism.Other"),
        AdminError::Failed
    );
    assert_eq!(error("org.example.Other"), AdminError::Failed);
    assert_eq!(classify(zbus::Error::InvalidReply), AdminError::Failed);
}
