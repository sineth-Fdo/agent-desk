use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ServiceState {
    Stopped,
    /// Waiting for its dependencies, or started and not ready yet.
    Starting,
    Running,
    Stopping,
    Failed,
    /// A process of an earlier AgentDesk session still runs. Its output is lost, so all that can be
    /// done is to stop it.
    Unknown,
}

impl ServiceState {
    /// Whether the service has, or is about to have, a process.
    pub fn is_active(self) -> bool {
        !matches!(self, Self::Stopped | Self::Failed)
    }

    pub fn can_become(self, next: Self) -> bool {
        use ServiceState::{Failed, Running, Starting, Stopped, Stopping, Unknown};
        matches!(
            (self, next),
            (Stopped | Failed, Starting)
                | (Starting, Running | Stopping | Failed)
                | (Running, Stopping | Failed)
                // Failed: the rest of a service that ended badly had to be stopped first.
                | (Stopping, Stopped | Failed)
                | (Unknown, Stopping | Stopped)
                // Only when AgentDesk starts and finds what an earlier session left.
                | (Stopped, Unknown)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FailureReason {
    SpawnError,
    PortInUse,
    StartupTimeout,
    Exited,
    Signaled,
    DependencyFailed,
}

impl FailureReason {
    /// As stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SpawnError => "spawn_error",
            Self::PortInUse => "port_in_use",
            Self::StartupTimeout => "startup_timeout",
            Self::Exited => "exited",
            Self::Signaled => "signaled",
            Self::DependencyFailed => "dependency_failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Failure {
    pub reason: FailureReason,
    /// Written for the user.
    pub message: String,
}

impl Failure {
    pub fn new(reason: FailureReason, message: impl Into<String>) -> Self {
        Self {
            reason,
            message: message.into(),
        }
    }
}

/// What is known about a service right now. It is never stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ServiceStatus {
    pub service_id: String,
    pub state: ServiceState,
    /// Grows with every change, so that a late message cannot replace a newer one.
    #[ts(type = "number")]
    pub version: u64,
    /// Set only in the `failed` state.
    pub failure: Option<Failure>,
    /// The TCP ports on which the service accepts connections.
    pub ports: Vec<u16>,
    /// The last stop had to kill processes that did not react to the request to end.
    pub forced: bool,
}

impl ServiceStatus {
    pub fn new(service_id: &str, state: ServiceState) -> Self {
        Self {
            service_id: service_id.to_owned(),
            state,
            version: 0,
            failure: None,
            ports: Vec::new(),
            forced: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ServiceState::{self, *};

    #[test]
    fn only_documented_transitions_are_possible() {
        let all = [Stopped, Starting, Running, Stopping, Failed, Unknown];
        let next = |state: ServiceState| -> Vec<_> {
            all.into_iter()
                .filter(|next| state.can_become(*next))
                .collect()
        };
        assert_eq!(next(Stopped), [Starting, Unknown]);
        assert_eq!(next(Starting), [Running, Stopping, Failed]);
        assert_eq!(next(Running), [Stopping, Failed]);
        assert_eq!(next(Stopping), [Stopped, Failed]);
        assert_eq!(next(Failed), [Starting]);
        assert_eq!(next(Unknown), [Stopped, Stopping]);
    }
}
