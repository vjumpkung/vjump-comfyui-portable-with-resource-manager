//! The one async runtime both editions run on. It is created on first use, with stacks large
//! enough for node rescans: debug builds need more than tokio's 2 MiB default.
//!
//! Nothing here may be replaced by a bare `tokio::spawn`: services start on a thread that is not
//! a runtime thread.

use std::{future::Future, sync::OnceLock};

use tokio::{runtime::Handle, task::JoinHandle};

/// The stack of every worker and blocking thread, and of the startup thread.
pub const WORKER_STACK_BYTES: usize = 8 * 1024 * 1024;

/// How the runtime is built.
pub fn builder() -> tokio::runtime::Builder {
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    builder.enable_all().thread_stack_size(WORKER_STACK_BYTES);
    builder
}

/// The handle of the shared runtime.
pub fn handle() -> &'static Handle {
    // Never dropped: only a handle is ever given out.
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            builder()
                .build()
                .expect("the async runtime could not start")
        })
        .handle()
}

pub fn spawn<F>(future: F) -> JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    handle().spawn(future)
}

pub fn spawn_blocking<F, R>(function: F) -> JoinHandle<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    handle().spawn_blocking(function)
}

/// Runs `future` to completion on the calling thread. Must not be called from a runtime thread.
pub fn block_on<F: Future>(future: F) -> F::Output {
    handle().block_on(future)
}
