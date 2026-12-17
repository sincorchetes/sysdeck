//! The prompt objects of the specification, `org.freedesktop.Secret.Prompt`: what `Unlock` gives
//! a client when the keyring is locked. `Prompt` asks the user for the password in the modal
//! window and ends with `Completed`.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use zbus::{
    Connection, ObjectPath, OwnedObjectPath, Variant as Value, interface,
    object_server::{ObjectServer, SignalEmitter},
};

use super::{Context, announce_unlocked, error::Failure, object};
use crate::prompt;

/// Prompts that wait for a client to call them; the oldest goes when there are more.
pub const MOST_WAITING: usize = 16;
const INTERFACE: &str = "org.freedesktop.Secret.Prompt";

static NEXT: AtomicU64 = AtomicU64::new(0);

pub struct Prompt {
    ctx: Arc<Context>,
    path: String,
    objects: Vec<OwnedObjectPath>,
    started: AtomicBool,
    dismissed: Arc<AtomicBool>,
}

/// Makes the prompt that opens the keyring, and gives its path.
pub async fn ask_to_unlock(
    ctx: &Arc<Context>,
    server: &ObjectServer,
    objects: Vec<OwnedObjectPath>,
) -> Result<OwnedObjectPath, Failure> {
    let path = format!(
        "/org/freedesktop/secrets/prompt/p{}",
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let prompt = Prompt {
        ctx: ctx.clone(),
        path: path.clone(),
        objects,
        started: AtomicBool::new(false),
        dismissed: Arc::default(),
    };
    server
        .at(path.as_str(), prompt)
        .await
        .map_err(|_| Failure::Failed("the prompt could not be made".into()))?;
    let oldest = ctx.wait_for_prompt(&path);
    if let Some(oldest) = oldest {
        let _ = server.remove::<Prompt, _>(oldest.as_str()).await;
    }
    Ok(object(&path))
}

impl Context {
    /// Notes a prompt that waits for its client; the oldest one, if there are too many.
    fn wait_for_prompt(&self, path: &str) -> Option<String> {
        let mut waiting = self.prompts.lock().unwrap_or_else(|p| p.into_inner());
        waiting.push_back(path.to_owned());
        if waiting.len() > MOST_WAITING {
            return waiting.pop_front();
        }
        None
    }

    fn done_with_prompt(&self, path: &str) {
        self.prompts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|waiting| waiting != path);
    }
}

/// Opens the keyring by asking, tells how it ended, and removes the prompt.
async fn run(
    ctx: Arc<Context>,
    path: String,
    objects: Vec<OwnedObjectPath>,
    dismissed: Arc<AtomicBool>,
    connection: Connection,
) {
    let opened = prompt::unlock(&ctx.shared, ctx.prompter.as_ref()).await;
    if matches!(opened, Ok(true)) {
        announce_unlocked(&connection, &ctx.shared).await;
    }
    let dismissed = opened.is_err() || dismissed.load(Ordering::SeqCst);
    let result: Vec<ObjectPath<'_>> = if dismissed {
        Vec::new()
    } else {
        objects.iter().map(|path| path.as_ref().clone()).collect()
    };
    let _ = connection
        .emit_signal(
            None::<&str>,
            path.as_str(),
            INTERFACE,
            "Completed",
            &(dismissed, Value::new(result)),
        )
        .await;
    let _ = connection
        .object_server()
        .remove::<Prompt, _>(path.as_str())
        .await;
    ctx.done_with_prompt(&path);
}

#[interface(name = "org.freedesktop.Secret.Prompt")]
impl Prompt {
    /// Starts asking. It returns at once; the end is the signal `Completed`.
    async fn prompt(&self, _window_id: &str, #[zbus(connection)] connection: &Connection) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }
        let task = run(
            self.ctx.clone(),
            self.path.clone(),
            self.objects.clone(),
            self.dismissed.clone(),
            connection.clone(),
        );
        // The bus answers on its own executor, which has no Tokio: the prompt runs on the runtime
        // of the service.
        self.ctx.runtime.spawn(task);
    }

    async fn dismiss(&self) {
        self.dismissed.store(true, Ordering::SeqCst);
    }

    #[zbus(signal)]
    async fn completed(
        emitter: &SignalEmitter<'_>,
        dismissed: bool,
        result: Value<'_>,
    ) -> zbus::Result<()>;
}
