use std::sync::Mutex;

use crate::state::AppState;

enum Phase {
    Initializing,
    Ready,
    Exiting,
}

/// Orders publishing the composed state against an exit that begins while it is composed.
pub struct StartupGate {
    phase: Mutex<Phase>,
}

impl Default for StartupGate {
    fn default() -> Self {
        Self {
            phase: Mutex::new(Phase::Initializing),
        }
    }
}

impl StartupGate {
    #[allow(clippy::result_large_err)]
    pub fn publish(&self, state: AppState, publish: impl FnOnce(AppState)) -> Result<(), AppState> {
        let mut phase = self.phase.lock().unwrap_or_else(|error| error.into_inner());
        if !matches!(*phase, Phase::Initializing) {
            return Err(state);
        }
        publish(state);
        *phase = Phase::Ready;
        Ok(())
    }

    pub fn begin_exit(&self) -> bool {
        let mut phase = self.phase.lock().unwrap_or_else(|error| error.into_inner());
        match *phase {
            Phase::Initializing | Phase::Exiting => {
                *phase = Phase::Exiting;
                true
            }
            Phase::Ready => false,
        }
    }

    pub fn is_ready(&self) -> bool {
        matches!(
            *self.phase.lock().unwrap_or_else(|error| error.into_inner()),
            Phase::Ready
        )
    }

    pub fn is_exiting(&self) -> bool {
        matches!(
            *self.phase.lock().unwrap_or_else(|error| error.into_inner()),
            Phase::Exiting
        )
    }
}
