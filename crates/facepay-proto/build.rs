// -----------
// entry point
// -----------
// Cargo runs this before compiling the crate; the work is in `build_support/protos.rs`.
// Cargo reads build-script directives from stdout.
#![allow(clippy::print_stdout)]

#[path = "build_support/protos.rs"]
mod protos;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    protos::generate()
}
