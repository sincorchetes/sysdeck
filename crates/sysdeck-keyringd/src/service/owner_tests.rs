//! The interface against a program that is not an owner: what it may do, and what it may not.

use std::{collections::HashMap, sync::Arc};

use futures_util::future::BoxFuture;
use zbus::{OwnedFd, Proxy};

use super::tests::{Fixture, PASSWORD, error_name, fd, fixture_with};
use super::*;
use crate::owners::{Denied, Owners};

struct Nobody;

impl Owners for Nobody {
    fn check(&self, _sender: &str) -> BoxFuture<'_, Result<(), Denied>> {
        Box::pin(async { Err(Denied::NotOwner("/home/user/python3".into())) })
    }
}

/// The methods that any program of the user may call: they give no secret.
const OPEN: [&str; 3] = ["Status", "Slots", "Lock"];

/// The methods that only an owner may call.
const CLOSED: [&str; 17] = [
    "Create",
    "Unlock",
    "CreateWithSlot",
    "UnlockWithLogin",
    "SetLoginSlot",
    "RemoveLoginSlot",
    "SetPassword",
    "UnlockWithPrompt",
    "List",
    "Add",
    "Change",
    "AddMany",
    "Delete",
    "GetSecret",
    "GetNotes",
    "Code",
    "Touch",
];

/// A vault with one entry, made behind the service's back, and a client that is no owner.
async fn closed(label: &str) -> (Fixture, String) {
    let fixture = fixture_with(label, Arc::new(Nobody)).await;
    let id = fixture
        .shared
        .with(|state, now| {
            state.create(PASSWORD.as_bytes(), now).unwrap();
            let fields = crate::state::Fields {
                name: "bank".into(),
                attributes: Default::default(),
                secret: zeroize::Zeroizing::new("s3cret".to_owned()),
                notes: Default::default(),
            };
            state.add(sysdeck_vault::Kind::Password, fields, 1, now)
        })
        .unwrap();
    (fixture, id)
}

async fn denied<T>(call: impl Future<Output = zbus::Result<T>>) -> String
where
    T: std::fmt::Debug,
{
    error_name(&call.await.unwrap_err())
}

#[tokio::test(flavor = "multi_thread")]
async fn every_method_is_in_one_list_so_a_new_one_has_to_be_chosen() {
    let fixture = fixture_with("owners-list", Arc::new(Nobody)).await;
    let introspect = Proxy::new(
        fixture.client.connection(),
        NAME,
        PATH,
        "org.freedesktop.DBus.Introspectable",
    )
    .await
    .unwrap();
    let xml: String = introspect.call("Introspect", &()).await.unwrap();
    let ours = xml
        .split("<interface name=\"org.sysdeck.Keyring1\">")
        .nth(1);
    let ours = ours.unwrap().split("</interface>").next().unwrap();
    let mut found: Vec<&str> = ours
        .split("<method name=\"")
        .skip(1)
        .map(|part| part.split('"').next().unwrap())
        .collect();
    found.sort_unstable();
    let mut listed: Vec<&str> = OPEN.iter().chain(CLOSED.iter()).copied().collect();
    listed.sort_unstable();
    assert_eq!(found, listed);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_no_owner_gets_nothing_and_changes_nothing() {
    let (fixture, id) = closed("owners-none").await;
    let c = &fixture.client;
    let none = HashMap::<String, String>::new;
    let mut names = vec![
        denied(c.call::<_, _, ()>("Create", &(fd("x"),))).await,
        denied(c.call::<_, _, ()>("Unlock", &(fd(PASSWORD),))).await,
        denied(c.call::<_, _, ()>("CreateWithSlot", &("own", fd("x")))).await,
        denied(c.call::<_, _, ()>("UnlockWithLogin", &(fd(PASSWORD),))).await,
        denied(c.call::<_, _, ()>("SetLoginSlot", &(fd("x"),))).await,
        denied(c.call::<_, _, ()>("RemoveLoginSlot", &())).await,
        denied(c.call::<_, _, ()>("SetPassword", &(fd("x"),))).await,
        denied(c.call::<_, _, ()>("UnlockWithPrompt", &())).await,
        denied(c.call::<_, _, Vec<(String, String, String, HashMap<String, String>)>>("List", &()))
            .await,
        denied(c.call::<_, _, String>("Add", &("password", "n", none(), fd("x"), fd("")))).await,
        denied(c.call::<_, _, ()>("Change", &(&id, "n", none(), fd("x"), fd("")))).await,
        denied(c.call::<_, _, (u32, u32)>("AddMany", &(fd(""),))).await,
        denied(c.call::<_, _, ()>("Delete", &(&id,))).await,
        denied(c.call::<_, _, OwnedFd>("GetSecret", &(&id,))).await,
        denied(c.call::<_, _, OwnedFd>("GetNotes", &(&id,))).await,
        denied(c.call::<_, _, (String, u32)>("Code", &(&id,))).await,
        denied(c.call::<_, _, ()>("Touch", &())).await,
    ];
    names.dedup();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(names[0].ends_with(".NotOwner"), "{names:?}");
    // The vault is as it was: open, with its one entry, untouched.
    let (items, password) = fixture
        .shared
        .with(|state, now| (state.list().unwrap(), state.secret(&id, now)));
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "bank");
    assert_eq!(password.unwrap().as_str(), "s3cret");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_methods_that_give_no_secret_are_open_to_any_program() {
    let (fixture, _) = closed("owners-open").await;
    let c = &fixture.client;
    let status: (bool, bool) = c.call("Status", &()).await.unwrap();
    assert_eq!(status, (true, true));
    let slots: Vec<String> = c.call("Slots", &()).await.unwrap();
    assert_eq!(slots, ["own"]);
    c.call::<_, _, ()>("Lock", &()).await.unwrap();
    let status: (bool, bool) = c.call("Status", &()).await.unwrap();
    assert_eq!(status, (true, false));
}
