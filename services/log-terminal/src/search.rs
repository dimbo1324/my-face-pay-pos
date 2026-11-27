//! The free-text search of `GET /api/v1/logs` and `GET /api/v1/export`, with the same syntax as
//! the console's search box: `/pattern/flags` is a case-insensitive regular expression, anything
//! else a case-insensitive substring. An invalid regular expression matches nothing, so an export
//! never contains lines the console would not show.
//!
//! The `regex` crate runs in linear time (no catastrophic backtracking on a pattern typed into a
//! loopback console) but has no look-around or back-references: such patterns are invalid here
//! and match nothing, rather than silently falling back to a substring.

use regex::Regex;
use regex::RegexBuilder;

const JS_FLAGS: &str = "dgimsuvy";

const MAX_COMPILED_REGEX_BYTES: usize = 1 << 20;

/// A compiled search term.
#[derive(Debug, Clone)]
pub enum SearchMatcher {
    /// No search term: everything matches.
    Any,
    /// Lower-cased substring.
    Substring(String),
    /// `/pattern/flags`, always case-insensitive.
    Pattern(Regex),
    /// `/pattern/flags` that does not compile: nothing matches.
    Invalid,
}

impl SearchMatcher {
    /// Parses the raw search text once per query.
    pub fn parse(raw: Option<&str>) -> Self {
        let Some(trimmed) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
            return Self::Any;
        };

        match Self::split_regex_literal(trimmed) {
            Some((pattern, flags)) => RegexBuilder::new(pattern)
                .case_insensitive(true)
                .multi_line(flags.contains('m'))
                .dot_matches_new_line(flags.contains('s'))
                .size_limit(MAX_COMPILED_REGEX_BYTES)
                .build()
                .map_or(Self::Invalid, Self::Pattern),
            None => Self::Substring(trimmed.to_lowercase()),
        }
    }

    /// `true` when `value` satisfies the search.
    pub fn matches(
        &self,
        value: &str,
    ) -> bool {
        match self {
            Self::Any => true,
            Self::Substring(needle) => value.to_lowercase().contains(needle.as_str()),
            Self::Pattern(regex) => regex.is_match(value),
            Self::Invalid => false,
        }
    }

    /// `true` when there is a term to apply.
    pub const fn is_active(&self) -> bool {
        !matches!(self, Self::Any)
    }

    fn split_regex_literal(text: &str) -> Option<(&str, &str)> {
        let body = text.strip_prefix('/').filter(|_| text.len() > 2)?;
        let last_slash = body.rfind('/')?;
        let (pattern, flags) = (&body[..last_slash], &body[last_slash + 1..]);

        flags
            .chars()
            .all(|flag| JS_FLAGS.contains(flag))
            .then_some((pattern, flags))
    }
}
