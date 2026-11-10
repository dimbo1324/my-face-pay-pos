use crate::AdminServer;
use crate::BankChannel;
use crate::terminal::TerminalServer;
use facepay_platform::ShutdownSignal;

/// Every listener of the gateway that is switched on: the terminal API always, the bank channel
/// and the admin API when configured. They stop together on shutdown.
#[derive(Debug)]
pub(crate) struct Listeners {
    pub terminal: TerminalServer,
    pub bank: Option<BankChannel>,
    pub admin: Option<AdminServer>,
}

impl Listeners {
    #[tracing::instrument(skip_all)]
    pub(crate) async fn serve(
        self,
        shutdown: ShutdownSignal,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let bank_serving = async {
            match self.bank {
                Some(bank) => bank.serve(shutdown.clone()).await,
                None => Ok(()),
            }
        };
        let admin_serving = async {
            match self.admin {
                Some(admin) => admin.serve(shutdown.clone()).await,
                None => Ok(()),
            }
        };
        let (terminal, bank, admin) = tokio::join!(
            self.terminal.serve(shutdown.clone()),
            bank_serving,
            admin_serving
        );

        terminal?;
        bank?;
        admin?;

        Ok(())
    }
}
