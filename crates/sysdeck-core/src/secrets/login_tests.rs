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
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("sysdeck-login-{}-{count}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("auth-dialog");
        let reads = if record {
            let d = dir.display();
            format!("echo \"$@\" > {d}/seen\ncat > {d}/seen.in\n")
        } else {
            "cat > /dev/null\n".to_owned()
        };
        sysdeck_testutil::write_executable(&program, &format!("#!/bin/sh\n{reads}{says}\n"));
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
    let mut served = Served::new(plugin).await;
    let call = served.call(service, uuid, data, secrets);
    let questions = &mut served.questions;
    // A VPN that asks for a password is asked in the program; give it a way out to end the call.
    timeout(WAIT, async {
        tokio::select! {
            result = call => (result.unwrap(), false),
            question = questions.recv() => {
                question.unwrap().refuse();
                (Err(zbus::Error::Failure("asked".into())), true)
            }
        }
    })
    .await
    .expect("an answer")
}

/// An agent that knows where the plugins are, on a bus where NetworkManager is.
struct Served {
    _bus: PrivateBus,
    /// The connection that holds the name of NetworkManager, which calls the agent.
    manager: zbus::Connection,
    agent: zbus::Connection,
    questions: mpsc::Receiver<super::Question>,
}

impl Served {
    async fn new(plugin: &Plugin) -> Self {
        use std::os::unix::fs::MetadataExt;
        let bus = PrivateBus::start();
        let manager = manager(&bus, &Log::default(), true).await;
        let agent = bus.connect().await;
        let (tx, questions) = mpsc::channel(4);
        let owner = std::fs::metadata(&plugin.0).unwrap().uid();
        agent
            .object_server()
            .at(
                PATH,
                super::agent::Agent::new(tx).with_plugins(vec![plugin.0.clone()], owner),
            )
            .await
            .unwrap();
        Self {
            _bus: bus,
            manager,
            agent,
            questions,
        }
    }

    /// The call of NetworkManager for a VPN of the service `service`, running on its own.
    fn call(
        &self,
        service: &str,
        uuid: &str,
        data: &HashMap<String, String>,
        secrets: &HashMap<String, String>,
    ) -> tokio::task::JoinHandle<zbus::Result<HashMap<String, HashMap<String, OwnedVariant>>>> {
        let (caller, name) = (
            self.manager.clone(),
            self.agent.unique_name().unwrap().to_string(),
        );
        let args = request(service, uuid, data, secrets);
        tokio::spawn(async move {
            let proxy = Proxy::new(&caller, name, PATH, AGENT).await?;
            proxy.call("GetSecrets", &args).await
        })
    }
}

type Request = (
    HashMap<String, HashMap<String, OwnedVariant>>,
    zbus::OwnedObjectPath,
    &'static str,
    Vec<String>,
    u32,
);

/// What NetworkManager sends for the VPN of a connection called `work`.
fn request(
    service: &str,
    uuid: &str,
    data: &HashMap<String, String>,
    secrets: &HashMap<String, String>,
) -> Request {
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
    let path =
        zbus::OwnedObjectPath::try_from("/org/freedesktop/NetworkManager/Settings/1").unwrap();
    (connection, path, "vpn", Vec::new(), INTERACTIVE)
}

#[tokio::test]
async fn no_more_than_the_most_login_windows_are_open_at_once() {
    // Each window says it started and waits for the test to let it go.
    let plugin = Plugin::new("");
    let dir = plugin.0.display().to_string();
    sysdeck_testutil::write_executable(
        &plugin.0.join("auth-dialog"),
        &format!(
            "#!/bin/sh\ncat > /dev/null\ntouch {dir}/started.$$\n\
             while [ ! -e {dir}/go ]; do sleep 0.05; done\nprintf 'cookie\\nabc\\n\\n\\n'\n"
        ),
    );
    let served = Served::new(&plugin).await;
    let none = HashMap::new();
    let service = "org.freedesktop.NetworkManager.openconnect";
    let open: Vec<_> = (0..super::agent::MOST_DIALOGS)
        .map(|_| served.call(service, "97e31376", &none, &none))
        .collect();
    let started = || {
        std::fs::read_dir(&plugin.0)
            .unwrap()
            .filter(|entry| {
                let name = entry.as_ref().unwrap().file_name();
                name.to_string_lossy().starts_with("started.")
            })
            .count()
    };
    timeout(WAIT, async {
        while started() < super::agent::MOST_DIALOGS {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the windows started");
    let more = served.call(service, "97e31376", &none, &none);
    let error = timeout(WAIT, more).await.unwrap().unwrap().unwrap_err();
    assert!(error_name(&error).ends_with("Error.NoSecrets"), "{error:?}");
    assert_eq!(started(), super::agent::MOST_DIALOGS, "no other window");
    std::fs::write(plugin.0.join("go"), "").unwrap();
    for call in open {
        timeout(WAIT, call).await.unwrap().unwrap().unwrap();
    }
    // The places were given back: one more window opens.
    let again = served.call(service, "97e31376", &none, &none);
    timeout(WAIT, again).await.unwrap().unwrap().unwrap();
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
