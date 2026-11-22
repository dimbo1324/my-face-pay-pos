use std::path::Path;
use std::path::PathBuf;

/// Compiles every `.proto` file under the workspace's `proto/` directory into Rust types.
pub(crate) fn generate() -> Result<(), Box<dyn std::error::Error>> {
    let proto_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../proto");
    let mut sources = Vec::new();

    collect_proto_files(&proto_root, &mut sources)?;
    sources.sort();

    println!("cargo:rerun-if-changed={}", proto_root.display());

    prost_build::Config::new().compile_protos(&sources, &[proto_root])?;

    Ok(())
}

fn collect_proto_files(
    directory: &Path,
    sources: &mut Vec<PathBuf>,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();

        if path.is_dir() {
            collect_proto_files(&path, sources)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension == "proto")
        {
            sources.push(path);
        }
    }

    Ok(())
}
