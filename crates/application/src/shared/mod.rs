//! Cross-context application primitives: the maintenance gate, cancellation, clock and ids.

mod cancel;
mod clock;
mod concurrent;
mod explorer;
mod gate;
pub mod path_locks;
mod retained;

pub use cancel::CancelToken;
pub use clock::{Clock, IdGenerator};
pub use concurrent::{scan_concurrency, try_join_bounded};
pub use explorer::ExplorerTarget;
pub use gate::{GateError, MaintenanceGate, MaintenanceLease, WithNodeLock};
pub use retained::Retained;
