// -----------
// entry point
// -----------
// The load generator starts here and hands over to `facepay_loadtest::cli::Cli`.

fn main() -> std::process::ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();

    facepay_loadtest::cli::Cli::main(&arguments)
}
