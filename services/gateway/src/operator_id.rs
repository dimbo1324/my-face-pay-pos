/// A stable operator identifier: 1 to 64 characters of `[A-Za-z0-9._@-]`. The charset has no
/// space, `=` or control character, so the id can sit in an audit `reason` as `op=<id>` and
/// be parsed back unambiguously.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OperatorId(String);

impl OperatorId {
    pub const MAX_LENGTH: usize = 64;

    /// `None` when the text is empty, too long or has a character outside the charset.
    pub fn parse(text: &str) -> Option<Self> {
        let valid = (1..=Self::MAX_LENGTH).contains(&text.len())
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._@-".contains(&byte));

        valid.then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for OperatorId {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    #[test]
    fn an_operator_id_has_a_strict_charset_and_length() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for good in ["alice", "a.b-c_d@example", &"x".repeat(64)] {
            assert!(OperatorId::parse(good).is_some(), "{good}");
        }

        for bad in [
            "",
            "has space",
            "a=b",
            "a\nb",
            "über",
            "a/b",
            "a,b",
            &"x".repeat(65),
        ] {
            assert!(OperatorId::parse(bad).is_none(), "{bad:?}");
        }
    }
}
