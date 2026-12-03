use super::*;
use std::fmt::Write as _;

const RUST_ENTRY: &str = "// -----------\n// entry point\n// -----------\n// Starts here.\n\n#[tokio::main]\nasync fn main() -> Result<(), Error> {\n    service::launch::start().await\n}\n";

#[test]
fn entry_points_are_found_in_every_language() {
    assert_eq!(
        classify("services/x/src/main.rs", RUST_ENTRY),
        Some(Syntax::Slashes)
    );
    assert_eq!(
        classify("build.rs", "fn main() -> Result<(), E> {\n    work()\n}\n"),
        Some(Syntax::Slashes)
    );
    assert_eq!(
        classify(
            "tool.py",
            "def main():\n    pass\n\nif __name__ == \"__main__\":\n    main()\n"
        ),
        Some(Syntax::Hash)
    );
    assert_eq!(
        classify(
            "App.kt",
            "package a\n\nclass PosApplication : Application() {\n}\n"
        ),
        Some(Syntax::Slashes)
    );
    assert_eq!(
        classify("Main.kt", "class MainActivity : ComponentActivity() {\n}\n"),
        Some(Syntax::Slashes)
    );
    assert_eq!(
        classify("hook", "#!/usr/bin/env bash\nexec x\n"),
        Some(Syntax::Hash)
    );
}

#[test]
fn libraries_tests_and_generated_files_are_not_entry_points() {
    assert_eq!(classify("lib.rs", "pub fn run() {}\n"), None);
    assert_eq!(
        classify(
            "spacing.rs",
            "const SAMPLE: &str = r#\"\n    fn main() {}\n\"#;\n"
        ),
        None
    );
    assert_eq!(classify("module.py", "def main():\n    pass\n"), None);
    assert_eq!(
        classify("Screen.kt", "class Screen : ViewModel() {\n}\n"),
        None
    );
    assert_eq!(
        classify("mobile-app/gradlew", "#!/bin/sh\nexec java\n"),
        None
    );
}

#[test]
fn third_party_sources_kept_as_received_are_not_checked() {
    assert_eq!(
        classify(
            "internal/vendor/newpos-android/app/src/main/java/com/pos/MainActivity.kt",
            "class MainActivity : AppCompatActivity() {\n}\n"
        ),
        None
    );
    assert_eq!(
        classify(
            "internal/vendor/newpos-android/gradlew",
            "#!/bin/sh\nexec java\n"
        ),
        None
    );
    assert_eq!(
        classify(
            "mobile-app/vendor/MainActivity.kt",
            "class MainActivity : AppCompatActivity() {\n}\n"
        ),
        Some(Syntax::Slashes)
    );
}

#[test]
fn a_thin_entry_with_its_marker_passes() {
    assert_eq!(inspect(RUST_ENTRY, Syntax::Slashes), (2, vec![]));

    let shell = "#!/bin/sh\n# -----------\n# entry point\n# -----------\n# Backups.\n\n. /lib/x.sh\nx_main \"$@\"\n";

    assert_eq!(inspect(shell, Syntax::Hash), (2, vec![]));
}

#[test]
fn the_marker_must_open_the_file() {
    let late = "// Starts here.\n// -----------\n// entry point\n// -----------\nfn main() {}\n";
    let wrong = "// ----------\n// entry point\n// ----------\nfn main() {}\n";

    assert_eq!(
        inspect(late, Syntax::Slashes).1,
        vec![Finding::MissingMarker]
    );
    assert_eq!(
        inspect(wrong, Syntax::Slashes).1,
        vec![Finding::MissingMarker]
    );
    assert_eq!(
        inspect("#!/bin/sh\nset -e\n", Syntax::Hash).1,
        vec![Finding::MissingMarker]
    );
}

#[test]
fn comments_imports_docstrings_and_brackets_are_not_code() {
    let python = "# -----------\n# entry point\n# -----------\n\"\"\"Fetch models.\n\nRun as: x\n\"\"\"\n\nimport sys\nfrom pathlib import Path\n\n\ndef main() -> int:\n    return 0\n\n\nif __name__ == \"__main__\":\n    sys.exit(main())\n";

    assert_eq!(inspect(python, Syntax::Hash), (4, vec![]));

    let lines: Vec<&str> = vec![
        "use a::b;",
        "mod x;",
        "#[path = \"y\"]",
        "    }",
        "    )",
        "};",
        "let x = 1;",
    ];

    assert_eq!(code_lines(&lines, Syntax::Slashes), 1);
}

#[test]
fn a_fat_entry_is_refused() {
    let mut fat = String::from("// -----------\n// entry point\n// -----------\nfn main() {\n");

    for index in 0..MAX_CODE_LINES {
        let _ = writeln!(fat, "    step_{index}();");
    }

    fat.push_str("}\n");

    assert_eq!(
        inspect(&fat, Syntax::Slashes).1,
        vec![Finding::TooManyLines(MAX_CODE_LINES + 1)]
    );
}
