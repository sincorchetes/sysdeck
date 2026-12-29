//! What `main` does, as functions a test can call: where the program is, and the window that runs it.

use std::path::PathBuf;

use sysdeck_terminal::host::SystemSpawner;
use sysdeck_wayland::reexports::wayland_client::Connection;

use crate::app::Client;
use crate::mode::Mode;

/// `name` beside `exe` (the program that is running), or the one that the path finds.
pub fn beside(exe: Option<PathBuf>, name: &str) -> PathBuf {
    exe.map(|path| path.with_file_name(name))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

/// Opens the window the mode asks for, on the display of the environment, and runs it to the end.
pub fn run(mode: Mode) -> Result<(), String> {
    let connection = Connection::connect_to_env()
        .map_err(|error| format!("there is no display to open a window on: {error}"))?;
    let program = beside(std::env::current_exe().ok(), mode.program());
    // The greeter is started with nothing else.
    let spawner = SystemSpawner::command(program, Vec::new());
    Client::new(connection, Box::new(spawner), mode)
        .map_err(|error| error.to_string())?
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_beside_this_one_is_the_one_that_is_started() {
        let folder = std::env::temp_dir().join(format!("softwindow-beside-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("sysdeck-greeter"), b"").unwrap();
        let exe = folder.join("sysdeck-softwindow");
        assert_eq!(
            beside(Some(exe.clone()), "sysdeck-greeter"),
            folder.join("sysdeck-greeter")
        );
        // What is not there is looked for by the path, and so is what has no program that runs.
        assert_eq!(beside(Some(exe), "nothing"), PathBuf::from("nothing"));
        assert_eq!(
            beside(None, "sysdeck-greeter"),
            PathBuf::from("sysdeck-greeter")
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_folder_with_the_name_is_not_a_program() {
        let folder = std::env::temp_dir().join(format!("softwindow-dir-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("sysdeck-greeter")).unwrap();
        let exe = folder.join("sysdeck-softwindow");
        assert_eq!(
            beside(Some(exe), "sysdeck-greeter"),
            PathBuf::from("sysdeck-greeter")
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
