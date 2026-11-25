// -----------
// entry point
// -----------
// The facepay-admin operational CLI starts here and hands over to `facepay_admin::launch::run`.

fn main() -> std::process::ExitCode {
    facepay_admin::launch::run()
}
