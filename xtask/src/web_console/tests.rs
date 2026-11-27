use super::*;

fn manifest(files: &[(&str, &str)]) -> BundleManifest {
    let mut manifest = BundleManifest::default();

    for (path, content) in files {
        manifest.insert(path, content.as_bytes());
    }

    manifest
}

#[test]
fn identical_bundles_have_no_drift() {
    let built = manifest(&[("index.html", "<html></html>"), ("assets/index-a1.js", "x")]);

    assert!(built.drift_from(&built.clone()).is_empty());
}

#[test]
fn text_line_endings_do_not_count_but_binary_bytes_do() {
    let committed = manifest(&[
        ("index.html", "<html>\r\n</html>\r\n"),
        ("assets/a.js", "let a;\r\n"),
    ]);
    let fresh = manifest(&[
        ("index.html", "<html>\n</html>\n"),
        ("assets/a.js", "let a;\n"),
    ]);

    assert!(committed.drift_from(&fresh).is_empty());

    let committed_font = manifest(&[("assets/f.woff2", "a\r\nb")]);
    let fresh_font = manifest(&[("assets/f.woff2", "a\nb")]);

    assert_eq!(
        committed_font.drift_from(&fresh_font).changed,
        vec!["assets/f.woff2"]
    );
}

#[test]
fn drift_names_missing_unexpected_and_changed_files() {
    let committed = manifest(&[
        ("index.html", "old"),
        ("assets/index-old.js", "x"),
        ("assets/font.woff2", "f"),
    ]);
    let fresh = manifest(&[
        ("index.html", "new"),
        ("assets/index-new.js", "y"),
        ("assets/font.woff2", "f"),
    ]);

    let drift = committed.drift_from(&fresh);

    assert_eq!(drift.missing, vec!["assets/index-new.js"]);
    assert_eq!(drift.unexpected, vec!["assets/index-old.js"]);
    assert_eq!(drift.changed, vec!["index.html"]);

    let text = drift.describe();
    assert!(text.contains("cargo xtask web-console build"));
    assert!(text.contains("assets/index-new.js"));
    assert!(text.contains("services/log-terminal/src/ui/dist"));
}

#[test]
fn long_drift_lists_are_truncated() {
    let fresh = BundleManifest::default();
    let mut committed = BundleManifest::default();

    for index in 0..20 {
        committed.insert(&format!("assets/{index:02}.js"), b"x");
    }

    let text = committed.drift_from(&fresh).describe();

    assert!(text.contains("no longer built (20)"));
    assert!(text.contains("… 8 more"));
    assert!(!text.contains("assets/19.js"));
}

#[test]
fn manifest_reads_nested_directories_with_forward_slashes() {
    let root = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(root.path().join("assets/fonts")).expect("dirs");
    std::fs::write(root.path().join("index.html"), "<html>\r\n").expect("html");
    std::fs::write(root.path().join("assets/fonts/a.woff2"), [0_u8, 1, 2]).expect("font");

    let read = BundleManifest::from_dir(root.path()).expect("manifest");

    assert_eq!(read.len(), 2);
    assert_eq!(
        read,
        manifest(&[
            ("index.html", "<html>\n"),
            ("assets/fonts/a.woff2", "\u{0}\u{1}\u{2}")
        ])
    );
    assert_eq!(
        BundleManifest::from_dir(&root.path().join("absent"))
            .expect("absent dir")
            .len(),
        0
    );
}

#[test]
fn a_doubled_carriage_return_before_a_line_feed_is_a_line_ending_too() {
    let committed = manifest(&[("index.html", "<html>\r\r\n</html>\r\n")]);
    let fresh = manifest(&[("index.html", "<html>\n</html>\n")]);

    assert!(committed.drift_from(&fresh).is_empty());

    let stray = manifest(&[("index.html", "<html>\rx\n")]);
    let plain = manifest(&[("index.html", "<html>x\n")]);

    assert!(!stray.drift_from(&plain).is_empty());
}
