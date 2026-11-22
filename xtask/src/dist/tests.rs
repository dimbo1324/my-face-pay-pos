use super::*;

fn options(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

#[test]
fn no_option_builds_everything() {
    assert_eq!(
        DistSelection::parse(&[]).unwrap(),
        DistSelection {
            services: true,
            android: true,
        }
    );
}

#[test]
fn options_select_one_part() {
    assert_eq!(
        DistSelection::parse(&options("--android")).unwrap(),
        DistSelection {
            services: false,
            android: true,
        }
    );
    assert_eq!(
        DistSelection::parse(&options("--services")).unwrap(),
        DistSelection {
            services: true,
            android: false,
        }
    );
    assert!(DistSelection::parse(&options("--release")).is_err());
}

#[test]
fn an_artifact_carries_size_and_digest() {
    let artifact = Artifact::of("android/a.apk", b"abc");

    assert_eq!(artifact.bytes, 3);
    assert_eq!(
        artifact.sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn checksums_are_sorted_in_sha256sum_format() {
    let manifest = Manifest {
        created_at: "2026-11-22T00:00:00Z".to_owned(),
        commit: "abc1234".to_owned(),
        uncommitted_changes: false,
        artifacts: vec![
            Artifact::of("services/gateway", b"b"),
            Artifact::of("android/facepay-pos-debug.apk", b"a"),
        ],
    };
    let lines: Vec<String> = manifest.checksums().lines().map(str::to_owned).collect();

    assert_eq!(lines.len(), 2);
    assert!(lines[0].ends_with("  android/facepay-pos-debug.apk"));
    assert!(lines[1].ends_with("  services/gateway"));
    assert_eq!(lines[0].split("  ").next().map(str::len), Some(64));
}

#[test]
fn the_manifest_is_json_with_every_artifact() {
    let manifest = Manifest {
        created_at: "2026-11-22T00:00:00Z".to_owned(),
        commit: "abc1234".to_owned(),
        uncommitted_changes: true,
        artifacts: vec![Artifact::of("services/gateway", b"x")],
    };
    let json = serde_json::to_value(&manifest).unwrap();

    assert_eq!(json["commit"], "abc1234");
    assert_eq!(json["uncommitted_changes"], true);
    assert_eq!(json["artifacts"][0]["path"], "services/gateway");
    assert_eq!(json["artifacts"][0]["bytes"], 1);
}
