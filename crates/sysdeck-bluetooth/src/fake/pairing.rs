//! The pairing side of the fake BlueZ: the agent manager, and a pairing that asks the
//! agent of whoever started it, the way BlueZ does.

use std::sync::{Arc, Mutex};

use zbus::{Connection, ObjectPath, Proxy, interface, message::Header};

use super::{BluezError, Calls};

/// What the pairing asks the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    /// Does the other screen show this number too?
    Confirm(u32),
    /// The PIN of the device.
    Pin,
    /// The code the device shows.
    Passkey,
    /// A code for the user to type on the device, then the device accepts.
    ShowPasskey(u32),
    /// May this device pair?
    Authorize,
}

/// The agent that was registered: who registered it, where it lives and what it can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registered {
    pub sender: String,
    pub path: String,
    pub capability: String,
}

pub type Agents = Arc<Mutex<Option<Registered>>>;

pub struct FakeAgentManager {
    pub agents: Agents,
    pub calls: Calls,
    /// The reason to give for refusing every agent, when it is to refuse them.
    pub refuses: Option<&'static str>,
}

#[interface(name = "org.bluez.AgentManager1")]
impl FakeAgentManager {
    fn register_agent(
        &mut self,
        agent: ObjectPath<'_>,
        capability: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), BluezError> {
        if let Some(reason) = self.refuses {
            return Err(BluezError::Failed(reason.into()));
        }
        let sender = header.sender().map(ToString::to_string).unwrap_or_default();
        let mut registered = self.agents.lock().unwrap();
        if registered.as_ref().is_some_and(|r| r.sender == sender) {
            return Err(BluezError::AlreadyExists("Already Exists".into()));
        }
        self.calls
            .lock()
            .unwrap()
            .push(format!("RegisterAgent {agent} {capability}"));
        *registered = Some(Registered {
            sender,
            path: agent.to_string(),
            capability,
        });
        Ok(())
    }

    fn unregister_agent(
        &mut self,
        agent: ObjectPath<'_>,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), BluezError> {
        let sender = header.sender().map(ToString::to_string).unwrap_or_default();
        let mut registered = self.agents.lock().unwrap();
        if !registered.as_ref().is_some_and(|r| r.sender == sender) {
            return Err(BluezError::DoesNotExist("Does Not Exist".into()));
        }
        self.calls
            .lock()
            .unwrap()
            .push(format!("UnregisterAgent {agent}"));
        *registered = None;
        Ok(())
    }
}

/// Carries out the pairing of the device at `path` the way `scenario` says, through the
/// agent, and records what the agent answered.
pub async fn ask(
    connection: &Connection,
    agent: &Registered,
    scenario: Scenario,
    path: &str,
    calls: &Calls,
) -> Result<(), BluezError> {
    let record = |line: String| calls.lock().unwrap().push(line);
    let proxy = Proxy::new(
        connection,
        agent.sender.as_str(),
        agent.path.as_str(),
        "org.bluez.Agent1",
    )
    .await
    .map_err(failed)?;
    let device = ObjectPath::try_from(path).map_err(|e| BluezError::Failed(e.to_string()))?;
    match scenario {
        Scenario::Confirm(code) => {
            record(format!("RequestConfirmation {code}"));
            proxy
                .call::<_, _, ()>("RequestConfirmation", &(device, code))
                .await
                .map_err(refused)
        }
        Scenario::Authorize => {
            record("RequestAuthorization".into());
            proxy
                .call::<_, _, ()>("RequestAuthorization", &(device,))
                .await
                .map_err(refused)
        }
        Scenario::Pin => {
            let pin: String = proxy
                .call("RequestPinCode", &(device,))
                .await
                .map_err(refused)?;
            record(format!("Pin {pin}"));
            Ok(())
        }
        Scenario::Passkey => {
            let passkey: u32 = proxy
                .call("RequestPasskey", &(device,))
                .await
                .map_err(refused)?;
            record(format!("Passkey {passkey}"));
            Ok(())
        }
        Scenario::ShowPasskey(code) => {
            record(format!("DisplayPasskey {code}"));
            proxy
                .call::<_, _, ()>("DisplayPasskey", &(device, code, 0_u16))
                .await
                .map_err(failed)
        }
    }
}

fn failed(error: zbus::Error) -> BluezError {
    BluezError::Failed(error.to_string())
}

/// What the agent refusing looks like to the one who asked: BlueZ tells a refusal from a
/// cancellation.
fn refused(error: zbus::Error) -> BluezError {
    match &error {
        zbus::Error::MethodError(name, ..) if name.ends_with(".Rejected") => {
            BluezError::AuthenticationRejected("Authentication Rejected".into())
        }
        zbus::Error::MethodError(name, ..) if name.ends_with(".Canceled") => {
            BluezError::AuthenticationCanceled("Authentication Canceled".into())
        }
        _ => failed(error),
    }
}
