//! What runs have to know about this computer. Found out once, when it is first needed.

use std::time::Duration;

use serde::Serialize;
use tokio::sync::OnceCell;
use ts_rs::TS;

use super::containment::{Containment, ContainmentKind};
use super::environment::Environment;

const SHELL_TIMEOUT: Duration = Duration::from_secs(10);

/// Whether processes run under the intended conditions, for the Settings screen.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RunnerStatus {
    pub containment: ContainmentKind,
    /// Why processes do not get the environment of the login shell.
    pub environment_problem: Option<String>,
}

#[derive(Default)]
pub struct Host {
    containment: OnceCell<Containment>,
    environment: OnceCell<Environment>,
}

impl Host {
    /// For tests that need a certain containment or environment.
    pub fn with(containment: Containment, environment: Environment) -> Self {
        Self {
            containment: OnceCell::new_with(Some(containment)),
            environment: OnceCell::new_with(Some(environment)),
        }
    }

    pub async fn containment(&self) -> &Containment {
        self.containment.get_or_init(Containment::detect).await
    }

    pub async fn environment(&self) -> &Environment {
        let ask = || async {
            Environment::from_login_shell(self.containment().await, SHELL_TIMEOUT).await
        };
        self.environment.get_or_init(ask).await
    }

    pub async fn status(&self) -> RunnerStatus {
        RunnerStatus {
            containment: self.containment().await.kind(),
            environment_problem: self.environment().await.problem.clone(),
        }
    }
}
