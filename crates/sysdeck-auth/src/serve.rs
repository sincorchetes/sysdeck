//! Putting the agent on the bus and telling polkit about it, in one step.

use tokio::{runtime::Handle, sync::mpsc};
use zbus::Connection;

use crate::{
    agent::{AGENT_PATH, Agent, Ask},
    connect::SystemHelper,
    register::{RegisterError, register, register_session},
};

/// Serves the agent on `conn` and registers it with polkit. Returns the channel on
/// which it asks the screen for what it needs; keep `conn` open for as long as the
/// agent should live. Call it from the Tokio runtime the work should run on.
pub async fn serve(
    conn: &Connection,
    helper: SystemHelper,
    locale: &str,
) -> Result<mpsc::Receiver<Ask>, RegisterError> {
    let (agent, asks) = Agent::new(helper, Handle::current());
    conn.object_server()
        .at(AGENT_PATH, agent)
        .await
        .map_err(|error| RegisterError::Failed(error.to_string()))?;
    register(conn, locale).await?;
    Ok(asks)
}

/// As [`serve`], for every program of a session of logind: the agent of a desktop.
pub async fn serve_session(
    conn: &Connection,
    helper: SystemHelper,
    locale: &str,
    session: &str,
) -> Result<mpsc::Receiver<Ask>, RegisterError> {
    let (agent, asks) = Agent::new(helper, Handle::current());
    conn.object_server()
        .at(AGENT_PATH, agent)
        .await
        .map_err(|error| RegisterError::Failed(error.to_string()))?;
    register_session(conn, locale, session).await?;
    Ok(asks)
}

/// The locale as polkit wants it (`es_ES.UTF-8`) from a system tag (`es-ES`,
/// `es_ES.UTF-8`, `C`...), so its messages come translated; `en_US.UTF-8` when there
/// is nothing usable.
pub fn polkit_locale(tag: Option<&str>) -> String {
    const FALLBACK: &str = "en_US.UTF-8";
    let Some(tag) = tag else {
        return FALLBACK.into();
    };
    let name = tag.split(['.', '@']).next().unwrap_or_default();
    let name = name.replace('-', "_");
    let mut parts = name.split('_');
    match (parts.next(), parts.next()) {
        (Some(lang), Some(region)) if is_language(lang) && !region.is_empty() => {
            format!("{lang}_{region}.UTF-8")
        }
        _ => FALLBACK.into(),
    }
}

fn is_language(text: &str) -> bool {
    (2..=3).contains(&text.len()) && text.chars().all(|c| c.is_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_tag_becomes_a_polkit_locale() {
        assert_eq!(polkit_locale(Some("es-ES")), "es_ES.UTF-8");
        assert_eq!(polkit_locale(Some("es_ES.UTF-8")), "es_ES.UTF-8");
        assert_eq!(polkit_locale(Some("en_GB@euro")), "en_GB.UTF-8");
        assert_eq!(polkit_locale(Some("ast_ES")), "ast_ES.UTF-8");
    }

    #[test]
    fn a_tag_without_a_region_or_a_language_falls_back() {
        for tag in [
            None,
            Some(""),
            Some("C"),
            Some("POSIX"),
            Some("es"),
            Some("_ES"),
        ] {
            assert_eq!(polkit_locale(tag), "en_US.UTF-8", "{tag:?}");
        }
    }

    #[test]
    fn only_lowercase_two_or_three_letter_languages_are_accepted() {
        assert!(is_language("es") && is_language("ast"));
        assert!(
            !is_language("e") && !is_language("espa") && !is_language("ES") && !is_language("e1")
        );
    }
}
