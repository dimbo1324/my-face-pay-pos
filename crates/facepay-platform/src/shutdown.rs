use tokio::sync::watch;

/// A cloneable future-like handle that resolves once the process is asked to stop.
#[derive(Debug, Clone)]
pub struct ShutdownSignal {
    receiver: watch::Receiver<bool>,
}

/// The sending half of a manual [`ShutdownSignal`], used by tests and supervisors.
#[derive(Debug)]
pub struct ShutdownTrigger {
    sender: watch::Sender<bool>,
}

impl ShutdownSignal {
    pub fn manual() -> (ShutdownTrigger, Self) {
        let (sender, receiver) = watch::channel(false);

        (ShutdownTrigger { sender }, Self { receiver })
    }

    /// Resolves on Ctrl+C everywhere and additionally on SIGTERM on Unix, which is what
    /// Docker and Kubernetes send.
    pub fn from_os() -> Self {
        let (trigger, signal) = Self::manual();

        tokio::spawn(async move {
            Self::os_signal().await;

            tracing::info!("shutdown requested by the operating system");

            trigger.fire();
        });

        signal
    }

    pub async fn wait(mut self) {
        if *self.receiver.borrow() {
            return;
        }

        let _ = self.receiver.changed().await;
    }

    #[cfg(unix)]
    async fn os_signal() {
        use tokio::signal::unix::SignalKind;
        use tokio::signal::unix::signal;

        let terminate = async {
            match signal(SignalKind::terminate()) {
                Ok(mut stream) => {
                    stream.recv().await;
                }
                Err(error) => {
                    tracing::warn!(%error, "SIGTERM handler unavailable");

                    std::future::pending::<()>().await;
                }
            }
        };

        tokio::select! {
            () = Self::ctrl_c() => {}
            () = terminate => {}
        }
    }

    #[cfg(not(unix))]
    async fn os_signal() {
        Self::ctrl_c().await;
    }

    async fn ctrl_c() {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::warn!(%error, "Ctrl+C handler unavailable");

            std::future::pending::<()>().await;
        }
    }
}

impl ShutdownTrigger {
    pub fn fire(&self) {
        let _ = self.sender.send(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn manual_trigger_releases_every_clone() {
        let (trigger, signal) = ShutdownSignal::manual();
        let clone = signal.clone();

        trigger.fire();

        signal.wait().await;
        clone.wait().await;
    }
}
