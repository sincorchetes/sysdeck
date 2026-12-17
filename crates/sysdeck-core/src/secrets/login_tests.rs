//! The agent starts the login window of a plugin whose login is not a password.

use std::collections::HashMap;

use sysdeck_testutil::PrivateBus;
use tokio::{sync::mpsc, time::timeout};
use zbus::{OwnedVariant, Proxy, Variant};

use super::{
    PATH,
    tests::{AGENT, INTERACTIVE, Log, WAIT, error_name, manager},
};

/// A folder with a plugin file and a login program that says `cookie`, as the plugin of
/// OpenConnect would, removed when the test ends.
struct Plugin(std::path::PathBuf);

impl Plugin {
    fn new(says: &str) -> Self {
        Self::recording(says, false)
    }

    /// Writes down what it was started with and what it was given, in `seen` and `seen.in`.
    fn recording(says: &str, record: bool) -> Self {
        use std::os::unix::fs::PermissionsExt;
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("sysdeck-login-{}-{count}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("auth-dialog");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\n{}{says}\n",
                if record {
                    format!(
                        "echo \"$@\" > {d}/seen\ncat > {d}/seen.in\n",
                        d = dir.display()
                    )
                } else {
                    "cat > /dev/null\n".to_owned()
                }
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(
            dir.join("openconnect.name"),
            format!(
                "[VPN Connection]\nservice=org.freedesktop.NetworkManager.openconnect\n[GNOME]\nauth-dialog={}\n",
                program.display()
            ),
        )
        .unwrap();
        Self(dir)
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An agent that knows where the plugins are, called as NetworkManager calls it for a VPN of
/// the service `service`; the answer, and whether a question was put to the user.
async fn vpn_call(
    plugin: &Plugin,
    service: &str,
) -> (
    zbus::Result<HashMap<String, HashMap<String, OwnedVariant>>>,
    bool,
) {
    let none = HashMap::new();
    vpn_call_with(plugin, service, "97e31376-ef8d-4052", &none, &none).await
}

/// The same, with the uuid of the connection and what the connection holds.
async fn vpn_call_with(
    plugin: &Plugin,
    service: &str,
    uuid: &str,
    data: &HashMap<String, String>,
    secrets: &HashMap<String, String>,
) -> (
    zbus::Result<HashMap<String, HashMap<String, OwnedVariant>>>,
    bool,
) {
    use std::os::unix::fs::MetadataExt;
    let bus = PrivateBus::start();
    let _manager = manager(&bus, &Log::default(), true).await;
    let agent = bus.connect().await;
    let (tx, mut questions) = mpsc::channel(4);
    let owner = std::fs::metadata(&plugin.0).unwrap().uid();
    agent
        .object_server()
        .at(
            PATH,
            super::agent::Agent::new(tx).with_plugins(vec![plugin.0.clone()], owner),
        )
        .await
        .unwrap();
    let text = |value: &str| Variant::from(value.to_owned()).try_to_owned().unwrap();
    let connection = HashMap::from([
        (
            "connection".to_owned(),
            HashMap::from([
                ("id".to_owned(), text("work")),
                ("uuid".to_owned(), text(uuid)),
            ]),
        ),
        (
            "vpn".to_owned(),
            HashMap::from([
                ("service-type".to_owned(), text(service)),
                (
                    "data".to_owned(),
                    Variant::from(data.clone()).try_to_owned().unwrap(),
                ),
                (
                    "secrets".to_owned(),
                    Variant::from(secrets.clone()).try_to_owned().unwrap(),
                ),
            ]),
        ),
    ]);
    let caller = bus.connect().await;
    let name = agent.unique_name().unwrap().to_string();
    let proxy = Proxy::new(&caller, name, PATH, AGENT).await.unwrap();
    let path = zbus::ObjectPath::try_from("/org/freedesktop/NetworkManager/Settings/1").unwrap();
    let hints: Vec<String> = Vec::new();
    let args = (connection, path, "vpn", hints, INTERACTIVE);
    let call = proxy.call("GetSecrets", &args);
    // A VPN that asks for a password is asked in the program; give it a way out to end the call.
    timeout(WAIT, async {
        tokio::select! {
            result = call => (result, false),
            question = questions.recv() => {
                question.unwrap().refuse();
                (Err(zbus::Error::Failure("asked".into())), true)
            }
        }
    })
    .await
    .expect("an answer")
}

#[tokio::test]
async fn a_vpn_of_a_plugin_with_a_login_window_gets_the_window_and_what_it_says() {
    let plugin = Plugin::new("printf 'cookie\\nabc\\ngateway\\ng\\n\\n\\n'");
    let (answer, asked) = vpn_call(&plugin, "org.freedesktop.NetworkManager.openconnect").await;
    assert!(!asked, "nobody is asked for a password");
    let secrets: HashMap<String, String> = answer.unwrap()["vpn"]["secrets"]
        .try_clone()
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(secrets["cookie"], "abc");
    assert_eq!(secrets["gateway"], "g");
}

#[tokio::test]
async fn a_user_who_does_not_log_in_cancels_the_request() {
    let plugin = Plugin::new("echo 'no display' >&2; exit 1");
    let (answer, asked) = vpn_call(&plugin, "org.freedesktop.NetworkManager.openconnect").await;
    assert!(!asked);
    let error = answer.unwrap_err();
    assert!(
        error_name(&error).ends_with("Error.UserCanceled"),
        "{error:?}"
    );
    // NetworkManager writes the reason down, so that nobody has to guess.
    assert!(format!("{error:?}").contains("no display"), "{error:?}");
}

#[tokio::test]
async fn the_other_vpns_are_asked_for_their_password_as_before() {
    let plugin = Plugin::new("printf 'cookie\\nabc\\n\\n\\n'");
    let (_, asked) = vpn_call(&plugin, "org.freedesktop.NetworkManager.openvpn").await;
    assert!(asked);
}

#[tokio::test]
async fn the_window_is_given_the_connection_its_data_and_what_it_holds() {
    let plugin = Plugin::recording("printf 'cookie\\nabc\\n\\n\\n'", true);
    let data = HashMap::from([("gateway".to_owned(), "vpn.example".to_owned())]);
    let secrets = HashMap::from([("cookie".to_owned(), "old".to_owned())]);
    let (answer, _) = vpn_call_with(
        &plugin,
        "org.freedesktop.NetworkManager.openconnect",
        "zz;97E3-1",
        &data,
        &secrets,
    )
    .await;
    answer.unwrap();
    let seen = std::fs::read_to_string(plugin.0.join("seen")).unwrap();
    assert_eq!(
        seen,
        "-u E3-1 -n work -s org.freedesktop.NetworkManager.openconnect -i\n"
            .replace("E3-1", "97E3-1")
    );
    let input = std::fs::read_to_string(plugin.0.join("seen.in")).unwrap();
    assert_eq!(
        input,
        "DATA_KEY=gateway\nDATA_VAL=vpn.example\nSECRET_KEY=cookie\nSECRET_VAL=old\nDONE\n\n"
    );
}
