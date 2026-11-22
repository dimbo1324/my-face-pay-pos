// -----------
// entry point
// -----------
// Cargo runs this before compiling the gateway; the work is in `build/bank_demo.rs`.
// Cargo reads build-script directives from stdout.
#![allow(clippy::print_stdout)]

#[path = "build/bank_demo.rs"]
mod bank_demo;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    bank_demo::embed()
}
