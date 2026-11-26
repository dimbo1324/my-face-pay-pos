// -----------
// entry point
// -----------
// Cargo runs this before compiling log-terminal; the work is in `build_support/assets.rs`.
#![allow(clippy::print_stdout)]

#[path = "build_support/assets.rs"]
mod assets;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    assets::generate()
}
