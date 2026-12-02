use super::*;
use sha2::Digest;
use sha2::Sha256;

fn options(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn value<'a>(
    rendered: &'a str,
    key: &str,
) -> &'a str {
    rendered
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("{key} is not in the output"))
}

fn sources() -> Vec<(&'static str, String)> {
    vec![
        (
            ".env.example",
            "# comment with POSTGRES_PASSWORD=replace-with-x\nPOSTGRES_USER=facepay\n\
             POSTGRES_PASSWORD=change-me-local-only\nFACEPAY_MATCH_THRESHOLD=0.40\n"
                .to_owned(),
        ),
        (
            "deploy/secure.env.example",
            "NATS_PASSWORD_GATEWAY=replace-with-64-hex-characters\n\
             NATS_PASSWORD_HASH_GATEWAY='replace-with-the-bcrypt-hash'\n\
             FACEPAY_ENROLLMENT_DIGEST_KEY=replace-with-base64-of-32-random-bytes\n\
             # FACEPAY_BANK_API_KEY=replace-with-64-hex-characters\n"
                .to_owned(),
        ),
    ]
}

#[test]
fn every_placeholder_becomes_a_secret_and_settings_stay() {
    let rendered = StandEnvironment::render(&sources(), "2026-11-21T00:00:00Z").unwrap();

    assert!(!rendered.lines().any(|line| {
        StandEnvironment::assignment(line)
            .is_some_and(|(_, value)| StandEnvironment::is_placeholder(value))
    }));
    assert_eq!(value(&rendered, "POSTGRES_USER"), "facepay");
    assert_eq!(value(&rendered, "FACEPAY_MATCH_THRESHOLD"), "0.40");
    assert!(rendered.contains("# FACEPAY_BANK_API_KEY=replace-with-64-hex-characters"));

    let password = value(&rendered, "POSTGRES_PASSWORD");

    assert_eq!(password.len(), 64);
    assert!(
        password
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    );
}

