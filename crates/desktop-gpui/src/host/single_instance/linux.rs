//! A D-Bus name that later launches call `ExecuteCallback` on.

use zbus::{Error, blocking::Connection, blocking::connection::Builder};

use super::Acquired;

const NAME: &str = "dev.vjump.comfyui-desktop.SingleInstance";
const PATH: &str = "/dev/vjump/comfyui_desktop/SingleInstance";
const INTERFACE: &str = "org.SingleInstance.DBus";

struct Listener {
    activate: Box<dyn Fn() + Send + Sync>,
}

#[zbus::interface(name = "org.SingleInstance.DBus")]
impl Listener {
    fn execute_callback(&mut self, _argv: Vec<String>, _cwd: String) {
        (self.activate)();
    }
}

/// The connection that owns the name; `None` without a session bus.
pub struct Instance {
    connection: Option<Connection>,
}

impl Drop for Instance {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            let _ = connection.release_name(NAME);
        }
    }
}

fn serve(listener: Listener) -> zbus::Result<Connection> {
    Builder::session()?
        .name(NAME)?
        .replace_existing_names(false)
        .allow_name_replacements(false)
        .serve_at(PATH, listener)?
        .build()
}

fn notify() -> zbus::Result<()> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let args: Vec<String> = std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    Connection::session()?.call_method(
        Some(NAME),
        PATH,
        Some(INTERFACE),
        "ExecuteCallback",
        &(args, cwd.to_string_lossy().into_owned()),
    )?;
    Ok(())
}

/// Becomes the single instance, or tells the running one to show itself.
pub fn acquire(activate: impl Fn() + Send + Sync + 'static) -> Acquired {
    let listener = Listener {
        activate: Box::new(activate),
    };
    match serve(listener) {
        Ok(connection) => Acquired::Primary(Instance {
            connection: Some(connection),
        }),
        Err(Error::NameTaken) => match notify() {
            Ok(()) => Acquired::Secondary,
            Err(_) => Acquired::Unresponsive,
        },
        // Without a session bus there is nothing to share; the plugin also starts.
        Err(_) => Acquired::Primary(Instance { connection: None }),
    }
}
