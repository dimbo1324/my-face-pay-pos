// -----------
// entry point
// -----------
use audit_service::chain::ChainCommand;
use audit_service::chain::ChainTool;
use std::process::ExitCode;

/// `audit-chain verify | export | anchor | verify-anchors`: checks the audit hash chain, exports
/// new chain segments to write-once storage, or signs and verifies chain-head anchors.
/// Settings: `FACEPAY_AUDIT_CHAIN__*` (see `chain::ChainToolConfig`).
#[tokio::main]
async fn main() -> ExitCode {
    let command = std::env::args().nth(1);

    ChainTool::main(ChainCommand::parse(command.as_deref())).await
}
