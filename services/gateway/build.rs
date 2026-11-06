// Cargo reads build-script directives from stdout.
#![allow(clippy::print_stdout)]

use std::path::Path;
use std::path::PathBuf;

const FALLBACK: &str = "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>FacePay bank demo</title></head>\n<body><p>The bank demo page was not available when the gateway was built: demo/bank-app/index.html is missing. Add it and rebuild with the demo feature.</p></body>\n</html>\n";

/// With the `demo` feature, embeds `demo/bank-app/index.html` into the build. A page that
/// cannot be read (for example a checkout without the `demo/` directory) is replaced by a
/// short notice, and the reason is reported as a build warning.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var_os("CARGO_FEATURE_DEMO").is_none() {
        return Ok(());
    }

    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../demo/bank-app/index.html");
    let target = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("OUT_DIR is not set")?)
        .join("bank_demo.html");

    println!("cargo:rerun-if-changed={}", page.display());

    match std::fs::read(&page) {
        Ok(content) => std::fs::write(&target, content)?,
        Err(error) => {
            println!(
                "cargo:warning=bank demo page {} cannot be read ({error}); the notice page is embedded instead",
                page.display()
            );
            std::fs::write(&target, FALLBACK)?;
        }
    }

    Ok(())
}
