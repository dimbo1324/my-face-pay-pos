// -----------
// entry point
// -----------
// `cargo xtask <command>` starts here and hands over to `xtask::cli::run`.

fn main() -> std::process::ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();

    xtask::cli::run(&arguments)
}
