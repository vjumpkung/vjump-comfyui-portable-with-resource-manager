//! The callbacks the shell hands to pages, so that features never reach into each other.

use std::rc::Rc;

use gpui_kit::{App, Task, Window};
use presentation::ipc::error::IpcError;

/// A UI action, such as opening another page.
pub type Callback = Rc<dyn Fn(&mut Window, &mut App)>;

/// A UI action with one argument.
pub type Callback1<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// A backend action another feature owns; the task resolves when it finished.
pub type Action<T> = Rc<dyn Fn(&mut App) -> Task<Result<T, IpcError>>>;
