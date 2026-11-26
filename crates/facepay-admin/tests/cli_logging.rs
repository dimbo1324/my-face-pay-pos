use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

fn jsonl_contents(dir: &Path) -> std::io::Result<Vec<String>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut contents = Vec::new();

    for entry in entries {
        let path = entry?.path();

        if path.extension().is_some_and(|ext| ext == "jsonl") {
            contents.push(std::fs::read_to_string(path)?);
        }
    }

    Ok(contents)
}

#[test]
fn cli_writes_admin_jsonl_when_important_and_creates_zero_files_when_off()
-> Result<(), Box<dyn std::error::Error>> {
    let bin = env!("CARGO_BIN_EXE_facepay-admin");
    let local_dir = TempDir::new()?;
    let local_dir_arg = local_dir.path().to_str().ok_or("non-utf8 temp dir")?;

    let off_log_root = TempDir::new()?;
    let off_output = Command::new(bin)
        .env("FACEPAY_LOG__DIRECTORY", off_log_root.path())
        .args([
            "--log-level",
            "off",
            "log-level",
            "get",
            "--local-dir",
            local_dir_arg,
        ])
        .output()?;

    assert!(off_output.status.success(), "{off_output:?}");
    assert!(
        !off_log_root.path().join("admin").exists(),
        "off log level must not create admin log directory"
    );

    let important_log_root = TempDir::new()?;
    let important_output = Command::new(bin)
        .env("FACEPAY_LOG__DIRECTORY", important_log_root.path())
        .args([
            "--log-level",
            "important",
            "log-level",
            "get",
            "--local-dir",
            local_dir_arg,
        ])
        .output()?;

    assert!(important_output.status.success(), "{important_output:?}");

    let files = jsonl_contents(&important_log_root.path().join("admin"))?;

    assert_eq!(files.len(), 1, "expected one JSONL file under admin/");
    assert!(
        files[0].contains("log-level.get-local"),
        "expected structured event in admin JSONL: {}",
        files[0]
    );

    Ok(())
}
