use super::*;

const COMPLETE: &str = r#"{
  "about": "test",
  "remove": [
    { "path": ".git", "reason": "history" },
    { "path": "internal", "reason": "service files" },
    { "path": ".idea", "reason": "IDE, untracked" }
  ],
  "results": [{ "path": "out", "reason": "run output" }],
  "keep": [
    { "path": "Cargo.toml", "reason": "workspace" },
    { "path": "services", "reason": "code" },
    { "path": ".env", "reason": "local configuration", "optional": true }
  ]
}"#;

fn roots(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn present(path: &str) -> bool {
    ["Cargo.toml", "services", "internal"].contains(&path)
}

#[test]
fn a_complete_manifest_is_accepted() {
    let manifest = StripManifest::parse(COMPLETE).unwrap();

    let problems = manifest.problems(&roots(&["Cargo.toml", "internal", "services"]), present);

    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn an_unclassified_root_entry_is_named() {
    let manifest = StripManifest::parse(COMPLETE).unwrap();

    let problems = manifest.problems(
        &roots(&["Cargo.toml", "internal", "services", "new-tool"]),
        present,
    );

    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("`new-tool`"));
    assert!(problems[0].contains("classify it in internal/strip-manifest.json"));
}

#[test]
fn a_missing_keep_entry_is_named_unless_optional() {
    let manifest = StripManifest::parse(COMPLETE).unwrap();

    let problems = manifest.problems(&roots(&["Cargo.toml"]), |path| path == "Cargo.toml");

    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("`services` is in `keep` but no longer exists"));
}

#[test]
fn a_path_listed_twice_is_named() {
    let text = COMPLETE.replace(
        r#"{ "path": "out", "reason": "run output" }"#,
        r#"{ "path": "OUT", "reason": "a" }, { "path": "services", "reason": "b" }"#,
    );
    let manifest = StripManifest::parse(&text).unwrap();

    let problems = manifest.problems(&roots(&["Cargo.toml", "services"]), present);

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("`services` is listed twice (results and keep)"));
}

#[test]
fn unsafe_paths_and_empty_reasons_are_named() {
    let text = r#"{
      "remove": [
        { "path": "/etc", "reason": "a" },
        { "path": "a/../b", "reason": "a" },
        { "path": "C:/x", "reason": "a" },
        { "path": "a\\b", "reason": "a" },
        { "path": "dir/", "reason": "a" },
        { "path": "fine", "reason": " " }
      ],
      "results": [],
      "keep": []
    }"#;
    let manifest = StripManifest::parse(text).unwrap();

    let problems = manifest.problems(&BTreeSet::new(), |_| true);

    assert_eq!(problems.len(), 6, "{problems:?}");
    assert!(problems[5].contains("`fine` (remove): the `reason` is empty"));
}

#[test]
fn invalid_json_or_a_missing_group_is_rejected() {
    assert!(StripManifest::parse("{ not json").is_err());
    assert!(StripManifest::parse(r#"{ "remove": [], "keep": [] }"#).is_err());
    assert!(
        StripManifest::parse(r#"{ "remove": [{ "path": "x" }], "results": [], "keep": [] }"#)
            .is_err()
    );
}

#[test]
fn tracked_roots_are_the_first_components() {
    let listing = "Cargo.toml\0services/gateway/src/lib.rs\0.github/workflows/ci.yml\0services/x\0";

    assert_eq!(
        StripManifest::tracked_roots(listing),
        roots(&[".github", "Cargo.toml", "services"])
    );
}
