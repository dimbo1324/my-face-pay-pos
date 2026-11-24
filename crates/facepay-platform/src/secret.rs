use serde::Deserialize;

/// A value that must never reach a log: its `Debug` output is redacted. Read it with
/// [`Secret::expose`] at the one place that needs it.
#[derive(Clone, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("Secret(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestLogging;

    #[derive(Debug, Deserialize)]
    struct Holder {
        token: Secret,
        optional: Option<Secret>,
    }

    #[test]
    fn debug_output_hides_the_value_but_expose_returns_it() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let secret = Secret::new("postgres://user:hunter2@db/x");

        assert_eq!(format!("{secret:?}"), "Secret(<redacted>)");
        assert_eq!(format!("{secret:#?}"), "Secret(<redacted>)");
        assert!(!format!("{secret:?}").contains("hunter2"));
        assert_eq!(secret.expose(), "postgres://user:hunter2@db/x");
    }

    #[test]
    fn deserialized_and_nested_secrets_never_appear_in_debug() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let holder: Holder = serde_json::from_str(
            r#"{"token":"primary-secret-value","optional":"secondary-secret-value"}"#,
        )
        .unwrap();
        let debug = format!("{holder:?}");

        assert!(!debug.contains("primary-secret-value"), "{debug}");
        assert!(!debug.contains("secondary-secret-value"), "{debug}");
        assert_eq!(holder.token.expose(), "primary-secret-value");
        assert_eq!(
            holder.optional.as_ref().map(Secret::expose),
            Some("secondary-secret-value")
        );
    }
}
