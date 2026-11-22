// -----------
// entry point
// -----------
use audit_service::chain::ChainCommand;
use audit_service::chain::ChainTool;
use std::process::ExitCode;

/// `audit-chain verify | export`: checks the audit hash chain, or exports new chain segments
/// to write-once storage. Settings: `FACEPAY_AUDIT_CHAIN__*` (see `chain::ChainToolConfig`).
#[tokio::main]
async fn main() -> ExitCode {
    let command = std::env::args().nth(1);

    ChainTool::main(ChainCommand::parse(command.as_deref())).await
}