#[test]
fn the_nats_hash_verifies_the_password_of_the_same_service() {
    let rendered = StandEnvironment::render(&sources(), "now").unwrap();
    let password = value(&rendered, "NATS_PASSWORD_GATEWAY");
    let quoted = value(&rendered, "NATS_PASSWORD_HASH_GATEWAY");
    let hash = quoted
        .strip_prefix(r#"'""#)
        .and_then(|rest| rest.strip_suffix(r#""'"#))
        .unwrap();

    assert!(bcrypt::verify(password, hash).unwrap());
}

#[test]
fn the_digest_key_is_base64_of_32_bytes() {
    let rendered = StandEnvironment::render(&sources(), "now").unwrap();
    let key = STANDARD.decode(value(&rendered, DIGEST_KEY)).unwrap();

    assert_eq!(key.len(), 32);
}

#[test]
fn two_renders_never_share_a_secret() {
    let first = StandEnvironment::render(&sources(), "now").unwrap();
    let second = StandEnvironment::render(&sources(), "now").unwrap();

    assert_ne!(
        value(&first, "POSTGRES_PASSWORD"),
        value(&second, "POSTGRES_PASSWORD")
    );
}

#[test]
fn a_hash_without_its_password_is_refused() {
    let sources = vec![(
        "x",
        "NATS_PASSWORD_HASH_AUDIT='replace-with-the-bcrypt-hash'\n".to_owned(),
    )];

    assert!(StandEnvironment::render(&sources, "now").is_err());
}

#[test]
fn an_existing_file_gains_only_the_variables_it_lacks() {
    let mut sources = sources();
    let existing = StandEnvironment::render(&sources, "first").unwrap();

    assert!(
        StandEnvironment::missing(&sources, &existing, "now")
            .unwrap()
            .is_none()
    );

    sources[1]
        .1
        .push_str("POSTGRES_PASSWORD_MONITOR=replace-with-64-hex-characters\n");

    let addition = StandEnvironment::missing(&sources, &existing, "now")
        .unwrap()
        .expect("the new variable is added");
    let added = addition
        .lines()
        .filter_map(StandEnvironment::assignment)
        .collect::<Vec<_>>();

    assert_eq!(added.len(), 1);
    assert_eq!(added[0].0, "POSTGRES_PASSWORD_MONITOR");
    assert_eq!(added[0].1.len(), 64);
    assert!(addition.contains("added by `cargo xtask stand env` at now"));
}

#[test]
fn a_duplicate_threshold_above_the_match_threshold_is_lowered_to_it() {
    let existing = "A=1\nFACEPAY_MATCH_THRESHOLD=0.40\nFACEPAY_DUPLICATE_THRESHOLD=0.60\nB=2\n";
    let (text, note) = StandEnvironment::align_thresholds(existing).expect("inconsistent pair");

    assert_eq!(
        text,
        "A=1\nFACEPAY_MATCH_THRESHOLD=0.40\nFACEPAY_DUPLICATE_THRESHOLD=0.40\nB=2\n"
    );
    assert!(note.contains("0.60") && note.contains("0.40"));
}

#[test]
fn consistent_or_absent_thresholds_are_left_alone() {
    for existing in [
        "FACEPAY_MATCH_THRESHOLD=0.40\nFACEPAY_DUPLICATE_THRESHOLD=0.40\n",
        "FACEPAY_MATCH_THRESHOLD=0.40\nFACEPAY_DUPLICATE_THRESHOLD=0.30\n",
        "FACEPAY_MATCH_THRESHOLD=0.40\n",
        "FACEPAY_MATCH_THRESHOLD=0.40\nFACEPAY_DUPLICATE_THRESHOLD=high\n",
    ] {
        assert!(StandEnvironment::align_thresholds(existing).is_none());
    }
}

#[test]
fn a_missing_hash_of_a_kept_password_is_refused() {
    let sources = sources();
    let existing = StandEnvironment::render(&sources, "first")
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with("NATS_PASSWORD_HASH_GATEWAY="))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(StandEnvironment::missing(&sources, &existing, "now").is_err());
}

#[test]
fn a_key_defined_twice_is_refused() {
    let sources = vec![
        ("a", "POSTGRES_DB=facepay\n".to_owned()),
        ("b", "POSTGRES_DB=other\n".to_owned()),
    ];

    assert!(StandEnvironment::render(&sources, "now").is_err());
}

#[test]
fn commands_parse_and_wrong_ones_are_refused() {
    assert_eq!(
        StandCommand::parse(&options("env --force")).unwrap(),
        StandCommand::Env { force: true }
    );
    assert_eq!(
        StandCommand::parse(&options("pki --host 192.168.1.10 --key-owner 65532")).unwrap(),
        StandCommand::Pki {
            hosts: vec!["192.168.1.10".to_owned()],
            key_owner: Some(65532),
        }
    );
    assert_eq!(
        StandCommand::parse(&options("register pos-1 --enroll")).unwrap(),
        StandCommand::Register {
            terminal: Label::parse("terminal id", "pos-1").unwrap(),
            enroll: true,
        }
    );

    assert_eq!(
        StandCommand::parse(&options("admin")).unwrap(),
        StandCommand::Admin {
            operator: Label::parse("operator id", "console").unwrap(),
            key_owner: None,
        }
    );
    assert_eq!(
        StandCommand::parse(&options("admin --id alice --key-owner 65532")).unwrap(),
        StandCommand::Admin {
            operator: Label::parse("operator id", "alice").unwrap(),
            key_owner: Some(65532),
        }
    );

    for wrong in [
        "",
        "pki",
        "pki --host bad/host",
        "pki --host a --key-owner root",
        "env --enroll",
        "register",
        "register ../x",
        "admin ../x",
        "admin --id",
        "admin extra",
        "launch",
    ] {
        assert!(
            StandCommand::parse(&options(wrong)).is_err(),
            "`{wrong}` must be refused"
        );
    }
}

#[test]
fn the_registration_names_the_terminal_and_its_fingerprint() {
    let registration = TerminalRegistration {
        terminal: Label::parse("terminal id", "pos-1-enroll").unwrap(),
        fingerprint: "ab".repeat(32),
        enroll: true,
    };
    let sql = registration.sql();

    assert!(sql.starts_with(r"\set ON_ERROR_STOP on"));
    assert!(sql.contains(&format!("'pos-1-enroll', '{}', true", "ab".repeat(32))));
    assert!(sql.contains("ON CONFLICT (certificate_fingerprint) DO NOTHING"));
}

#[test]
fn the_fingerprint_is_the_sha256_of_the_der() {
    let key = rcgen::KeyPair::generate().unwrap();
    let certificate = rcgen::CertificateParams::new(vec!["pos-1".to_owned()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    let expected = hex_lower(&Sha256::digest(certificate.der()));

    assert_eq!(
        TerminalRegistration::fingerprint(&certificate.pem()).unwrap(),
        expected
    );
}

#[test]
fn the_admin_environment_names_the_operator_and_its_fingerprint() {
    let text = AdminAccess::environment("console", &"ab".repeat(32));

    assert_eq!(value(&text, "FACEPAY_STAND_ADMIN_ID"), "console");
    assert_eq!(
        value(&text, "FACEPAY_STAND_ADMIN_FINGERPRINT"),
        "ab".repeat(32)
    );
    assert!(text.starts_with('#'));
}
